//! Routes, sessions, rate limits, request IDs, static files, health and server-sent events.

pub mod config;
pub mod error;
pub mod flags;
pub mod health;
pub mod logging;
pub mod request;

use std::any::Any;
use std::path::Path;

use axum::Router;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::services::{ServeDir, ServeFile};

use crate::config::Config;
use crate::error::ApiError;

/// The whole application: the routes, then the built front end for every other path. The
/// front end routes in the browser, so an unknown path answers with `index.html`.
pub fn router(static_dir: &Path) -> Router {
    let front_end =
        ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));
    with_middleware(routes().fallback_service(front_end))
}

/// The routes the server answers itself. An unknown path under `/api` is an error, never
/// the front end.
fn routes() -> Router {
    Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/api", any(api_not_found))
        .route("/api/", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
}

async fn api_not_found() -> ApiError {
    ApiError::not_found()
}

/// What wraps every route: a panic becomes a 500, and `request::handle` (outermost) gives
/// the request its ID, its log line and the error shape.
fn with_middleware(router: Router) -> Router {
    router
        .layer(CatchPanicLayer::custom(panicked))
        .layer(axum::middleware::from_fn(request::handle))
}

/// The panic message is not logged, here or by the panic hook (`logging::init`): it can quote
/// the data the handler was working on. This line ties the panic to its request.
fn panicked(_: Box<dyn Any + Send + 'static>) -> Response {
    tracing::error!("a request handler panicked");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// Runs the binary in the mode named on the command line.
pub async fn run(mode: Option<&str>) -> Result<(), String> {
    match mode {
        Some("web") => {
            let config = Config::from_env().map_err(|error| error.to_string())?;
            serve(&config).await
        }
        Some("worker") => Err("the worker mode is not built yet: it arrives with the queue".into()),
        Some(other) => Err(format!("unknown mode '{other}': use web or worker")),
        None => Err("usage: app <web|worker>".into()),
    }
}

async fn serve(config: &Config) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|error| format!("cannot listen on {}: {error}", config.bind))?;
    logging::init();
    tracing::info!(bind = %config.bind, "listening");
    axum::serve(listener, router(&config.static_dir))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod test_support {
    use std::path::PathBuf;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use axum::response::Response;
    use tower::ServiceExt;

    pub async fn send(app: Router, request: Request<Body>) -> Response {
        app.oneshot(request).await.expect("the router cannot fail")
    }

    pub async fn get(app: Router, path: &str) -> Response {
        send(app, Request::get(path).body(Body::empty()).unwrap()).await
    }

    pub async fn body_text(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    pub async fn body_json(response: Response) -> serde_json::Value {
        serde_json::from_str(&body_text(response).await).expect("a JSON body")
    }

    /// A fresh directory that looks like a built front end, with a file beside it that must
    /// never be served.
    pub fn static_dir(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("http-test-{}-{name}", std::process::id()));
        let dir = root.join("dist");
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(
            dir.join("index.html"),
            "<!doctype html><title>front end</title>",
        )
        .unwrap();
        std::fs::write(dir.join("assets/app.js"), "console.log('asset')").unwrap();
        std::fs::write(
            root.join("outside.txt"),
            "seeded file outside the directory",
        )
        .unwrap();
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{body_text, get, static_dir};
    use axum::http::header;

    #[tokio::test]
    async fn static_files_are_served_from_the_directory() {
        let app = router(&static_dir("served"));
        let response = get(app.clone(), "/assets/app.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/javascript");
        assert_eq!(body_text(response).await, "console.log('asset')");

        let response = get(app, "/").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(body_text(response).await.contains("front end"));
    }

    #[tokio::test]
    async fn static_files_unknown_path_answers_with_index_html() {
        let app = router(&static_dir("fallback"));
        for path in ["/onboarding/3", "/assets/missing.js", "/apiary"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(body_text(response).await.contains("front end"), "{path}");
        }
    }

    #[tokio::test]
    async fn static_files_never_answer_under_api_or_for_the_server_routes() {
        let app = router(&static_dir("api"));
        for path in ["/api", "/api/", "/api/v1/nothing", "/api/index.html"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert!(!body_text(response).await.contains("front end"), "{path}");
        }
        let response = get(app, "/healthz").await;
        assert!(body_text(response).await.contains("ok"));
    }

    #[tokio::test]
    async fn static_files_outside_the_directory_are_not_served() {
        let app = router(&static_dir("outside"));
        for path in [
            "/../outside.txt",
            "/..%2Foutside.txt",
            "/assets/../../outside.txt",
        ] {
            let response = get(app.clone(), path).await;
            assert!(!body_text(response).await.contains("seeded"), "{path}");
        }
    }

    #[tokio::test]
    async fn run_refuses_a_missing_an_unknown_and_an_unbuilt_mode() {
        assert!(run(None).await.unwrap_err().contains("usage"));
        assert!(run(Some("serve")).await.unwrap_err().contains("'serve'"));
        assert!(run(Some("worker")).await.unwrap_err().contains("worker"));
    }

    #[tokio::test]
    async fn serve_reports_an_address_it_cannot_listen_on() {
        // 192.0.2.1 is reserved for documentation (RFC 5737): no machine has it.
        let config = Config {
            bind: "192.0.2.1:8080".parse().unwrap(),
            static_dir: static_dir("serve"),
        };
        let error = serve(&config).await.unwrap_err();
        assert!(error.contains("cannot listen on 192.0.2.1:8080"), "{error}");
    }
}
