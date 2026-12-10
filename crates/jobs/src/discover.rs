//! Finding a company's boards (objective 14): from its name, the tokens a board is likely to
//! use ("Wealthsimple Technologies Inc." tries `wealthsimple`, `wealthsimpletechnologiesinc`,
//! `wealthsimple-technologies`), each tried on every source. A board counts when it answers
//! with at least one posting; where the board carries a name (Greenhouse, SmartRecruiters,
//! Workable, Recruitee), the name must match
//! too, so a token that belongs to another company is not taken.

use serde::Serialize;

use crate::{Fetched, Reader, Source};

/// Words that are left out to make the short token.
const SUFFIXES: [&str; 14] = [
    "inc",
    "incorporated",
    "ltd",
    "limited",
    "corp",
    "corporation",
    "co",
    "llc",
    "lp",
    "plc",
    "technologies",
    "technology",
    "group",
    "holdings",
];

fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The tokens to try, most likely first, without repeats. Never a lone first word of a
/// longer name: "Neo Financial" is not "neo".
pub fn candidates(name: &str) -> Vec<String> {
    let all = words(name);
    let short: Vec<String> = all
        .iter()
        .filter(|word| !SUFFIXES.contains(&word.as_str()))
        .cloned()
        .collect();
    let mut out: Vec<String> = Vec::new();
    for list in [&short, &all] {
        if list.is_empty() {
            continue;
        }
        for token in [list.concat(), list.join("-"), list.join("_")] {
            if !token.is_empty() && !out.contains(&token) {
                out.push(token);
            }
        }
    }
    out
}

/// A board found for a company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub source: Source,
    pub board: String,
    pub total: usize,
    pub canadian: usize,
}

/// The board's own name, where the source has one (Greenhouse's `/v1/boards/{token}`).
async fn board_name(reader: &Reader, source: Source, board: &str) -> Option<String> {
    if source != Source::Greenhouse {
        return None;
    }
    reader.board_name(board).await
}

fn same_company(name: &str, board_name: &str) -> bool {
    let strip = |text: &str| -> String {
        words(text)
            .into_iter()
            .filter(|word| !SUFFIXES.contains(&word.as_str()))
            .collect::<Vec<_>>()
            .concat()
    };
    let (a, b) = (strip(name), strip(board_name));
    // The board may use a shorter name ("Faire" for "Faire Wholesale"), never a longer one
    // ("Ada Health" is not "Ada").
    !b.is_empty() && a.starts_with(&b)
}

/// Every source's board for `name`, at most one per source.
pub async fn discover(reader: &Reader, name: &str, sources: &[Source]) -> Vec<Found> {
    let mut found = Vec::new();
    for &source in sources {
        for token in candidates(name) {
            let Ok(Fetched::Postings {
                postings,
                total,
                name: own_name,
                ..
            }) = reader.read(source, &token, None, None).await
            else {
                continue;
            };
            if total == 0 {
                continue;
            }
            let named = match own_name {
                Some(name) => Some(name),
                None => board_name(reader, source, &token).await,
            };
            if let Some(board_name) = named
                && !same_company(name, &board_name)
            {
                continue;
            }
            found.push(Found {
                source,
                board: token,
                total,
                canadian: postings.len(),
            });
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_come_from_the_name_without_legal_words() {
        assert_eq!(
            candidates("Wealthsimple Technologies Inc."),
            [
                "wealthsimple",
                "wealthsimpletechnologiesinc",
                "wealthsimple-technologies-inc",
                "wealthsimple_technologies_inc"
            ]
        );
        assert_eq!(
            candidates("Neo Financial"),
            ["neofinancial", "neo-financial", "neo_financial"]
        );
        assert_eq!(candidates("1Password"), ["1password"]);
        assert_eq!(candidates("AT&T"), ["atandt", "at-and-t", "at_and_t"]);
        assert!(candidates("  ").is_empty());
    }

    #[tokio::test]
    async fn discovery_takes_the_first_token_with_postings_and_checks_greenhouse_names() {
        use axum::routing::get;
        use serde_json::json;
        let job = json!({"id": 1, "title": "Data Scientist", "location": {"name": "Toronto, ON"}, "absolute_url": "https://x"});
        let gh = json!({ "jobs": [job.clone()] });
        let app = axum::Router::new()
            .route("/v1/boards/faire/jobs", get(move || { let gh = gh.clone(); async move { axum::Json(gh) } }))
            .route("/v1/boards/faire", get(|| async { axum::Json(json!({"name": "Faire"})) }))
            .route("/v1/boards/ada/jobs", get(move || { let body = json!({"jobs": [job.clone()]}); async move { axum::Json(body) } }))
            .route("/v1/boards/ada", get(|| async { axum::Json(json!({"name": "Ada Health"})) }))
            .route("/v0/postings/faire", get(|| async { axum::Json(json!([])) }))
            .route("/posting-api/job-board/faire", get(|| async { axum::Json(json!({"jobs": [{"id": "a", "title": "PM", "location": "Berlin", "jobUrl": "https://y", "isListed": true}]})) }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let reader = Reader::new(crate::reader::Bases::all(&base), std::time::Duration::ZERO);
        let all = [Source::Greenhouse, Source::Lever, Source::Ashby];
        let found = discover(&reader, "Faire Inc.", &all).await;
        assert_eq!(
            found,
            [
                Found {
                    source: Source::Greenhouse,
                    board: "faire".into(),
                    total: 1,
                    canadian: 1
                },
                Found {
                    source: Source::Ashby,
                    board: "faire".into(),
                    total: 1,
                    canadian: 0
                },
            ]
        );
        // A Greenhouse board under the token, but another company's.
        assert!(
            discover(&reader, "Ada", &[Source::Greenhouse])
                .await
                .is_empty()
        );
        assert_eq!(reader.board_name("../x").await, None);
    }

    #[test]
    fn a_board_name_must_be_the_same_company() {
        assert!(same_company("Faire Wholesale Inc", "Faire"));
        assert!(same_company("Stripe", "Stripe, Inc."));
        assert!(!same_company("Ada Support", "Ada Health"));
        assert!(!same_company("Inc", "Inc"));
    }
}
