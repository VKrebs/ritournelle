//! What every answer tells the browser, so that the page can load and contact
//! only its own server.

use axum::Router;
use axum::http::{HeaderName, HeaderValue, header};
use axum::middleware::map_response;
use axum::response::Response;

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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode};
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;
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
        let app = web::router(storage, |_| None, "https://example.org/");
        let crashing = headers(log::requests(Router::new().route("/crash", get(crash))));

        for (router, method, path, status) in [
            (&app, Method::GET, "/api/health", StatusCode::OK),
            (&app, Method::GET, "/api/chores", StatusCode::NOT_FOUND),
            (&app, Method::POST, "/", StatusCode::METHOD_NOT_ALLOWED),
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
