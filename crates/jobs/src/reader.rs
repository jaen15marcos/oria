//! Reading a board over HTTP: a conditional request (ETag, Last-Modified), a clear user
//! agent, and at least a second between two requests to the same host (spec 7.4).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use serde_json::Value;

use crate::{Posting, Source, postings};

/// The public host of each source; tests point them at a local stand-in.
#[derive(Debug, Clone)]
pub struct Bases {
    pub greenhouse: String,
    pub lever: String,
    pub ashby: String,
    pub smartrecruiters: String,
    pub workable: String,
    /// Recruitee has a host per company: `{board}` is replaced by the board.
    pub recruitee: String,
    pub adzuna: String,
}

impl Default for Bases {
    fn default() -> Self {
        Self {
            greenhouse: "https://boards-api.greenhouse.io".into(),
            lever: "https://api.lever.co".into(),
            ashby: "https://api.ashbyhq.com".into(),
            smartrecruiters: "https://api.smartrecruiters.com".into(),
            workable: "https://apply.workable.com".into(),
            recruitee: "https://{board}.recruitee.com".into(),
            adzuna: "https://api.adzuna.com".into(),
        }
    }
}

impl Bases {
    /// Every source at one address (tests' local stand-ins; Recruitee under `/recruitee/`).
    pub fn all(base: &str) -> Self {
        Self {
            greenhouse: base.into(),
            lever: base.into(),
            ashby: base.into(),
            smartrecruiters: base.into(),
            workable: base.into(),
            recruitee: format!("{base}/recruitee/{{board}}"),
            adzuna: base.into(),
        }
    }
}

/// SmartRecruiters pages: at most this many, of [`PAGE`] postings each.
const PAGES: usize = 10;
const PAGE: usize = 100;

/// The largest answer read from a board. The largest seen (a few thousand postings with
/// their descriptions) is under a tenth of this; beyond it the answer is refused, so a broken
/// or hostile board cannot fill the worker's memory.
pub const MAX_ANSWER_BYTES: usize = 128 * 1024 * 1024;

/// A board token goes into an address (for Recruitee, into the host): only letters, digits,
/// `-`, `_` and single inner dots.
fn is_board_name(board: &str) -> bool {
    !board.is_empty()
        && board
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !board.starts_with('.')
        && !board.ends_with('.')
        && !board.contains("..")
}

/// The answer as JSON, read piece by piece and given up once it passes `most` bytes.
async fn json_within(mut response: reqwest::Response, most: usize) -> Option<Value> {
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await.ok()? {
        if body.len() + piece.len() > most {
            return None;
        }
        body.extend_from_slice(&piece);
    }
    serde_json::from_slice(&body).ok()
}

