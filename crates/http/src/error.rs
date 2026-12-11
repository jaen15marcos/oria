//! The one error shape of spec 7.2: `{ "error": { "code", "message", "request_id" } }`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// How long a client told the server is busy waits before trying again.
const RETRY_AFTER_SECONDS: &str = "5";

/// An error a client may see. The request ID is added on the way out (`request::handle`),
/// so a handler only names the status, a stable code and a message written for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
}

impl ApiError {
    /// An error a person can act on: `code` for the app to tell cases apart, `message` to show as it is.
    pub fn new(status: StatusCode, code: &str, message: &str) -> Self {
        Self {
            status,
            code: code.to_owned(),
            message: message.to_owned(),
        }
    }

    /// 404, also for what exists but is not this person's: whether it exists is not theirs to learn.
    pub fn not_found() -> Self {
        Self::from_status(StatusCode::NOT_FOUND)
    }

    /// The server has more to do than it can take on right now (every database connection
    /// is in use, or too many passwords are being checked at once). Nothing was changed; the
    /// client is told to try again shortly (`Retry-After`) instead of being kept waiting.
    pub fn busy() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
            "oria is very busy right now. Try again in a few seconds.",
        )
    }

    /// The error for a response that something other than a handler produced (the router, a
    /// library, a panic). It says no more than the status does.
    pub fn from_status(status: StatusCode) -> Self {
        if status.is_server_error() {
            return Self::new(
                status,
                "internal_error",
                "Something went wrong on our side.",
            );
        }
        let reason = status.canonical_reason().unwrap_or("Request refused");
        let code = reason.to_lowercase().replace([' ', '-'], "_");
        Self::new(status, &code, reason)
    }
}

impl IntoResponse for ApiError {
    /// The body is written by `request::handle`, which knows the request ID.
    fn into_response(self) -> Response {
        let mut response = self.status.into_response();
        if self.status == StatusCode::SERVICE_UNAVAILABLE {
            response.headers_mut().insert(
                axum::http::header::RETRY_AFTER,
                axum::http::HeaderValue::from_static(RETRY_AFTER_SECONDS),
            );
        }
        response.extensions_mut().insert(self);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{body_json, body_text, get, send};
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, header};
    use axum::routing::get as on_get;

    fn app() -> Router {
        let routes = Router::new()
            .route(
                "/teapot",
                on_get(|| async {
                    ApiError::new(StatusCode::IM_A_TEAPOT, "teapot", "This is a teapot.")
                }),
            )
            .route(
                "/panic",
                on_get(|| async {
                    if true {
                        panic!("seeded panic detail");
                    }
                }),
            )
            .route(
                "/library",
                on_get(|| async { (StatusCode::BAD_REQUEST, "seeded library detail") }),
            )
            .route(
                "/broken",
                on_get(|| async { (StatusCode::BAD_GATEWAY, "seeded upstream detail") }),
            );
        crate::with_middleware(routes.merge(crate::routes(crate::test_support::no_database())))
    }

    /// Asserts the body is exactly the error shape and returns (code, message).
    async fn error_shape(response: Response) -> (String, String) {
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/json",
            "content type"
        );
        let request_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = body_json(response).await;
        let top = body.as_object().expect("an object");
        assert_eq!(top.keys().collect::<Vec<_>>(), ["error"]);
        let error = top["error"].as_object().expect("an object");
        let mut keys = error.keys().map(String::as_str).collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(keys, ["code", "message", "request_id"]);
        assert_eq!(error["request_id"], request_id.as_str());
        (
            error["code"].as_str().unwrap().to_owned(),
            error["message"].as_str().unwrap().to_owned(),
        )
    }

    #[tokio::test]
    async fn error_unknown_api_path_is_404_in_the_shape() {
        for path in ["/api", "/api/", "/api/v1/nothing", "/api/v1/nothing?x=1"] {
            let response = get(app(), path).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            let (code, message) = error_shape(response).await;
            assert_eq!(code, "not_found", "{path}");
            assert_eq!(message, "Not Found", "{path}");
        }
    }

    #[tokio::test]
    async fn error_from_a_handler_keeps_status_code_and_message() {
        let response = get(app(), "/teapot").await;
        assert_eq!(response.status(), StatusCode::IM_A_TEAPOT);
        let (code, message) = error_shape(response).await;
        assert_eq!(code, "teapot");
        assert_eq!(message, "This is a teapot.");
    }

    #[tokio::test]
    async fn error_wrong_method_is_405_in_the_shape() {
        let request = Request::post("/healthz").body(Body::empty()).unwrap();
        let response = send(app(), request).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()[header::ALLOW], "GET,HEAD");
        let (code, _) = error_shape(response).await;
        assert_eq!(code, "method_not_allowed");
    }

    #[tokio::test]
    async fn error_panic_is_500_in_the_shape_without_the_panic_message() {
        let response = get(app(), "/panic").await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let (code, message) = error_shape(response).await;
        assert_eq!(code, "internal_error");
        assert!(!message.contains("seeded"), "{message}");
    }

    #[tokio::test]
    async fn error_body_from_elsewhere_is_replaced_by_the_shape() {
        let response = get(app(), "/library").await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let (code, message) = error_shape(response).await;
        assert_eq!(code, "bad_request");
        assert_eq!(message, "Bad Request");

        let response = get(app(), "/broken").await;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        let text = body_text(response).await;
        assert!(!text.contains("seeded"), "{text}");
        assert!(text.contains("internal_error"), "{text}");
    }

    #[test]
    fn error_for_a_status_without_a_name_still_has_a_code() {
        let error = ApiError::from_status(StatusCode::from_u16(499).unwrap());
        assert_eq!(error.code, "request_refused");
    }
}
