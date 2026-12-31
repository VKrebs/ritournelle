//! What the server answers over HTTP, and how it starts and stops.

use std::borrow::Cow;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use axum::Router;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use rust_embed::RustEmbed;
use tokio::net::TcpListener;
use tokio::runtime::Builder;
use tracing::{info, warn};

use crate::api::{self, Identify};
use crate::first_start::{self, FirstStart};
use crate::storage::{Clock, Storage, now};
use crate::unread::Impatient;
use crate::{log, protection, sessions};

/// How long requests in progress may take once the server was asked to stop.
const LAST_REQUESTS: Duration = Duration::from_secs(5);

const MISSING_PAGE: &str = "The web page is missing from this program. Build it, and the \
                            program again, with `cargo xtask build`.";

/// Where the project publishes its source.
const PROJECT: &str = "https://github.com/VKrebs/ritournelle";

/// The address of the source of this program: the one that the owner names, as
/// the licence asks of who offers a changed version, or else the project's own.
pub fn source(named: Option<String>) -> Result<String> {
    let Some(address) = named else {
        return Ok(default_source(ritournelle_core::version()));
    };
    // The value is left out of the message, as it may hold a password.
    ensure!(
        is_web_address(&address),
        "RITOURNELLE_SOURCE, or --source, is not a web address. Give one that starts with \
         https:// or http://, without spaces, user name or password, such as \
         https://example.org/ritournelle. Write an international host name in its xn-- form."
    );
    Ok(address)
}

/// A released version has a tag. One in the making, which ends in `-dev`, is on
/// the main branch.
fn default_source(version: &str) -> String {
    if version.ends_with("-dev") {
        format!("{PROJECT}/tree/main")
    } else {
        format!("{PROJECT}/tree/v{version}")
    }
}

/// Whether the page can link to this: the start is as it expects it, and there
/// is a host, but nothing that names a user.
fn is_web_address(address: &str) -> bool {
    let starts_well = address.starts_with("https://") || address.starts_with("http://");
    let unbroken = !address
        .chars()
        .any(|character| character.is_whitespace() || character.is_control());
    let host_alone = address.parse::<Uri>().is_ok_and(|parsed| {
        parsed.authority().is_some_and(|authority| {
            let (whole, host) = (authority.as_str(), authority.host());
            // `@` ends a user name. Without one, only a port may follow the host.
            !whole.contains('@')
                && !host.is_empty()
                && (whole == host || authority.port_u16().is_some())
        })
    });
    starts_well && unbroken && host_alone
}

/// The answer of `/api/about`.
fn about_answer(source: &str) -> String {
    serde_json::json!({ "source": source }).to_string()
}

/// The web page as Vite built it. It may be missing, so that the server and its
/// tests compile on a fresh checkout.
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Built;

/// Gives a file of the built web page by its name, such as `index.html`.
type Page = fn(&str) -> Option<Cow<'static, [u8]>>;

#[derive(Clone)]
struct App {
    storage: Arc<Storage>,
    page: Page,
    /// The answer of `/api/about`, the same for as long as the server runs.
    about: Arc<str>,
}

/// The router of the program.
pub fn router(storage: Arc<Storage>, page: Page, source: &str, first_start: FirstStart) -> Router {
    router_with(storage, page, source, sessions::identify, now, first_start)
}

/// The same, with a way to say who asks, and a clock.
pub fn router_with(
    storage: Arc<Storage>,
    page: Page,
    source: &str,
    identify: Identify,
    clock: Clock,
    first_start: FirstStart,
) -> Router {
    let about = about_answer(source).into();
    let routes = Router::new()
        .route("/api/health", get(health))
        .route("/api/about", get(about_this_server))
        .merge(api::routes(storage.clone(), identify, clock, first_start))
        .fallback(other)
        .with_state(App {
            storage,
            page,
            about,
        });
    // The headers last, so that every answer has them.
    protection::headers(log::requests(protection::only_from_our_page(routes)))
}

