//! The security headers every response carries (spec section 11: script injection, session
//! theft), whatever produced it: a route, an error, a panic or a file of the front end.

use axum::http::{HeaderMap, HeaderName, HeaderValue, header};

/// Everything is refused unless listed, and what is listed comes from this origin only: no
/// inline script, no `eval`, no `style` attribute in markup, no plug-in, no frame around the
/// page, no `<base>`. The one exception is `style-src-elem 'unsafe-inline'`: the sheet's scroll
/// lock (Radix Dialog) adds a `<style>` element at run time, and without it the page behind an
/// open sheet scrolls (`docs/decisions/OPEN.md` #47). A screen that needs more (an image host,
/// a payment redirect) adds it here with a test.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; \
     style-src 'self'; style-src-elem 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; \
     manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// Browsers ignore this header on a plain-HTTP answer, so it is safe on a developer's machine
/// and takes effect behind the balancer's TLS. One year, this host only
/// (`docs/decisions/OPEN.md` #46).
pub const STRICT_TRANSPORT_SECURITY: &str = "max-age=31536000";

const HEADERS: [(HeaderName, &str); 7] = [
    (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
    (header::STRICT_TRANSPORT_SECURITY, STRICT_TRANSPORT_SECURITY),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::X_FRAME_OPTIONS, "DENY"),
    (header::REFERRER_POLICY, "strict-origin-when-cross-origin"),
    (
        HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    ),
    (
        HeaderName::from_static("permissions-policy"),
        "camera=(), geolocation=(), microphone=()",
    ),
];

/// Sets each header to our value. A value a handler or a library set for the same name is
/// replaced, so no route can loosen the policy by accident.
pub fn apply(headers: &mut HeaderMap) {
    for (name, value) in HEADERS {
        headers.insert(name, HeaderValue::from_static(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{get, no_database, send, static_dir};
    use axum::Router;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::routing::get as route_get;

    fn app() -> Router {
        crate::router(&static_dir("headers"), no_database())
    }

    fn one<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
        let mut values = headers.get_all(name).iter();
        let value = values
            .next()
            .unwrap_or_else(|| panic!("{name} is missing"))
            .to_str()
            .unwrap();
        assert!(values.next().is_none(), "{name} is set twice");
        value
    }

    fn assert_all(headers: &HeaderMap, context: &str) {
        for (name, value) in HEADERS {
            assert_eq!(one(headers, name.as_str()), value, "{name} on {context}");
        }
    }

    #[tokio::test]
    async fn security_headers_are_on_every_kind_of_response() {
        for (path, status) in [
            ("/", StatusCode::OK),
            ("/assets/app.js", StatusCode::OK),
            ("/onboarding/3", StatusCode::OK),
            ("/healthz", StatusCode::OK),
            ("/readyz", StatusCode::SERVICE_UNAVAILABLE),
            ("/api/v1/nothing", StatusCode::NOT_FOUND),
        ] {
            let response = get(app(), path).await;
            assert_eq!(response.status(), status, "{path}");
            assert_all(response.headers(), path);
        }
        let post = Request::post("/healthz").body(Body::empty()).unwrap();
        let response = send(app(), post).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_all(response.headers(), "a refused method");
    }

    #[tokio::test]
    async fn security_headers_are_on_the_answer_to_a_panic() {
        async fn panics() -> &'static str {
            panic!("seeded panic")
        }
        let app = crate::with_middleware(Router::new().route("/panics", route_get(panics)));
        let response = get(app, "/panics").await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_all(response.headers(), "a panic");
    }

    #[tokio::test]
    async fn security_headers_from_a_handler_are_replaced_not_added_to() {
        async fn loosens() -> ([(HeaderName, &'static str); 2], &'static str) {
            let headers = [
                (header::CONTENT_SECURITY_POLICY, "default-src *"),
                (header::X_FRAME_OPTIONS, "ALLOWALL"),
            ];
            (headers, "ok")
        }
        let app = crate::with_middleware(Router::new().route("/loosens", route_get(loosens)));
        let response = get(app, "/loosens").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_all(response.headers(), "a handler that set its own");
    }

    /// The policy as a browser reads it: directive name, then its sources.
    fn directives() -> Vec<(&'static str, Vec<&'static str>)> {
        CONTENT_SECURITY_POLICY
            .split(';')
            .map(|directive| {
                let mut words = directive.split_whitespace();
                (words.next().expect("a directive name"), words.collect())
            })
            .collect()
    }

    #[test]
    fn content_security_policy_is_exactly_the_strict_list() {
        assert_eq!(
            directives(),
            [
                ("default-src", vec!["'none'"]),
                ("script-src", vec!["'self'"]),
                ("style-src", vec!["'self'"]),
                ("style-src-elem", vec!["'self'", "'unsafe-inline'"]),
                ("img-src", vec!["'self'", "data:"]),
                ("font-src", vec!["'self'"]),
                ("connect-src", vec!["'self'"]),
                ("manifest-src", vec!["'self'"]),
                ("base-uri", vec!["'none'"]),
                ("form-action", vec!["'self'"]),
                ("frame-ancestors", vec!["'none'"]),
            ]
        );
    }

    #[test]
    fn content_security_policy_allows_no_inline_script_no_eval_and_no_other_origin() {
        for (name, sources) in directives() {
            for source in sources {
                let allowed = matches!(source, "'self'" | "'none'")
                    || (name == "img-src" && source == "data:")
                    || (name == "style-src-elem" && source == "'unsafe-inline'");
                assert!(allowed, "{name} allows {source}");
            }
        }
    }
}
