//! What is logged, and how. Nothing that a request contains is ever written:
//! the log goes to standard error, where others than the household may read it.

use std::any::Any;
use std::io;
use std::panic::{self, PanicHookInfo};
use std::time::Instant;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{MatchedPath, Request};
use axum::http::{Method, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use tower_http::catch_panic::CatchPanicLayer;
use tracing::level_filters::LevelFilter;
use tracing::{Subscriber, debug, error, warn};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::web;

/// The name under which this program logs, its libraries under theirs.
const PROGRAM: &str = "ritournelle";

/// Starts the log, as `RITOURNELLE_LOG` asks.
pub fn start(setting: &str) -> Result<()> {
    let targets = filter(setting).with_context(|| {
        format!(
            "RITOURNELLE_LOG cannot be \"{setting}\". Use error, warn, info, debug, trace or \
             off, and name parts of the program if you need to, such as info,hyper=debug."
        )
    })?;
    subscriber(targets, io::stderr)
        .try_init()
        .context("Could not start the log.")?;
    // For every thread, and for the whole run: a crash during the start loses
    // its message too, which is simpler than changing hooks, and the place in
    // the code is enough to find it.
    panic::set_hook(Box::new(report_crash));
    Ok(())
}

/// Logs the requests to this router, and turns a crash in one into an answer.
pub fn requests(router: Router) -> Router {
    router
        .layer(CatchPanicLayer::custom(crashed))
        // Around the above, so that a crash is logged as the answer it got.
        .layer(from_fn(log_request))
}

/// Reads a setting such as `info,hyper=debug`. A level alone is for this
/// program; libraries follow it only as far as warnings, as they may print what
/// a request contains. `None` if the setting cannot be used.
fn filter(setting: &str) -> Option<Targets> {
    let mut level = LevelFilter::INFO;
    let mut named = Vec::new();
    let parts = setting.split(',').map(str::trim);
    for part in parts.filter(|part| !part.is_empty()) {
        match part.split_once('=') {
            Some(("", _)) => return None,
            Some((name, of_name)) => named.push((name, of_name.parse::<LevelFilter>().ok()?)),
            None => level = part.parse().ok()?,
        }
    }
    let targets = Targets::new()
        .with_default(level.min(LevelFilter::WARN))
        .with_target(PROGRAM, level)
        .with_targets(named);
    Some(targets)
}

/// One line per event, with the time in UTC and without colours.
fn subscriber<W>(targets: Targets, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let lines = tracing_subscriber::fmt::layer()
        .with_writer(writer)
        // A log that cannot be written is no reason to stop serving.
        .log_internal_errors(false);
    tracing_subscriber::registry().with(lines).with(targets)
}

/// Says where the program crashed. Never the message, which may hold what a
/// request contained.
fn report_crash(crash: &PanicHookInfo) {
    let place = crash.location().map(|at| {
        let file = shorten(at.file());
        format!("{file}:{}:{}", at.line(), at.column())
    });
    error!(
        "A crash at {}. Please report this problem.",
        place.as_deref().unwrap_or("an unknown place")
    );
}

/// A source file as the log names it, the same on every system. The compiler
/// gives files of libraries with their folder on the machine that built the
/// program, which may hold a user name.
fn shorten(file: &str) -> String {
    let file = file.replace('\\', "/");
    // From the root, or from a drive such as `C:`.
    if !file.starts_with('/') && file.get(1..2) != Some(":") {
        return file;
    }
    // A downloaded library: from its own folder, which follows the index's.
    let library = file
        .split_once("/registry/src/")
        .and_then(|(_, rest)| rest.split_once('/'));
    if let Some((_, library)) = library {
        return library.to_owned();
    }
    let start = file.rfind("/src/").or_else(|| file.rfind('/'));
    start.map_or(file.as_str(), |at| &file[at + 1..]).to_owned()
}

/// The answer to a request that crashed, which says nothing of why.
fn crashed(_message: Box<dyn Any + Send>) -> Response {
    web::json(StatusCode::INTERNAL_SERVER_ERROR, r#"{"error":"internal"}"#)
}

async fn log_request(request: Request, next: Next) -> Response {
    // Copied before the request is handed on. Nothing else of it is kept.
    let method = known(request.method());
    let route = match request.extensions().get::<MatchedPath>() {
        Some(pattern) => pattern.as_str().to_owned(),
        None if web::is_api(request.uri().path()) => "(unknown)".to_owned(),
        None => "(page)".to_owned(),
    };
    let start = Instant::now();

    let response = next.run(request).await;

    let status = response.status();
    let code = status.as_u16();
    let time = start.elapsed().as_millis();
    if status.is_server_error() {
        warn!("{method} {route} {code} {time}ms");
    } else {
        debug!("{method} {route} {code} {time}ms");
    }
    response
}

/// A method is any word the client likes, so only the standard ones are written.
fn known(method: &Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "CONNECT" => "CONNECT",
        "OPTIONS" => "OPTIONS",
        "TRACE" => "TRACE",
        "PATCH" => "PATCH",
        _ => "(other)",
    }
}

/// Catches what a test logs, written as the program would write it.
#[cfg(test)]
pub mod captured {
    use std::io::{self, Write};
    use std::sync::{Arc, LazyLock, Mutex};

    use tracing::Dispatch;
    use tracing::subscriber::DefaultGuard;

    #[derive(Clone, Default)]
    pub struct Log(Arc<Mutex<Vec<u8>>>);

    impl Log {
        pub fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Log {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A log that takes nothing. As long as `tracing` knows one log alone, whether
    /// a line is ever written is decided by the thread that reaches it first: a
    /// test beside the one that listens could silence that line for it.
    static SECOND: LazyLock<Dispatch> = LazyLock::new(|| {
        let nothing = super::filter("off").unwrap();
        Dispatch::new(super::subscriber(nothing, io::sink))
    });

    /// Logs of this thread only, until the guard is dropped.
    pub fn start(setting: &str) -> (Log, DefaultGuard) {
        LazyLock::force(&SECOND);
        let log = Log::default();
        let writer = log.clone();
        let targets = super::filter(setting).unwrap();
        let guard =
            tracing::subscriber::set_default(super::subscriber(targets, move || writer.clone()));
        (log, guard)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::panic;
    use std::process::Command;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode, header};
    use axum::routing::get;
    use tower::ServiceExt;
    use tracing::Level;

    use super::*;

    /// The status, the type and the body of the answer.
    async fn ask(router: &Router, method: &str, path: &str) -> (StatusCode, String, String) {
        let request = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).unwrap())
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let (parts, body) = router.clone().oneshot(request).await.unwrap().into_parts();
        let kind = parts.headers.get(header::CONTENT_TYPE);
        let kind = kind.map_or("", |kind| kind.to_str().unwrap()).to_owned();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        (
            parts.status,
            kind,
            String::from_utf8(body.to_vec()).unwrap(),
        )
    }

    async fn crash() -> &'static str {
        panic!("s3cret-marker")
    }

    /// Reports crashes of this thread as the program does, until the returned
    /// function is called. The hook belongs to the whole test process, so other
    /// threads keep the one they had, and only one test at a time changes it.
    fn report_crashes_of_this_thread() -> impl FnOnce() {
        static CHANGING: Mutex<()> = Mutex::new(());
        let turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let this = thread::current().id();
        let previous = Arc::new(panic::take_hook());
        let others = previous.clone();
        panic::set_hook(Box::new(move |crash| {
            if thread::current().id() == this {
                report_crash(crash);
            } else {
                others(crash);
            }
        }));
        move || {
            panic::set_hook(Box::new(move |crash| previous(crash)));
            drop(turn);
        }
    }

    #[tokio::test]
    async fn a_crash_in_a_request_is_contained() {
        let (log, _guard) = captured::start("trace");
        let restore = report_crashes_of_this_thread();
        let router = requests(
            Router::new()
                .route("/crash", get(crash))
                .route("/fine", get(|| async { "fine" })),
        );

        let (status, kind, body) = ask(&router, "GET", "/crash").await;
        let next = ask(&router, "GET", "/fine").await;
        // Before the assertions, or a failing one would hide its message.
        restore();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(kind, "application/json");
        assert_eq!(body, r#"{"error":"internal"}"#);
        assert_eq!(next.0, StatusCode::OK);
        let log = log.text();
        // The same on every system, so that owners report the same text.
        assert!(log.contains("at crates/server/src/log.rs:"), "{log}");
        assert!(log.contains("GET /crash 500 "), "{log}");
        assert!(!log.contains("s3cret-marker"), "{log}");
    }

    #[test]
    fn starting_the_log_keeps_crash_messages_out() {
        // The hook and the log are the whole process's, so they are tried in
        // another one: this test again, which then crashes.
        const CHILD: &str = "RITOURNELLE_TEST_CRASH";
        if env::var_os(CHILD).is_some() {
            start("info").unwrap();
            panic!("s3cret-marker");
        }
        let name = "log::tests::starting_the_log_keeps_crash_messages_out";

        let child = Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();

        assert!(!child.status.success(), "{child:?}");
        let errors = String::from_utf8(child.stderr).unwrap();
        assert!(
            errors.contains("A crash at crates/server/src/log.rs:"),
            "{errors}"
        );
        assert!(!errors.contains("s3cret-marker"), "{errors}");
    }

    #[test]
    fn a_place_in_the_code_names_no_folder_of_this_machine() {
        for (file, shown) in [
            ("crates/server/src/web.rs", "crates/server/src/web.rs"),
            (r"crates\server\src\web.rs", "crates/server/src/web.rs"),
            (
                "/home/alice/.cargo/registry/src/index.crates.io-1949cf8c/hyper-1.13.1/src/proto/h1/io.rs",
                "hyper-1.13.1/src/proto/h1/io.rs",
            ),
            (
                r"C:\Users\Alice\.cargo\registry\src\index.crates.io-1949cf8c\hyper-1.13.1\src\lib.rs",
                "hyper-1.13.1/src/lib.rs",
            ),
            (
                "/home/alice/.cargo/git/checkouts/axum-1a2b/3c4d/axum/src/lib.rs",
                "src/lib.rs",
            ),
            (
                "/rustc/1a2b3c/library/core/src/slice/index.rs",
                "src/slice/index.rs",
            ),
            (r"D:\Alice\vendor\thing\src\lib.rs", "src/lib.rs"),
            (r"\\server\Alice\src\lib.rs", "src/lib.rs"),
            ("/home/alice/generated/table.rs", "table.rs"),
            (r"C:\Users\Alice\table.rs", "table.rs"),
        ] {
            assert_eq!(shorten(file), shown, "{file}");
        }
    }

    #[tokio::test]
    async fn a_request_appears_without_its_address() {
        let (log, _guard) = captured::start("debug");
        let router = requests(Router::new().route("/api/chores/{id}", get(|| async { "" })));

        ask(&router, "GET", "/api/chores/kitchen?from=list").await;
        ask(&router, "GET", "/somewhere").await;
        ask(&router, "GET", "/api/elsewhere").await;
        ask(&router, "BREW", "/api/chores/kitchen").await;

        let log = log.text();
        for line in [
            "GET /api/chores/{id} 200 ",
            "GET (page) 404 ",
            "GET (unknown) 404 ",
            "(other) /api/chores/{id} 405 ",
        ] {
            assert!(log.contains(line), "{line}: {log}");
        }
        assert!(!log.contains("kitchen"), "{log}");
        assert_eq!(log.lines().count(), 4, "{log}");
        assert!(log.lines().all(|line| line.ends_with("ms")), "{log}");
    }

    #[tokio::test]
    async fn only_failures_appear_unless_asked_for_more() {
        let (log, _guard) = captured::start("info");
        let broken = || async { StatusCode::SERVICE_UNAVAILABLE };
        let router = requests(
            Router::new()
                .route("/fine", get(|| async { "" }))
                .route("/broken", get(broken)),
        );

        ask(&router, "GET", "/fine").await;
        ask(&router, "GET", "/broken").await;

        let log = log.text();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains(" WARN "), "{log}");
        assert!(log.contains("GET /broken 503 "), "{log}");
        // The time is in UTC, and there is no colour.
        assert!(log.split(' ').next().unwrap().ends_with('Z'), "{log}");
        assert!(!log.contains('\u{1b}'), "{log}");
    }

    #[test]
    fn libraries_log_warnings_at_most_unless_named() {
        let enabled = |setting: &str, target: &str, level: Level| {
            filter(setting).unwrap().would_enable(target, &level)
        };

        for setting in ["trace", "debug", "info"] {
            for library in ["hyper", "hyper_util", "axum", "tokio", "rusqlite"] {
                assert!(
                    enabled(setting, library, Level::WARN),
                    "{setting} {library}"
                );
                assert!(
                    !enabled(setting, library, Level::INFO),
                    "{setting} {library}"
                );
            }
        }
        assert!(enabled("trace", "ritournelle::log", Level::TRACE));
        assert!(!enabled("info", "ritournelle::log", Level::DEBUG));
        // Asking for less silences the libraries too.
        assert!(!enabled("error", "hyper", Level::WARN));
        assert!(!enabled("off", "hyper", Level::ERROR));
        assert!(enabled("info,hyper=debug", "hyper", Level::DEBUG));
        assert!(enabled("hyper=debug", "ritournelle::web", Level::INFO));
        assert!(enabled(
            "ritournelle=debug",
            "ritournelle::web",
            Level::DEBUG
        ));
        // An empty setting is the same as none.
        assert!(enabled("", "ritournelle::web", Level::INFO));
    }

    #[test]
    fn a_setting_that_is_no_level_is_refused() {
        // A lone word would otherwise name a part of the program, at every level.
        for setting in ["loud", "inf", "info,loud", "hyper=loud", "=debug", "a=b=c"] {
            assert!(filter(setting).is_none(), "{setting}");
        }
    }
}