#[derive(Debug, PartialEq)]
pub enum Fetched {
    /// The board has not changed since the last read.
    NotModified,
    Postings {
        postings: Vec<Posting>,
        /// Every posting on the board, in Canada or not.
        total: usize,
        /// The company name the answer carries, where the source has one.
        name: Option<String>,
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
    /// A reader of the boards at `bases` that leaves `gap` between two requests to one host.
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

    /// Where a board is read; `None` for the aggregator, which is searched instead
    /// (`search_adzuna`).
    fn address(&self, source: Source, board: &str) -> Option<String> {
        Some(match source {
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
            Source::SmartRecruiters => format!(
                "{}/v1/companies/{board}/postings?limit={PAGE}",
                self.bases.smartrecruiters
            ),
            Source::Workable => format!("{}/api/v1/widget/accounts/{board}", self.bases.workable),
            Source::Recruitee => format!(
                "{}/api/offers/",
                self.bases.recruitee.replace("{board}", board)
            ),
            Source::Adzuna => return None,
        })
    }

    /// The other pages of a SmartRecruiters answer, merged into its `content`.
    async fn more_pages(&self, board: &str, answer: &mut Value) {
        let total = answer
            .get("totalFound")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let mut offset = PAGE;
        while offset < total && offset < PAGES * PAGE {
            self.wait_for(Source::SmartRecruiters.as_str()).await;
            let Some(first) = self.address(Source::SmartRecruiters, board) else {
                break;
            };
            let address = format!("{first}&offset={offset}");
            let Ok(response) = self.client.get(address).send().await else {
                break;
            };
            let Some(page) = json_within(response, MAX_ANSWER_BYTES).await else {
                break;
            };
            let Some(more) = page.get("content").and_then(Value::as_array).cloned() else {
                break;
            };
            if more.is_empty() {
                break;
            }
            if let Some(content) = answer.get_mut("content").and_then(Value::as_array_mut) {
                content.extend(more);
            }
            offset += PAGE;
        }
    }

    /// Waits until the gap has passed since the last request to the same source (`host` is the
    /// source's name: Recruitee has a host per company, and is still one service).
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
        if !is_board_name(board) {
            return None;
        }
        self.wait_for(Source::Greenhouse.as_str()).await;
        let address = format!("{}/v1/boards/{board}", self.bases.greenhouse);
        let response = self.client.get(address).send().await.ok()?;
        let answer = json_within(response, MAX_ANSWER_BYTES).await?;
        answer
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// Searches Adzuna for each role, newest first; answers every posting found. A failed page
    /// stops that role, not the search. Errors are dropped, never logged or passed on: the
    /// address carries the key.
    pub async fn search_adzuna(
        &self,
        keys: &crate::adzuna::Keys,
        roles: &[String],
    ) -> Result<Vec<crate::Posting>, ReadError> {
        let mut found = Vec::new();
        let mut answered = false;
        for role in roles {
            for page in 1..=crate::adzuna::PAGES {
                self.wait_for(Source::Adzuna.as_str()).await;
                let address = crate::adzuna::address(&self.bases.adzuna, keys, role, page);
                let Ok(response) = self.client.get(address).send().await else {
                    break;
                };
                if !response.status().is_success() {
                    break;
                }
                let Some(answer) = json_within(response, MAX_ANSWER_BYTES).await else {
                    break;
                };
                answered = true;
                let postings = crate::adzuna::postings(&answer);
                let last = postings.len() < crate::adzuna::PER_PAGE as usize;
                found.extend(postings);
                if last {
                    break;
                }
            }
        }
        if !answered && !roles.is_empty() {
            return Err(ReadError::Failed("Adzuna did not answer".into()));
        }
        Ok(found)
    }

    /// Reads one board. With the `etag` or `last_modified` of the last reading, an unchanged
    /// board answers `NotModified` and costs nothing to parse.
    pub async fn read(
        &self,
        source: Source,
        board: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<Fetched, ReadError> {
        if !is_board_name(board) {
            return Err(ReadError::Failed("not a board name".into()));
        }
        let Some(address) = self.address(source, board) else {
            return Err(ReadError::Failed(
                "an aggregator is searched, not read by board".into(),
            ));
        };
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
        let mut answer = json_within(response, MAX_ANSWER_BYTES)
            .await
            .ok_or_else(|| {
                ReadError::Failed("the board's answer was not JSON, or too large".into())
            })?;
        if source == Source::SmartRecruiters {
            self.more_pages(board, &mut answer).await;
        }
        Ok(Fetched::Postings {
            postings: postings(source, &answer),
            total: crate::count(source, &answer),
            name: crate::board_name(source, &answer),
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
        (Bases::all(&base), seen)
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
    async fn smartrecruiters_pages_are_merged_and_recruitee_has_a_host_per_company() {
        use axum::extract::RawQuery;
        let app = axum::Router::new()
            .route(
                "/v1/companies/Acme/postings",
                get(|RawQuery(query): RawQuery| async move {
                    let offset: usize = query
                        .unwrap_or_default()
                        .split('&')
                        .find_map(|pair| pair.strip_prefix("offset="))
                        .and_then(|o| o.parse().ok())
                        .unwrap_or(0);
                    let job = |n: usize| serde_json::json!({"id": n.to_string(), "name": format!("Role {n}"), "company": {"identifier": "Acme", "name": "Acme"}, "location": {"country": "ca", "city": "Toronto"}});
                    let content: Vec<Value> = (offset..(offset + 100).min(150)).map(job).collect();
                    axum::Json(serde_json::json!({"offset": offset, "limit": 100, "totalFound": 150, "content": content}))
                }),
            )
            .route("/recruitee/maple/api/offers/", get(|| async { fixture("recruitee.json") }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let reader = Reader::new(Bases::all(&base), Duration::ZERO);
        let Ok(Fetched::Postings {
            postings,
            total,
            name,
            ..
        }) = reader
            .read(Source::SmartRecruiters, "Acme", None, None)
            .await
        else {
            panic!("not read");
        };
        assert_eq!(
            (postings.len(), total, name.as_deref()),
            (150, 150, Some("Acme"))
        );
        let Ok(Fetched::Postings { postings, .. }) =
            reader.read(Source::Recruitee, "maple", None, None).await
        else {
            panic!("not read");
        };
        assert_eq!(postings.len(), 1);
        assert_eq!(Bases::default().recruitee, "https://{board}.recruitee.com");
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
