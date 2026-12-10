//! The origin check of spec section 11 (CSRF): a state-changing request that a browser says
//! came from another site is refused before any handler runs (`docs/tasks/M0-11.md`).

use axum::extract::Request;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

const SEC_FETCH_SITE: &str = "sec-fetch-site";

/// Applied to every path. A refusal is an `ApiError`, so `request::handle` gives it the error
/// shape, the request ID and the security headers like any other answer.
pub async fn check(request: Request, next: Next) -> Response {
    if allowed(&request) {
        next.run(request).await
    } else {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "cross_origin_request",
            "This request came from another site and was refused.",
        )
        .into_response()
    }
}

/// `Sec-Fetch-Site` first, when the browser sent it; then `Origin` against the request's
/// host. A request with neither is not a browser acting for another site, so it passes
/// (`docs/decisions/OPEN.md` #49).
fn allowed(request: &Request) -> bool {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return true;
    }
    let headers = request.headers();
    if let Some(site) = only(headers, SEC_FETCH_SITE) {
        return matches!(site, Some("same-origin" | "none"));
    }
    match only(headers, header::ORIGIN.as_str()) {
        None => true,
        Some(origin) => origin.is_some_and(|origin| same_host(origin, host(request))),
    }
}

/// `None` when the header is absent; `Some(None)` when it is there but cannot be trusted
/// (sent twice, or not text), which every caller refuses.
fn only<'a>(headers: &'a HeaderMap, name: &str) -> Option<Option<&'a str>> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?;
    if values.next().is_some() {
        return Some(None);
    }
    Some(first.to_str().ok())
}

/// The `Host` header, or the authority of the request target when there is none (HTTP/2).
fn host(request: &Request) -> Option<&str> {
    match only(request.headers(), header::HOST.as_str()) {
        Some(host) => host,
        None => request
            .uri()
            .authority()
            .map(|authority| authority.as_str()),
    }
}

