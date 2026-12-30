//! What keeps the app and other sites apart. Every answer tells the browser that the
//! page can load and contact only its own server, and every request that may change
//! something has to come from that page.

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn, map_response};
use axum::response::{IntoResponse, Response};

use crate::web;

/// Scripts, styles and everything else come from this server only.
/// `wasm-unsafe-eval` lets the page run the shared rules, not other code.
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
    style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; manifest-src 'self'; \
    worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

const HEADERS: [(HeaderName, HeaderValue); 5] = [
    (
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_POLICY),
    ),
    (
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ),
    // An address may hold a secret, such as an invitation: never pass it on.
    (
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    ),
    (
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    ),
    (
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), geolocation=(), microphone=()"),
    ),
];

/// Puts the headers on every answer of this router, errors included. Add it
/// last, so that no other layer answers without them.
pub fn headers(router: Router) -> Router {
    router.layer(map_response(protect))
}

async fn protect(mut response: Response) -> Response {
    for (name, value) in HEADERS {
        response.headers_mut().insert(name, value);
    }
    response
}

/// Refuses every request to `/api` that does more than read, unless it comes from the
/// app's own page: another site could otherwise use the session of whoever visits it.
/// Nothing else of the request is looked at before.
pub fn only_from_our_page(router: Router) -> Router {
    router.layer(from_fn(check_page))
}

async fn check_page(request: Request, next: Next) -> Response {
    let reads = [Method::GET, Method::HEAD].contains(request.method());
    if reads || !web::is_api(request.uri().path()) || from_our_page(request.headers()) {
        return next.run(request).await;
    }
    let refused = web::json(StatusCode::FORBIDDEN, r#"{"error":"wrong_origin"}"#);
    ([(header::CACHE_CONTROL, "no-store")], refused).into_response()
}

/// Whether a browser says that its page is from this server. A page cannot change these
/// headers.
///
/// Browsers send `Sec-Fetch-Site` only to an address that they trust, with HTTPS or on
/// the same machine. Elsewhere, such as `http://192.168.1.10:8080`, the host that the
/// page came from has to be the one that is asked. A program that sends neither is
/// refused too.
///
/// Whether that page came over HTTP or HTTPS is not looked at: behind a proxy, the server
/// does not know which it should be. That is enough. Over HTTPS, every browser that can
/// run the app sends `Sec-Fetch-Site`, and there a page of `http://` is another site.
/// Over HTTP, whoever is on the way can change everything as it is.
fn from_our_page(headers: &HeaderMap) -> bool {
    const SITE: HeaderName = HeaderName::from_static("sec-fetch-site");
    if headers.contains_key(SITE) {
        return only(headers, SITE) == Some("same-origin");
    }
    let (Some(origin), Some(asked)) = (only(headers, header::ORIGIN), only(headers, header::HOST))
    else {
        return false;
    };
    // A browser leaves out the port that its scheme has anyway, and a proxy may add it.
    [("https://", ":443"), ("http://", ":80")]
        .into_iter()
        .filter_map(|(scheme, port)| Some((origin.strip_prefix(scheme)?, port)))
        .any(|(page, port)| {
            let is = |host: &str| !host.is_empty() && page.eq_ignore_ascii_case(host);
            is(asked) || asked.strip_suffix(port).is_some_and(is)
        })
}

/// The value of a header that is there once.
fn only(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    values.next().is_none().then(|| value.to_str().ok())?
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode};
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;
    use crate::first_start::FirstStart;
    use crate::storage::Storage;
    use crate::{log, web};

    const EXPECTED: [(&str, &str); 5] = [
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; \
             font-src 'self'; img-src 'self'; connect-src 'self'; manifest-src 'self'; \
             worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        (
            "permissions-policy",
            "camera=(), geolocation=(), microphone=()",
        ),
    ];

    async fn crash() -> &'static str {
        panic!("a crash for the test")
    }

    #[tokio::test]
    async fn every_answer_is_protected() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(folder.path()).unwrap());
        // Without its page, so that `/` is answered with 503.
        let app = web::router(
            storage,
            |_| None,
            "https://example.org/",
            FirstStart::default(),
        );
        let crashing = headers(log::requests(Router::new().route("/crash", get(crash))));

        for (router, method, path, status) in [
            (&app, Method::GET, "/api/health", StatusCode::OK),
            (&app, Method::GET, "/api/chores", StatusCode::NOT_FOUND),
            (&app, Method::POST, "/", StatusCode::METHOD_NOT_ALLOWED),
            // The tests of `api` have every case of a request from elsewhere.
            (
                &app,
                Method::POST,
                "/api/health",
                StatusCode::METHOD_NOT_ALLOWED,
            ),
            (&app, Method::GET, "/", StatusCode::SERVICE_UNAVAILABLE),
            (
                &crashing,
                Method::GET,
                "/crash",
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ] {
            let request = Request::builder()
                .method(method.clone())
                .uri(path)
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap();

            let answer = router.clone().oneshot(request).await.unwrap();

            assert_eq!(answer.status(), status, "{method} {path}");
            for (name, value) in EXPECTED {
                let got = answer.headers().get(name).map(|got| got.to_str().unwrap());
                assert_eq!(got, Some(value), "{method} {path} {name}");
            }
        }
    }
}
