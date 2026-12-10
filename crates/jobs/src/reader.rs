//! Reading a board over HTTP: a conditional request (ETag, Last-Modified), a clear user
//! agent, and at least a second between two requests to the same host (spec 7.4).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use serde_json::Value;

use crate::{Posting, Source, postings};

/// The public hosts of the three boards; tests point them at a local stand-in.
#[derive(Debug, Clone)]
pub struct Bases {
    pub greenhouse: String,
    pub lever: String,
    pub ashby: String,
}

impl Default for Bases {
    fn default() -> Self {
        Self {
            greenhouse: "https://boards-api.greenhouse.io".into(),
            lever: "https://api.lever.co".into(),
            ashby: "https://api.ashbyhq.com".into(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Fetched {
    /// The board has not changed since the last read.
    NotModified,
    Postings {
        postings: Vec<Posting>,
        /// Every posting on the board, in Canada or not.
        total: usize,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The board does not exist (any more): switch it off.
    Gone,
    Failed(String),
}

pub struct Reader {
    client: reqwest::Client,
    bases: Bases,
    gap: Duration,
    last: Mutex<HashMap<String, Instant>>,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new(Bases::default(), Duration::from_secs(1))
    }
}

impl Reader {
    pub fn new(bases: Bases, gap: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .user_agent(concat!(
                "oria-jobs/",
                env!("CARGO_PKG_VERSION"),
                " (job index for candidates in Canada)"
            ))
            .build()
            .expect("a client with a timeout and a user agent builds");
        Self {
            client,
            bases,
            gap,
            last: Mutex::default(),
        }
    }

    fn address(&self, source: Source, board: &str) -> String {
        match source {
            Source::Greenhouse => {
                format!(
                    "{}/v1/boards/{board}/jobs?content=true&pay_transparency=true",
                    self.bases.greenhouse
                )
            }
            Source::Lever => format!("{}/v0/postings/{board}?mode=json", self.bases.lever),
            Source::Ashby => format!(
                "{}/posting-api/job-board/{board}?includeCompensation=true",
                self.bases.ashby
            ),
        }
    }

    /// Waits until a second has passed since the last request to `host`.
    async fn wait_for(&self, host: &str) {
        let wait = {
            let mut last = self
                .last
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = Instant::now();
            let next = last.get(host).map_or(now, |at| (*at + self.gap).max(now));
            last.insert(host.to_owned(), next);
            next - now
        };
        tokio::time::sleep(wait).await;
    }

    /// A Greenhouse board's own name (`/v1/boards/{token}`), to check a discovered token.
    pub async fn board_name(&self, board: &str) -> Option<String> {
        if !board
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        {
            return None;
        }
        self.wait_for(Source::Greenhouse.as_str()).await;
        let address = format!("{}/v1/boards/{board}", self.bases.greenhouse);
        let answer: Value = self
            .client
            .get(address)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        answer
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    pub async fn read(
        &self,
        source: Source,
        board: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<Fetched, ReadError> {
        if board.is_empty()
            || !board
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        {
            return Err(ReadError::Failed("not a board name".into()));
        }
        let address = self.address(source, board);
        self.wait_for(source.as_str()).await;
        let mut request = self.client.get(&address);
        if let Some(etag) = etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(last_modified) = last_modified {
            request = request.header(IF_MODIFIED_SINCE, last_modified);
        }
        let response = request
            .send()
            .await
            .map_err(|_| ReadError::Failed("the board did not answer".into()))?;
        match response.status() {
            StatusCode::NOT_MODIFIED => return Ok(Fetched::NotModified),
            StatusCode::NOT_FOUND => return Err(ReadError::Gone),
            status if !status.is_success() => {
                return Err(ReadError::Failed(format!("status {}", status.as_u16())));
            }
            _ => {}
        }
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let (etag, last_modified) = (header(ETAG), header(LAST_MODIFIED));
        let answer: Value = response
            .json()
            .await
            .map_err(|_| ReadError::Failed("the board's answer was not JSON".into()))?;
        Ok(Fetched::Postings {
            postings: postings(source, &answer),
            total: crate::count(source, &answer),
            etag,
            last_modified,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::http::{HeaderMap, StatusCode as Status};
    use axum::routing::get;

    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    /// A stand-in for the three hosts, answering 304 when the ETag matches.
    async fn boards() -> (Bases, Arc<Mutex<Vec<HeaderMap>>>) {
        let seen: Arc<Mutex<Vec<HeaderMap>>> = Arc::default();
        let answer = |name: &'static str, seen: Arc<Mutex<Vec<HeaderMap>>>| {
            move |headers: HeaderMap| {
                let seen = seen.clone();
                async move {
                    seen.lock().unwrap().push(headers.clone());
                    if headers.get("if-none-match").and_then(|v| v.to_str().ok()) == Some("\"v1\"")
                    {
                        return (Status::NOT_MODIFIED, [("etag", "\"v1\"")], String::new());
                    }
                    (Status::OK, [("etag", "\"v1\"")], fixture(name))
                }
            }
        };
        let app = axum::Router::new()
            .route(
                "/v1/boards/faire/jobs",
                get(answer("greenhouse.json", seen.clone())),
            )
            .route(
                "/v0/postings/wealthsimple",
                get(answer("lever.json", seen.clone())),
            )
            .route(
                "/posting-api/job-board/cohere",
                get(answer("ashby.json", seen.clone())),
            )
            .route(
                "/v0/postings/broken",
                get(|| async { (Status::OK, "<html>") }),
            )
            .route(
                "/v0/postings/busy",
                get(|| async { Status::SERVICE_UNAVAILABLE }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (
            Bases {
                greenhouse: base.clone(),
                lever: base.clone(),
                ashby: base,
            },
            seen,
        )
    }

    #[tokio::test]
    async fn each_board_is_read_with_its_address_and_a_conditional_request() {
        let (bases, seen) = boards().await;
        let reader = Reader::new(bases, Duration::ZERO);
        let Fetched::Postings { postings, etag, .. } = reader
            .read(Source::Greenhouse, "faire", None, None)
            .await
            .unwrap()
        else {
            panic!("the board was not read");
        };
        assert_eq!((postings.len(), etag.as_deref()), (3, Some("\"v1\"")));
        assert_eq!(
            reader
                .read(
                    Source::Greenhouse,
                    "faire",
                    Some("\"v1\""),
                    Some("Tue, 01 Dec 2026 10:00:00 GMT")
                )
                .await,
            Ok(Fetched::NotModified)
        );
        let headers = seen.lock().unwrap()[1].clone();
        assert_eq!(
            headers["if-modified-since"],
            "Tue, 01 Dec 2026 10:00:00 GMT"
        );
        assert!(
            headers["user-agent"]
                .to_str()
                .unwrap()
                .starts_with("oria-jobs/")
        );
        assert!(matches!(
            reader.read(Source::Lever, "wealthsimple", None, None).await,
            Ok(Fetched::Postings { .. })
        ));
        assert!(matches!(
            reader.read(Source::Ashby, "cohere", None, None).await,
            Ok(Fetched::Postings { .. })
        ));
        assert_eq!(
            reader.read(Source::Ashby, "nobody", None, None).await,
            Err(ReadError::Gone)
        );
        assert_eq!(
            reader.read(Source::Lever, "busy", None, None).await,
            Err(ReadError::Failed("status 503".into()))
        );
        assert!(matches!(
            reader.read(Source::Lever, "broken", None, None).await,
            Err(ReadError::Failed(_))
        ));
        assert!(matches!(
            reader.read(Source::Lever, "../../etc", None, None).await,
            Err(ReadError::Failed(_))
        ));
        let nowhere = Reader::new(
            Bases {
                lever: "http://127.0.0.1:9".into(),
                ..Bases::default()
            },
            Duration::ZERO,
        );
        assert!(matches!(
            nowhere.read(Source::Lever, "x", None, None).await,
            Err(ReadError::Failed(_))
        ));
    }

    #[tokio::test]
    async fn two_requests_to_one_host_are_a_gap_apart() {
        let (bases, _) = boards().await;
        let reader = Reader::new(bases, Duration::from_millis(150));
        let started = Instant::now();
        for _ in 0..3 {
            let _ = reader.read(Source::Lever, "wealthsimple", None, None).await;
        }
        assert!(
            started.elapsed() >= Duration::from_millis(300),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(Bases::default().lever, "https://api.lever.co");
        let _ = Reader::default();
    }
}
