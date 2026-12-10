//! How each response may be kept by a browser or a proxy (`docs/tasks/M0-12.md`): content-hashed
//! assets for a year, the front end's page revalidated on every load, everything else and every
//! error never stored.

use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;

/// Vite writes only content-hashed file names under `assets/`: a changed file gets a new name,
/// so a name never needs to be asked for again (`docs/decisions/OPEN.md` #50).
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The front end's page and any other file of the build: kept, but checked on every load, so a
/// deploy is seen at once.
pub const REVALIDATE: &str = "no-cache";

/// The API, the health routes and every error.
pub const NO_STORE: &str = "no-store";

const ASSETS: &str = "/assets/";

/// The layer around the front end: under `/assets/` immutable, anything else revalidated. The
/// assets service answers only a file (200, 206, 304) or an error, never a redirect (a directory
/// is a 404, `crate::router`), and an error is made `no-store` later, by `apply`.
pub async fn front_end(request: Request, next: Next) -> Response {
    let value = if request.uri().path().starts_with(ASSETS) {
        IMMUTABLE
    } else {
        REVALIDATE
    };
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    response
}

/// Called on every response by `request::handle`: an error is never stored, whatever was set;
/// any other response without a value of its own is not stored either.
pub fn apply(status: StatusCode, headers: &mut HeaderMap) {
    if status.is_client_error()
        || status.is_server_error()
        || !headers.contains_key(header::CACHE_CONTROL)
    {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{body_json, body_text, get, no_database, send, static_dir};
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get as route_get;

    fn app(name: &str) -> Router {
        crate::router(&static_dir(name), no_database())
    }

    fn the_one(response: &Response) -> &str {
        let mut values = response.headers().get_all(header::CACHE_CONTROL).iter();
        let value = values.next().expect("a Cache-Control header");
        assert!(values.next().is_none(), "Cache-Control is set twice");
        value.to_str().unwrap()
    }

    #[tokio::test]
    async fn cache_control_hashed_assets_are_immutable() {
        let response = get(app("cache-asset"), "/assets/app.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(the_one(&response), IMMUTABLE);
        assert_eq!(body_text(response).await, "console.log('asset')");
    }

    #[tokio::test]
    async fn cache_control_an_unchanged_asset_stays_immutable() {
        let app = app("cache-304");
        let first = get(app.clone(), "/assets/app.js").await;
        let modified = first.headers()[header::LAST_MODIFIED].clone();
        let request = Request::get("/assets/app.js")
            .header(header::IF_MODIFIED_SINCE, modified)
            .body(Body::empty())
            .unwrap();
        let response = send(app, request).await;
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(the_one(&response), IMMUTABLE);
    }

    #[tokio::test]
    async fn cache_control_the_front_end_page_is_revalidated() {
        let app = app("cache-page");
        for path in ["/", "/index.html", "/onboarding/3"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(the_one(&response), REVALIDATE, "{path}");
            assert!(body_text(response).await.contains("front end"), "{path}");
        }
    }

    #[tokio::test]
    async fn cache_control_a_missing_asset_is_not_found_and_not_stored() {
        let app = app("cache-missing");
        for path in [
            "/assets/missing.js",
            "/assets/nested/missing.js",
            "/assets/",
        ] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert_eq!(the_one(&response), NO_STORE, "{path}");
            let body = body_json(response).await;
            assert_eq!(body["error"]["code"], "not_found", "{path}");
        }
    }

    #[tokio::test]
    async fn cache_control_a_directory_under_assets_is_not_found_and_not_stored() {
        let dir = static_dir("cache-directory");
        std::fs::create_dir_all(dir.join("assets/nested")).unwrap();
        let app = crate::router(&dir, no_database());
        for path in ["/assets/nested", "/assets/nested/"] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert!(!response.headers().contains_key(header::LOCATION), "{path}");
            assert_eq!(the_one(&response), NO_STORE, "{path}");
        }
    }

    #[tokio::test]
    async fn cache_control_server_routes_are_not_stored() {
        let app = app("cache-server");
        for (path, status) in [
            ("/healthz", StatusCode::OK),
            ("/readyz", StatusCode::SERVICE_UNAVAILABLE),
            ("/api/v1/nothing", StatusCode::NOT_FOUND),
        ] {
            let response = get(app.clone(), path).await;
            assert_eq!(response.status(), status, "{path}");
            assert_eq!(the_one(&response), NO_STORE, "{path}");
        }
        let refused = Request::post("/healthz").body(Body::empty()).unwrap();
        let response = send(app.clone(), refused).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(the_one(&response), NO_STORE, "a refused method");

        let forged = Request::post("/")
            .header(header::HOST, "app.example")
            .header(header::ORIGIN, "https://attacker.example")
            .body(Body::empty())
            .unwrap();
        let response = send(app, forged).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(the_one(&response), NO_STORE, "a forged origin");
    }

    #[tokio::test]
    async fn cache_control_a_handler_may_set_its_own_on_success_only() {
        async fn own() -> ([(header::HeaderName, &'static str); 1], &'static str) {
            ([(header::CACHE_CONTROL, "private, max-age=60")], "ok")
        }
        async fn own_error() -> (StatusCode, [(header::HeaderName, &'static str); 1]) {
            let headers = [(header::CACHE_CONTROL, "private, max-age=60")];
            (StatusCode::NOT_FOUND, headers)
        }
        let routes = Router::new()
            .route("/own", route_get(own))
            .route("/own-error", route_get(own_error));
        let app = crate::with_middleware(routes);

        let response = get(app.clone(), "/own").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(the_one(&response), "private, max-age=60");

        let response = get(app, "/own-error").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(the_one(&response), NO_STORE);
    }
}