/// How long a client may take to send the headers of a request, and how long a
/// connection may stay idle between two.
const HEADER_TIME: Duration = Duration::from_secs(10);

/// How long a client may leave no room for more of its answer. The system tells of room
/// only once a good part of what it holds for the client has arrived: 1.4 MB each time,
/// in a trial on Linux. Until then, a slow client looks as if it took nothing. This is
/// enough for one that takes about 12 kB in a second.
const PATIENCE: Duration = Duration::from_secs(120);

/// How long to wait before accepting again after a failure.
const ACCEPT_PAUSE: Duration = Duration::from_secs(1);

/// How many threads may wait for work such as the database at the same time.
const WAITING_THREADS: usize = 64;

/// How the server shares its work among threads.
fn runtime() -> Builder {
    let mut builder = Builder::new_multi_thread();
    // Tokio would start up to 512, more than the container may have processes.
    // More would not help: the database answers one request at a time.
    builder.enable_all().max_blocking_threads(WAITING_THREADS);
    builder
}

/// Serves until the program is asked to stop.
pub fn serve(listen: SocketAddr, storage: Storage, source: &str) -> Result<()> {
    runtime()
        .build()
        .context("Could not start the server. Check the free memory of this machine.")?
        .block_on(run(listen, storage, source))
}

async fn run(listen: SocketAddr, storage: Storage, source: &str) -> Result<()> {
    // Before the server says that it listens: from then on it may be stopped.
    let stop = stop_signal().context("Could not wait for the signal to stop.")?;
    let cannot_listen = || {
        format!(
            "Could not listen on {listen}. Stop what else uses this address, or choose another \
             one with --listen or RITOURNELLE_LISTEN."
        )
    };
    let listener = TcpListener::bind(listen)
        .await
        .with_context(cannot_listen)?;
    let address = listener.local_addr().with_context(cannot_listen)?;
    let (first_start, code) = FirstStart::begin(&storage)?;
    announce(embedded, address);
    if let Some(code) = &code {
        first_start::say(code);
    }
    drop(code);
    let storage = Arc::new(storage);
    let app = router(storage.clone(), embedded, source, first_start);
    tokio::select! {
        () = answer(listener, app, stop, HEADER_TIME, PATIENCE) => {}
        () = clear_the_past_regularly(storage) => {}
    }
    Ok(())
}

/// How often the server deletes what has expired.
const CLEARING: Duration = Duration::from_secs(3600);

/// Deletes what has expired for as long as the server runs, also when nobody asks
/// it for anything. The start did it once already. It never ends.
async fn clear_the_past_regularly(storage: Arc<Storage>) {
    loop {
        tokio::time::sleep(CLEARING).await;
        let storage = storage.clone();
        // Off the threads that answer requests. If it crashes, that is logged, and the
        // next time comes all the same.
        let cleared = tokio::task::spawn_blocking(move || storage.clear_the_past(now()));
        let _ = cleared.await;
    }
}

/// What the person who runs the server needs to know once it listens.
fn announce(page: Page, address: SocketAddr) {
    if page("index.html").is_none() {
        warn!("{MISSING_PAGE}");
    }
    info!("Listening on http://{address}");
}

/// Answers connections until `stop` completes, then lets the requests in
/// progress finish. This is not `axum::serve`, which has no time limit for a
/// client that says nothing.
async fn answer(
    listener: TcpListener,
    router: Router,
    stop: impl Future<Output = ()>,
    header_time: Duration,
    patience: Duration,
) {
    let mut http = http1::Builder::new();
    // Without a timer, hyper ignores the limit. It runs while hyper waits for a
    // request, so it also closes a connection that stays idle after an answer.
    http.timer(TokioTimer::new())
        .header_read_timeout(header_time);
    let connections = GracefulShutdown::new();
    let mut stop = pin!(stop);
    loop {
        let (stream, _) = tokio::select! {
            connection = next_connection(|| listener.accept()) => connection,
            () = &mut stop => break,
        };
        let stream = Impatient::new(stream, patience);
        let service = TowerToHyperService::new(router.clone());
        let connection = connections.watch(http.serve_connection(TokioIo::new(stream), service));
        // An error here is the client's: it left, or it was too slow.
        tokio::spawn(connection);
    }

    info!("Stopping.");
    drop(listener);
    // A connection that stays open must not keep the server running.
    let _ = tokio::time::timeout(LAST_REQUESTS, connections.shutdown()).await;
}

