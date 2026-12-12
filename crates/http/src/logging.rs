//! JSON-line logs through `tracing` (spec 7.8). Never log CV text, self-identification,
//! email bodies, passwords, tokens or keys.

use tracing::{Level, Subscriber};
use tracing_subscriber::fmt::MakeWriter;

/// One JSON object per line: `timestamp`, `level`, `target` (the crate and module),
/// `fields`, and the enclosing `span` (inside a request: its ID, method and path).
pub fn subscriber<W>(writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing_subscriber::fmt()
        .json()
        .with_max_level(Level::INFO)
        .with_writer(writer)
        .finish()
}

/// Sends the process's logs to standard output and replaces Rust's panic report, which
/// writes the panic message to standard error as plain text. A panic message can quote the
/// data being handled, so a panic is logged as one line with its place in the code only.
/// Does not replace a logger that is already set.
pub fn init() {
    let _ = tracing::subscriber::set_global_default(subscriber(std::io::stdout));
    std::panic::set_hook(Box::new(|panic| {
        let location = panic.location().map(ToString::to_string);
        tracing::error!(location, "panic");
    }));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_support::{get, send, static_dir};
    use axum::body::Body;
    use axum::http::{Request, header};
    use serde_json::Value;
    use std::io;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub(crate) struct Capture(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Capture {
        pub(crate) fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }

        pub(crate) fn lines(&self) -> Vec<Value> {
            self.text()
                .lines()
                .map(|line| serde_json::from_str(line).expect("each line is one JSON object"))
                .collect()
        }
    }

    /// Captures what this thread logs until the guard is dropped.
    ///
    /// While a process has exactly one subscriber, `tracing` decides whether a log statement
    /// is on by asking the thread that reaches it first. If that is another test's thread,
    /// which has no subscriber, the statement is cached as off and this thread's line is
    /// lost. A second subscriber kept for the life of the test process makes `tracing` ask
    /// every subscriber instead. The server sets one global subscriber and is not affected.
    pub(crate) fn capture() -> (Capture, tracing::subscriber::DefaultGuard) {
        static SECOND: std::sync::OnceLock<tracing::Dispatch> = std::sync::OnceLock::new();
        SECOND.get_or_init(|| tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default()));
        let capture = Capture::default();
        let writer = capture.clone();
        let guard = tracing::subscriber::set_default(subscriber(move || writer.clone()));
        (capture, guard)
    }

    /// Text that must never be in a log: what the secrets this product handles look like.
    const SECRET_PATTERNS: [&str; 14] = [
        "sk-ant-",
        "x-api-key",
        "authorization",
        "bearer ",
        "cookie",
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "sk_live_",
        "whsec_",
        "-----begin",
    ];

    fn secret_pattern_in(log: &str) -> Option<&'static str> {
        let log = log.to_lowercase();
        SECRET_PATTERNS
            .into_iter()
            .find(|pattern| log.contains(pattern))
    }

    #[tokio::test]
    async fn logging_writes_one_json_line_per_request_with_its_id() {
        let (log, _guard) = capture();
        let app = crate::router(
            &static_dir("logging-line"),
            crate::test_support::no_database(),
        );
        let response = get(app, "/healthz?probe=1").await;
        let request_id = response.headers()["x-request-id"].to_str().unwrap();

        let lines = log.lines();
        assert_eq!(lines.len(), 1, "{}", log.text());
        let line = &lines[0];
        assert!(line["timestamp"].as_str().unwrap().ends_with('Z'));
        assert_eq!(line["level"], "INFO");
        assert_eq!(line["target"], "http::request");
        assert_eq!(line["span"]["request_id"], request_id);
        assert_eq!(line["span"]["method"], "GET");
        assert_eq!(line["span"]["path"], "/healthz");
        assert_eq!(line["fields"]["message"], "request finished");
        assert_eq!(line["fields"]["status"], 200);
        assert!(line["fields"]["latency_ms"].is_u64());
    }

    #[tokio::test]
    async fn logging_an_error_and_a_panic_carry_the_request_id() {
        let (log, _guard) = capture();
        let app = crate::with_middleware(crate::routes(crate::test_support::no_database()).route(
            "/panic",
            axum::routing::get(|| async {
                if true {
                    panic!("seeded panic detail");
                }
            }),
        ));
        let response = get(app, "/panic").await;
        let request_id = response.headers()["x-request-id"].to_str().unwrap();

        let lines = log.lines();
        assert_eq!(lines.len(), 2, "{}", log.text());
        assert_eq!(lines[0]["level"], "ERROR");
        assert_eq!(lines[0]["target"], "http");
        assert_eq!(lines[1]["fields"]["status"], 500);
        for line in &lines {
            assert_eq!(line["span"]["request_id"], request_id);
        }
        assert!(!log.text().contains("seeded"), "{}", log.text());
    }

    #[tokio::test]
    async fn logging_below_info_is_not_written() {
        let (log, _guard) = capture();
        tracing::debug!("seeded debug line");
        tracing::info!("seeded info line");
        assert_eq!(log.lines().len(), 1, "{}", log.text());
    }

    #[tokio::test]
    async fn logging_leaves_no_secret_from_a_request_in_the_output() {
        let seeded = [
            "sk_live_51Hseededkey",
            "seeded-session-value",
            "seeded-link-value",
            "hunter2-seeded",
            "whsec_seededbody",
        ];
        let (log, _guard) = capture();
        let app = crate::router(
            &static_dir("logging-secrets"),
            crate::test_support::no_database(),
        );
        // A secret can also be part of the path itself: an invitation and a stop link, as
        // the API and as the page the browser opens.
        let in_path = "a1b2c3seededpathtoken";
        for path in [
            "/healthz".to_owned(),
            "/api/v1/sign-in".to_owned(),
            "/onboarding".to_owned(),
            format!("/api/v1/employer/join/{in_path}"),
            format!("/employer/join/{in_path}"),
            format!("/api/v1/emails/stop/{in_path}"),
            format!("/stop/{in_path}"),
        ] {
            let uri = format!("{path}?token={}&password={}", seeded[2], seeded[3]);
            let request = Request::post(uri)
                .header(header::AUTHORIZATION, format!("Bearer {}", seeded[0]))
                .header(header::COOKIE, format!("id={}", seeded[1]))
                .body(Body::from(format!(r#"{{"key":"{}"}}"#, seeded[4])))
                .unwrap();
            send(app.clone(), request).await;
        }

        let text = log.text();
        assert_eq!(
            log.lines().len(),
            7,
            "nothing was logged, so nothing was checked: {text}"
        );
        assert!(text.contains(r#""path":"/stop/*""#), "{text}");
        for secret in seeded.into_iter().chain([in_path]) {
            assert!(!text.contains(secret), "{secret} is in the log: {text}");
        }
        assert_eq!(secret_pattern_in(&text), None, "{text}");
    }

    #[test]
    fn logging_secret_scanner_rejects_each_pattern() {
        for line in [
            r#"{"fields":{"headers":"Authorization: Basic abc"}}"#,
            r#"{"fields":{"message":"sent Bearer abc"}}"#,
            r#"{"fields":{"headers":"Cookie: id=abc"}}"#,
            r#"{"span":{"path":"/x?password=abc"}}"#,
            r#"{"fields":{"passwd":"abc"}}"#,
            r#"{"fields":{"client_secret":"abc"}}"#,
            r#"{"span":{"path":"/x?token=abc"}}"#,
            r#"{"fields":{"api_key":"abc"}}"#,
            r#"{"fields":{"apiKey":"abc"}}"#,
            r#"{"fields":{"message":"sk_live_abc"}}"#,
            r#"{"fields":{"message":"whsec_abc"}}"#,
            r#"{"fields":{"message":"-----BEGIN PRIVATE KEY-----"}}"#,
            r#"{"fields":{"message":"key sk-ant-api03-abc"}}"#,
            r#"{"fields":{"headers":"x-api-key: abc"}}"#,
        ] {
            assert!(secret_pattern_in(line).is_some(), "{line}");
        }
        let found: std::collections::BTreeSet<_> = SECRET_PATTERNS.into_iter().collect();
        assert_eq!(found.len(), 14);
        assert_eq!(
            secret_pattern_in(r#"{"fields":{"message":"request finished","status":200}}"#),
            None
        );
    }
}
