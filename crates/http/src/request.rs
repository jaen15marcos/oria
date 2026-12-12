//! What every request gets: an ID, one log line, the security headers, a `Cache-Control`, and
//! the error shape on every error.

use std::time::Instant;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;
use serde_json::json;
use tracing::Instrument;
use uuid::Uuid;

use crate::error::ApiError;

pub const REQUEST_ID_HEADER: &str = "x-request-id";

/// Paths whose last part is a secret that works by itself: an invitation to act for a
/// company, and an email's stop link (the API and the page each). Such a part is logged as
/// `*`, so whoever reads the log cannot use it.
const TOKEN_PATHS: [&str; 4] = [
    "/api/v1/employer/join/",
    "/employer/join/",
    "/api/v1/emails/stop/",
    "/stop/",
];

/// The path as it is logged: without its query string (`uri().path()` has none) and with a
/// secret part replaced.
pub fn logged_path(path: &str) -> std::borrow::Cow<'_, str> {
    match TOKEN_PATHS.iter().find(|prefix| path.starts_with(*prefix)) {
        Some(prefix) => format!("{prefix}*").into(),
        None => path.into(),
    }
}

/// The outermost layer. The ID is always ours: one sent by the client is not adopted, so a
/// client cannot forge or collide log lines. The path is logged without its query string,
/// because a query string can carry a token, and without a token it carries itself
/// (`logged_path`).
pub async fn handle(request: Request, next: Next) -> Response {
    let id = Uuid::now_v7().to_string();
    let span = tracing::info_span!(
        "request",
        request_id = %id,
        method = %request.method(),
        path = %logged_path(request.uri().path()),
    );
    let started = Instant::now();
    let response = next.run(request).instrument(span.clone()).await;

    let mut response = error_shape(response, &id);
    let value = HeaderValue::from_str(&id).expect("a UUID is a valid header value");
    response.headers_mut().insert(REQUEST_ID_HEADER, value);
    crate::headers::apply(response.headers_mut());
    crate::cache::apply(response.status(), response.headers_mut());
    span.in_scope(|| {
        tracing::info!(
            status = response.status().as_u16(),
            latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "request finished"
        );
    });
    response
}

/// Rewrites the body of every response with a status of 400 or above, whatever produced it,
/// so a library's own error text never reaches a client.
fn error_shape(response: Response, request_id: &str) -> Response {
    let status = response.status();
    if !status.is_client_error() && !status.is_server_error() {
        return response;
    }
    let (mut parts, _) = response.into_parts();
    let error = parts
        .extensions
        .remove::<ApiError>()
        .unwrap_or_else(|| ApiError::from_status(status));
    let body = json!({
        "error": { "code": error.code, "message": error.message, "request_id": request_id }
    });
    for name in [
        header::CONTENT_LENGTH,
        header::CONTENT_ENCODING,
        header::TRANSFER_ENCODING,
    ] {
        parts.headers.remove(name);
    }
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Response::from_parts(parts, Body::from(body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{get, send, static_dir};
    use axum::Router;

    fn app() -> Router {
        crate::router(&static_dir("request"), crate::test_support::no_database())
    }

    fn id_of(response: &Response) -> Uuid {
        let text = response.headers()[REQUEST_ID_HEADER].to_str().unwrap();
        Uuid::parse_str(text).expect("a UUID")
    }

    #[tokio::test]
    async fn request_id_is_a_uuid_v7_on_every_response() {
        for path in [
            "/healthz",
            "/readyz",
            "/api/v1/nothing",
            "/",
            "/assets/app.js",
            "/onboarding",
        ] {
            let response = get(app(), path).await;
            assert_eq!(id_of(&response).get_version_num(), 7, "{path}");
        }
    }

    #[tokio::test]
    async fn request_id_differs_between_requests() {
        let app = app();
        let first = id_of(&get(app.clone(), "/healthz").await);
        let second = id_of(&get(app, "/healthz").await);
        assert_ne!(first, second);
    }

    #[tokio::test]
    async fn request_id_from_the_client_is_not_adopted() {
        let sent = "018f0000-0000-7000-8000-000000000000";
        let request = Request::get("/healthz")
            .header(REQUEST_ID_HEADER, sent)
            .body(Body::empty())
            .unwrap();
        let response = send(app(), request).await;
        let values = response.headers().get_all(REQUEST_ID_HEADER);
        assert_eq!(values.iter().count(), 1);
        assert_ne!(id_of(&response).to_string(), sent);
    }
}