/// The next connection. Accepting can fail, for example when too many files are
/// open: the pause gives that time to pass instead of trying without rest.
async fn next_connection<F, T>(mut accept: impl FnMut() -> F) -> T
where
    F: Future<Output = io::Result<T>>,
{
    loop {
        match accept().await {
            Ok(connection) => return connection,
            Err(error) => {
                warn!(
                    "Could not accept a connection: {error}. Trying again. If this goes on, \
                     allow more open files or restart the server."
                );
                tokio::time::sleep(ACCEPT_PAUSE).await;
            }
        }
    }
}

/// Completes on SIGTERM, which service managers send, or on Ctrl+C. The signals
/// are caught from the moment this returns, not only once it is awaited.
#[cfg(unix)]
fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    })
}

#[cfg(windows)]
fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    let mut interrupt = tokio::signal::windows::ctrl_c()?;
    Ok(async move {
        interrupt.recv().await;
    })
}

async fn health(State(app): State<App>) -> Response {
    // Off the threads that answer requests, since the database may make it wait.
    let well = tokio::task::spawn_blocking(move || app.storage.is_well())
        .await
        .unwrap_or(false);
    if well {
        json(StatusCode::OK, r#"{"status":"ok"}"#)
    } else {
        json(
            StatusCode::SERVICE_UNAVAILABLE,
            r#"{"status":"unavailable"}"#,
        )
    }
}

async fn about_this_server(State(app): State<App>) -> Response {
    json(StatusCode::OK, app.about.to_string())
}

/// Every address without a route of its own.
async fn other(State(app): State<App>, method: Method, uri: Uri) -> Response {
    let path = uri.path();
    // Never the web page, so that a wrong address is not taken for an answer.
    if is_api(path) {
        return json(StatusCode::NOT_FOUND, r#"{"error":"not_found"}"#);
    }
    if method != Method::GET && method != Method::HEAD {
        let allowed = [(header::ALLOW, "GET,HEAD")];
        return (StatusCode::METHOD_NOT_ALLOWED, allowed).into_response();
    }

    let name = path.strip_prefix('/').unwrap_or(path);
    // Vite names these files after their content, so a name never changes what
    // it holds, and a missing one is from an older build.
    let under_assets = name.starts_with("assets/");
    if let Some(content) = (app.page)(name) {
        let cache = if under_assets {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return file(name, content, cache);
    }
    if under_assets {
        return StatusCode::NOT_FOUND.into_response();
    }
    // The app has addresses of its own, which it reads once loaded.
    match (app.page)("index.html") {
        Some(content) => file("index.html", content, "no-cache"),
        None => (StatusCode::SERVICE_UNAVAILABLE, MISSING_PAGE).into_response(),
    }
}

/// Whether an address belongs to the programming interface, not to the page.
pub fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

fn file(name: &str, content: Cow<'static, [u8]>, cache: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, content_type(name)),
        (header::CACHE_CONTROL, cache),
    ];
    (headers, content).into_response()
}

pub fn json(status: StatusCode, body: impl Into<Cow<'static, str>>) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (status, headers, body.into()).into_response()
}

fn content_type(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|end| end.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("woff2") => "font/woff2",
        Some("svg") => "image/svg+xml; charset=utf-8",
        Some("png") => "image/png",
        Some("webmanifest") => "application/manifest+json; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// A file of the built page.
fn embedded(name: &str) -> Option<Cow<'static, [u8]>> {
    only_listed(Built::iter(), name, |name| {
        Built::get(name).map(|file| file.data)
    })
}

/// Reads a file only when its name is in the list: a debug build reads from the
/// disk, where another name could lead elsewhere.
fn only_listed<T>(
    list: impl IntoIterator<Item = Cow<'static, str>>,
    name: &str,
    read: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    if !list.into_iter().any(|file| file == name) {
        return None;
    }
    read(name)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Method, Request, StatusCode, header};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use axum::routing::get as get_route;

    const INDEX: &str = "<h1>the app</h1>";

    fn fake_page(name: &str) -> Option<Cow<'static, [u8]>> {
        let content = match name {
            "index.html" => INDEX,
            "assets/app-1a2b.js" => "run()",
            "assets/rules.wasm" => "rules",
            "icon.svg" => "<svg/>",
            "strange.bin" => "bytes",
            _ => return None,
        };
        Some(Cow::Borrowed(content.as_bytes()))
    }

    /// A router with its own data folder, which lasts as long as the folder is kept.
    fn app(page: Page) -> (Router, Arc<Storage>, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(folder.path()).unwrap());
        let router = router(
            storage.clone(),
            page,
            "https://example.org/source",
            FirstStart::default(),
        );
        (router, storage, folder)
    }

    async fn ask(router: &Router, method: Method, path: &str) -> (StatusCode, HeaderMap, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("sec-fetch-site", "same-origin")
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        let text = String::from_utf8(body.to_vec()).unwrap();
        (parts.status, parts.headers, text)
    }

    async fn get(router: &Router, path: &str) -> (StatusCode, HeaderMap, String) {
        ask(router, Method::GET, path).await
    }

    fn value(headers: &HeaderMap, name: header::HeaderName) -> &str {
        headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }

    #[tokio::test]
    async fn health_is_ok_while_the_database_answers() {
        let (router, _storage, _folder) = app(fake_page);

        let (status, headers, body) = get(&router, "/api/health").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(value(&headers, header::CONTENT_TYPE), "application/json");
        assert_eq!(body, r#"{"status":"ok"}"#);
    }

    #[test]
    fn many_slow_requests_at_once_are_all_answered_by_few_threads() {
        let started = Arc::new(AtomicUsize::new(0));
        let counter = started.clone();
        let runtime = runtime()
            .on_thread_start(move || {
                counter.fetch_add(1, Ordering::Relaxed);
            })
            .build()
            .unwrap();
        let (router, storage, _folder) = app(fake_page);

        let busy = storage.hold_database();
        let requests: Vec<_> = (0..200)
            .map(|_| {
                let router = router.clone();
                runtime.spawn(async move { get(&router, "/api/health").await.0 })
            })
            .collect();
        // Time for every request to reach the database.
        thread::sleep(Duration::from_millis(200));
        drop(busy);

        for request in requests {
            assert_eq!(runtime.block_on(request).unwrap(), StatusCode::OK);
        }
        // Tokio counts its workers among the threads that it starts.
        let others = started.load(Ordering::Relaxed) - runtime.metrics().num_workers();
        assert!(others <= 64, "{others} threads for work that waits");
    }

    #[tokio::test]
    async fn health_is_unavailable_when_the_database_does_not_answer() {
        let (router, storage, _folder) = app(fake_page);
        storage.break_database();

        let (status, _, body) = get(&router, "/api/health").await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body, r#"{"status":"unavailable"}"#);
    }

    #[tokio::test]
    async fn any_other_api_address_is_not_found_and_never_the_page() {
        let (router, _storage, _folder) = app(fake_page);

        for method in [Method::GET, Method::POST] {
            for path in ["/api", "/api/", "/api/chores", "/api/health/more"] {
                let (status, headers, body) = ask(&router, method.clone(), path).await;

                assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
                assert_eq!(value(&headers, header::CONTENT_TYPE), "application/json");
                assert_eq!(body, r#"{"error":"not_found"}"#);
            }
        }
    }

    #[tokio::test]
    async fn a_file_of_the_page_comes_with_its_type() {
        let (router, _storage, _folder) = app(fake_page);
        let immutable = "public, max-age=31536000, immutable";

        for (path, kind, cache) in [
            ("/", "text/html; charset=utf-8", "no-cache"),
            ("/index.html", "text/html; charset=utf-8", "no-cache"),
            ("/icon.svg", "image/svg+xml; charset=utf-8", "no-cache"),
            ("/strange.bin", "application/octet-stream", "no-cache"),
            (
                "/assets/app-1a2b.js",
                "text/javascript; charset=utf-8",
                immutable,
            ),
            ("/assets/rules.wasm", "application/wasm", immutable),
        ] {
            let (status, headers, _) = get(&router, path).await;

            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(value(&headers, header::CONTENT_TYPE), kind, "{path}");
            assert_eq!(value(&headers, header::CACHE_CONTROL), cache, "{path}");
        }
        assert_eq!(get(&router, "/assets/app-1a2b.js").await.2, "run()");
    }

    #[test]
    fn each_kind_of_file_has_its_type() {
        for (name, kind) in [
            ("a.html", "text/html; charset=utf-8"),
            ("a.js", "text/javascript; charset=utf-8"),
            ("a.css", "text/css; charset=utf-8"),
            ("a.wasm", "application/wasm"),
            ("a.woff2", "font/woff2"),
            ("a.svg", "image/svg+xml; charset=utf-8"),
            ("a.png", "image/png"),
            ("a.webmanifest", "application/manifest+json; charset=utf-8"),
            ("a.json", "application/json; charset=utf-8"),
            ("a.txt", "text/plain; charset=utf-8"),
            ("a.exe", "application/octet-stream"),
            ("html", "application/octet-stream"),
        ] {
            assert_eq!(content_type(name), kind, "{name}");
        }
    }

    #[tokio::test]
    async fn a_missing_file_under_assets_is_not_found() {
        let (router, _storage, _folder) = app(fake_page);

        let (status, _, body) = get(&router, "/assets/app-old.js").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_ne!(body, INDEX);
    }

    #[tokio::test]
    async fn any_other_address_gets_the_page() {
        let (router, _storage, _folder) = app(fake_page);

        for path in ["/chores", "/chores/3?from=list", "/apis", "/missing.js"] {
            let (status, headers, body) = get(&router, path).await;

            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(body, INDEX, "{path}");
            assert_eq!(value(&headers, header::CACHE_CONTROL), "no-cache");
        }
    }

    #[tokio::test]
    async fn any_other_method_is_refused() {
        let (router, _storage, _folder) = app(fake_page);

        for method in [Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS] {
            for path in ["/", "/chores", "/assets/app-1a2b.js", "/api/health"] {
                let (status, _, _) = ask(&router, method.clone(), path).await;

                assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
            }
        }
    }

    #[tokio::test]
    async fn head_is_answered_like_get_without_a_body() {
        let (router, _storage, _folder) = app(fake_page);

        for path in ["/", "/assets/app-1a2b.js", "/api/health", "/api/chores"] {
            let got = get(&router, path).await;
            let (status, headers, body) = ask(&router, Method::HEAD, path).await;

            assert_eq!(status, got.0, "{path}");
            assert_eq!(headers, got.1, "{path}");
            assert_eq!(body, "", "{path}");
        }
    }

    #[tokio::test]
    async fn a_server_without_its_page_says_so() {
        let (router, _storage, _folder) = app(|_| None);

        let (status, headers, body) = get(&router, "/").await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            value(&headers, header::CONTENT_TYPE),
            "text/plain; charset=utf-8"
        );
        assert!(body.contains("cargo xtask build"), "{body}");
    }

    #[test]
    fn the_source_matches_the_version() {
        let tree = "https://github.com/VKrebs/ritournelle/tree";
        assert_eq!(default_source("0.1.0-dev"), format!("{tree}/main"));
        assert_eq!(default_source("0.1.0"), format!("{tree}/v0.1.0"));
    }

    #[tokio::test]
    async fn an_owner_can_name_another_source() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(folder.path()).unwrap());
        // Characters that would end or change a JSON text if written as they are.
        let named = source(Some(r#"https://example.org/a"b?c=\d"#.into())).unwrap();
        let router = router(storage, fake_page, &named, FirstStart::default());

        let (status, headers, body) = get(&router, "/api/about").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(value(&headers, header::CONTENT_TYPE), "application/json");
        assert_eq!(body, r#"{"source":"https://example.org/a\"b?c=\\d"}"#);
    }

    #[test]
    fn a_source_that_is_not_a_web_address_is_refused() {
        // The same whatever was refused, so that nothing of a value is echoed.
        let refusal = source(Some(String::new())).unwrap_err().to_string();
        for part in ["RITOURNELLE_SOURCE", "xn--"] {
            assert!(refusal.contains(part), "{refusal}");
        }
        for address in [
            "javascript:alert(1)",
            "example.org",
            "//example.org",
            "ftp://example.org",
            "HTTPS://example.org",
            "https://",
            "https:///path",
            "https://:443/",
            "https://example.org:port/",
            "https://example.org/a b",
            " https://example.org",
            "https://example.org\n",
            "https://example.org/\u{7f}",
            "https://example.org/\u{a0}",
            "https://someone@example.org",
            "https://someone:s3cret@example.org",
            // With a port, and a user name that is the host's own, so that the
            // address begins with the host.
            "https://git:s3cret@git:3000/me/repo",
            "https://example.org:s3cret@example.org:443/",
            "https://x@x:80",
            // Not in the form that a host name takes in an address.
            "https://ex\u{e4}mple.org/",
        ] {
            let error = source(Some(address.into())).map_err(|error| error.to_string());

            assert_eq!(error, Err(refusal.clone()), "{address:?}");
        }
        for address in [
            "https://example.org",
            "http://192.168.1.10:3000/me/ritournelle",
            "https://[::1]:8443/x",
            "https://example.org/~me?ref=a@b#readme",
        ] {
            assert_eq!(source(Some(address.into())).unwrap(), address);
        }
    }

    #[test]
    fn only_names_in_the_list_are_read() {
        let list = || ["index.html", "assets/app.js"].map(Cow::Borrowed);
        // Reads whatever it is asked for, as a disk would.
        let read = |name: &str| Some(name.to_owned());

        for name in ["index.html", "assets/app.js"] {
            assert_eq!(only_listed(list(), name, read).as_deref(), Some(name));
        }
        for name in [
            "..",
            "../secret",
            "assets/../index.html",
            "assets//app.js",
            "/index.html",
            "/etc/passwd",
            "%2e%2e/secret",
            "..%2fsecret",
            "assets%2fapp.js",
            "assets\\app.js",
            "..\\secret",
            "C:\\secret",
        ] {
            assert_eq!(only_listed(list(), name, read), None, "{name}");
        }
    }

    #[test]
    fn a_server_without_its_page_says_so_in_the_log() {
        let said = |page: Page| {
            let (log, _guard) = crate::log::captured::start("info");
            announce(page, "127.0.0.1:80".parse().unwrap());
            log.text()
        };
        let listening = "Listening on http://127.0.0.1:80\n";

        let without = said(|_| None);
        assert!(without.contains(MISSING_PAGE), "{without}");
        assert!(without.ends_with(listening), "{without}");
        let with = said(fake_page);
        assert!(!with.contains(MISSING_PAGE), "{with}");
        assert!(with.ends_with(listening), "{with}");
    }

    /// The time of the test runs by itself, and only when nothing else is to be done.
    #[tokio::test(start_paused = true)]
    async fn a_running_server_deletes_what_has_expired_every_hour() {
        let (_folder, storage) = crate::devices::only_a();
        storage
            .hold_database()
            .execute_batch("UPDATE invitation SET expires_at = 1")
            .unwrap();
        let storage = Arc::new(storage);
        let left = || -> i64 {
            let database = storage.hold_database();
            let count = "SELECT count(*) FROM invitation";
            database.query_row(count, [], |row| row.get(0)).unwrap()
        };
        let minutes = |count: u64| tokio::time::sleep(Duration::from_secs(60 * count));
        let clearing = tokio::spawn(clear_the_past_regularly(storage.clone()));

        minutes(59).await;
        assert_eq!(left(), 1);
        minutes(2).await;
        assert_eq!(left(), 0);

        // And again.
        let insert = "INSERT INTO invitation SELECT household_id, id, NULL, id, 1 FROM member
                      WHERE manager = 1";
        storage.hold_database().execute_batch(insert).unwrap();
        minutes(60).await;
        assert_eq!(left(), 0);
        clearing.abort();
    }

    /// Short, so that the tests do not take long.
    const HEADER_TIME: Duration = Duration::from_millis(300);

    /// Answers with a short time for headers, and a route that takes longer than it.
    async fn listening() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let slow = get_route(|| async {
            tokio::time::sleep(HEADER_TIME * 3).await;
            "done"
        });
        let long = get_route(|| async { vec![7; LONG_ANSWER] });
        let router = Router::new().route("/slow", slow).route("/long", long);
        tokio::spawn(answer(
            listener,
            router,
            std::future::pending(),
            HEADER_TIME,
            SHORT_PATIENCE,
        ));
        address
    }

    /// Sends, then reads until the server closes the connection.
    fn until_closed(address: SocketAddr, sent: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(sent.as_bytes()).unwrap();
        let mut received = String::new();
        stream
            .read_to_string(&mut received)
            .expect("the server did not close the connection");
        received
    }

    /// Longer than a busy machine may keep a client that does read from doing so.
    const SHORT_PATIENCE: Duration = Duration::from_secs(1);

    /// More than the system keeps on both sides for whoever does not read yet.
    const LONG_ANSWER: usize = 50_000_000;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_client_that_reads_nothing_is_disconnected() {
        let address = listening().await;
        let read_after = |pause: Duration| {
            let mut stream = TcpStream::connect(address).unwrap();
            let limit = Some(Duration::from_secs(5));
            stream.set_read_timeout(limit).unwrap();
            let asked = b"GET /long HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
            stream.write_all(asked).unwrap();
            thread::sleep(pause);
            let mut received = Vec::new();
            // Either end is fine: the connection may be reset.
            let _ = stream.read_to_end(&mut received);
            received.len()
        };

        assert!(read_after(Duration::ZERO) > LONG_ANSWER);
        assert!(read_after(SHORT_PATIENCE * 5 / 2) < LONG_ANSWER);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn half_a_request_line_is_disconnected() {
        let address = listening().await;

        assert_eq!(until_closed(address, "GET /sl"), "");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_idle_connection_is_disconnected() {
        let address = listening().await;

        // Answered, and then nothing more is asked.
        let received = until_closed(address, "GET /none HTTP/1.1\r\nHost: x\r\n\r\n");

        assert!(received.starts_with("HTTP/1.1 404 "), "{received}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_answer_is_not_cut() {
        let address = listening().await;
        let asked = "GET /slow HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";

        let received = until_closed(address, asked);

        assert!(received.starts_with("HTTP/1.1 200 "), "{received}");
        assert!(received.ends_with("done"), "{received}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_accept_is_tried_again_after_a_pause() {
        let start = tokio::time::Instant::now();
        let mut failures = 2;

        let connection = next_connection(|| {
            let outcome = if failures > 0 {
                failures -= 1;
                Err(io::Error::other("Too many open files"))
            } else {
                Ok("connection")
            };
            std::future::ready(outcome)
        })
        .await;

        assert_eq!(connection, "connection");
        assert_eq!(start.elapsed(), ACCEPT_PAUSE * 2);
    }
}
