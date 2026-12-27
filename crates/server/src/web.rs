//! What the server answers over HTTP, and how it starts and stops.

use std::borrow::Cow;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::RustEmbed;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::storage::Storage;

/// How long requests in progress may take once the server was asked to stop.
const LAST_REQUESTS: Duration = Duration::from_secs(5);

const MISSING_PAGE: &str = "The web page is missing from this program. Build it, and the \
                            program again, with `cargo xtask build`.";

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
}

pub fn router(storage: Arc<Storage>, page: Page) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .fallback(other)
        .with_state(App { storage, page })
}

/// Serves until the program is asked to stop.
#[tokio::main]
pub async fn serve(listen: SocketAddr, storage: Storage) -> Result<()> {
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
    if embedded("index.html").is_none() {
        eprintln!("{MISSING_PAGE}");
    }
    eprintln!("Listening on http://{address}");

    let (stopping, stopped) = oneshot::channel();
    let server = axum::serve(listener, router(Arc::new(storage), embedded)).with_graceful_shutdown(
        async move {
            stop.await;
            eprintln!("Stopping.");
            // Fails only if nobody waits any more.
            let _ = stopping.send(());
        },
    );
    // A connection that stays open must not keep the server running.
    let too_long = async {
        let _ = stopped.await;
        tokio::time::sleep(LAST_REQUESTS).await;
    };
    tokio::select! {
        served = server => served.context("The server stopped working. Start it again."),
        () = too_long => Ok(()),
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

/// Every address without a route of its own.
async fn other(State(app): State<App>, method: Method, uri: Uri) -> Response {
    let path = uri.path();
    // Never the web page, so that a wrong address is not taken for an answer.
    if path == "/api" || path.starts_with("/api/") {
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

fn file(name: &str, content: Cow<'static, [u8]>, cache: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, content_type(name)),
        (header::CACHE_CONTROL, cache),
    ];
    (headers, content).into_response()
}

fn json(status: StatusCode, body: &'static str) -> Response {
    let headers = [(header::CONTENT_TYPE, "application/json")];
    (status, headers, body).into_response()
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

/// A file of the built page. Only a name in its list is read: a debug build
/// reads from the disk, where another name could lead elsewhere.
fn embedded(name: &str) -> Option<Cow<'static, [u8]>> {
    if !Built::iter().any(|file| file == name) {
        return None;
    }
    Built::get(name).map(|file| file.data)
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Method, Request, StatusCode, header};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;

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
        (router(storage.clone(), page), storage, folder)
    }

    async fn ask(router: &Router, method: Method, path: &str) -> (StatusCode, HeaderMap, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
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
    fn only_files_of_the_built_page_are_read() {
        // In a debug build the files are read from the disk, where `..` would lead out.
        for name in [
            "../package.json",
            "assets/../index.html",
            "assets//index.html",
            "/index.html",
            "%2e%2e/package.json",
            "..%2fpackage.json",
        ] {
            assert!(embedded(name).is_none(), "{name}");
        }
    }
}