/// The origin must be the scheme and exactly the host: no path, no user information. The
/// scheme is not compared, because behind the balancer's TLS the server cannot know its own.
fn same_host(origin: &str, host: Option<&str>) -> bool {
    let Some(host) = host.filter(|host| !host.is_empty()) else {
        return false;
    };
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    rest.is_some_and(|rest| rest.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::test_support::{body_json, no_database, send, static_dir};
    use axum::Router;
    use axum::body::Body;
    use axum::http::HeaderValue;
    use axum::routing::any;

    const HOST: &str = "app.example";

    /// Header names and raw values, in the order they are sent.
    type Headers<'a> = Vec<(&'a str, &'a [u8])>;

    /// A route that counts the requests that reached it, behind the real middleware.
    fn counted() -> (Router, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        let route = any(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            async { "reached" }
        });
        let app = crate::with_middleware(Router::new().route("/api/v1/change", route));
        (app, count)
    }

    fn request(method: &str, headers: &[(&str, &[u8])]) -> Request {
        let mut request = Request::builder()
            .method(method)
            .uri("/api/v1/change")
            .body(Body::empty())
            .unwrap();
        for (name, value) in headers {
            let value = HeaderValue::from_bytes(value).unwrap();
            let name = header::HeaderName::from_bytes(name.as_bytes()).unwrap();
            request.headers_mut().append(name, value);
        }
        request
    }

    async fn refused(response: Response, context: &str) {
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{context}");
        assert!(
            response
                .headers()
                .contains_key(header::CONTENT_SECURITY_POLICY),
            "security headers on {context}"
        );
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "cross_origin_request", "{context}");
    }

    /// Each request is refused and none of them reaches the handler.
    async fn all_refused(requests: Vec<(String, Request)>) {
        let (app, count) = counted();
        for (context, request) in requests {
            refused(send(app.clone(), request).await, &context).await;
        }
        assert_eq!(count.load(Ordering::SeqCst), 0, "a refused request ran");
    }

    /// Each request reaches the handler.
    async fn all_reached(requests: Vec<(String, Request)>) {
        let (app, count) = counted();
        let total = requests.len();
        for (context, request) in requests {
            let response = send(app.clone(), request).await;
            assert_eq!(response.status(), StatusCode::OK, "{context}");
        }
        assert_eq!(count.load(Ordering::SeqCst), total);
    }

    #[tokio::test]
    async fn origin_check_refuses_a_forged_origin() {
        let forged: &[(&str, &[u8])] = &[
            ("host", HOST.as_bytes()),
            ("origin", b"https://attacker.example"),
        ];
        let requests = ["POST", "PUT", "PATCH", "DELETE"]
            .into_iter()
            .map(|method| (method.to_owned(), request(method, forged)))
            .collect();
        all_refused(requests).await;
    }

    #[tokio::test]
    async fn origin_check_refuses_another_site_by_fetch_metadata() {
        let origin = format!("https://{HOST}");
        let cases: [(&str, Vec<&[u8]>); 4] = [
            ("cross-site", vec![b"cross-site"]),
            ("same-site", vec![b"same-site"]),
            ("unknown value", vec![b"same-origin-ish"]),
            ("two values", vec![b"same-origin", b"same-origin"]),
        ];
        let requests = cases
            .into_iter()
            .map(|(context, values)| {
                let mut headers: Vec<(&str, &[u8])> =
                    vec![("host", HOST.as_bytes()), ("origin", origin.as_bytes())];
                headers.extend(values.into_iter().map(|value| (SEC_FETCH_SITE, value)));
                (context.to_owned(), request("POST", &headers))
            })
            .collect();
        all_refused(requests).await;
    }

    #[tokio::test]
    async fn origin_check_refuses_a_malformed_or_near_origin() {
        let host = HOST.as_bytes();
        let cases: Vec<(&str, Headers)> = vec![
            ("null", vec![("host", host), ("origin", b"null")]),
            ("empty", vec![("host", host), ("origin", b"")]),
            (
                "another port",
                vec![("host", host), ("origin", b"https://app.example:8443")],
            ),
            (
                "a longer host",
                vec![
                    ("host", host),
                    ("origin", b"https://app.example.attacker.example"),
                ],
            ),
            (
                "a host that ends with ours",
                vec![("host", host), ("origin", b"https://evilapp.example")],
            ),
            (
                "a path",
                vec![("host", host), ("origin", b"https://app.example/")],
            ),
            (
                "user information",
                vec![("host", host), ("origin", b"https://attacker@app.example")],
            ),
            (
                "another scheme",
                vec![("host", host), ("origin", b"ftp://app.example")],
            ),
            (
                "no scheme",
                vec![("host", host), ("origin", b"app.example")],
            ),
            (
                "two origins",
                vec![
                    ("host", host),
                    ("origin", b"https://app.example"),
                    ("origin", b"https://app.example"),
                ],
            ),
            (
                "not UTF-8",
                vec![("host", host), ("origin", b"https://app.example\xff")],
            ),
            (
                "no host to compare with",
                vec![("origin", b"https://app.example")],
            ),
            (
                "an empty host",
                vec![("host", b""), ("origin", b"https://")],
            ),
            (
                "two hosts",
                vec![
                    ("host", host),
                    ("host", host),
                    ("origin", b"https://app.example"),
                ],
            ),
        ];
        let requests = cases
            .into_iter()
            .map(|(context, headers)| (context.to_owned(), request("POST", &headers)))
            .collect();
        all_refused(requests).await;
    }

    #[tokio::test]
    async fn origin_check_allows_the_same_origin() {
        let host = HOST.as_bytes();
        let mut requests: Vec<(String, Request)> = [
            (
                "fetch metadata same-origin",
                vec![("host", host), (SEC_FETCH_SITE, b"same-origin".as_slice())],
            ),
            (
                "fetch metadata none",
                vec![("host", host), (SEC_FETCH_SITE, b"none")],
            ),
            (
                "https",
                vec![("host", host), ("origin", b"https://app.example")],
            ),
            (
                "http",
                vec![("host", host), ("origin", b"http://app.example")],
            ),
            (
                "with a port",
                vec![
                    ("host", b"localhost:8080"),
                    ("origin", b"http://localhost:8080"),
                ],
            ),
            (
                "another case",
                vec![("host", host), ("origin", b"https://APP.example")],
            ),
        ]
        .into_iter()
        .map(|(context, headers)| (context.to_owned(), request("POST", &headers)))
        .collect();
        let mut http2 = Request::post(format!("https://{HOST}/api/v1/change"))
            .body(Body::empty())
            .unwrap();
        http2.headers_mut().insert(
            header::ORIGIN,
            HeaderValue::from_static("https://app.example"),
        );
        requests.push(("the host from the request target".to_owned(), http2));
        all_reached(requests).await;
    }

    #[tokio::test]
    async fn origin_check_allows_a_request_without_browser_headers() {
        let requests = vec![
            ("no headers".to_owned(), request("POST", &[])),
            (
                "a host only".to_owned(),
                request("POST", &[("host", HOST.as_bytes())]),
            ),
        ];
        all_reached(requests).await;
    }

    #[tokio::test]
    async fn origin_check_lets_safe_methods_through() {
        let forged: &[(&str, &[u8])] = &[
            ("host", HOST.as_bytes()),
            ("origin", b"https://attacker.example"),
            (SEC_FETCH_SITE, b"cross-site"),
        ];
        let requests = ["GET", "HEAD", "OPTIONS"]
            .into_iter()
            .map(|method| (method.to_owned(), request(method, forged)))
            .collect();
        all_reached(requests).await;
    }

    #[tokio::test]
    async fn origin_check_runs_before_routing() {
        let app = crate::router(&static_dir("origin"), no_database());
        for path in ["/api/v1/nothing", "/healthz", "/onboarding"] {
            let mut forged = Request::post(path).body(Body::empty()).unwrap();
            let headers = forged.headers_mut();
            headers.insert(header::HOST, HeaderValue::from_static(HOST));
            headers.insert(
                header::ORIGIN,
                HeaderValue::from_static("https://attacker.example"),
            );
            refused(send(app.clone(), forged).await, path).await;
        }
    }
}
