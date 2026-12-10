//! Adzuna, a job aggregator with a public API for Canada (objective 18, LOG #78): searched by
//! role, not read by company, so it reaches employers whose own boards no reader covers.
//! Needs the owner's app id and key (`APP_ADZUNA_APP_ID`, `APP_ADZUNA_APP_KEY`); without them
//! it is skipped. Its terms ask that people reach postings through Adzuna, so a posting's
//! link is Adzuna's own `redirect_url`, and the screen says "Jobs by Adzuna".
//!
//! The index holds the newest [`PER_PAGE`] postings of each role: one that falls off that
//! page is closed here even if Adzuna still lists it, which errs on the side of never showing
//! a closed role. Employers whose own boards are read are left out (`http::jobs_index`).

use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;

use crate::{Posting, is_canadian, pay};

/// The owner's credentials.
#[derive(Clone)]
pub struct Keys {
    pub app_id: String,
    pub app_key: SecretString,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys")
            .field("app_id", &self.app_id)
            .finish_non_exhaustive()
    }
}

/// Results asked for per page, and pages read per role.
pub const PER_PAGE: u32 = 50;
pub const PAGES: u32 = 1;
/// Postings older than this are not asked for.
pub const MAX_DAYS_OLD: u32 = 30;

/// The search address for one role on one page.
pub fn address(base: &str, keys: &Keys, what: &str, page: u32) -> String {
    let what: String = what
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
            b' ' => "%20".to_owned(),
            other => format!("%{other:02X}"),
        })
        .collect();
    format!(
        "{base}/v1/api/jobs/ca/search/{page}?app_id={}&app_key={}&results_per_page={PER_PAGE}&what_phrase={what}&max_days_old={MAX_DAYS_OLD}&sort_by=date&content-type=application/json",
        keys.app_id,
        keys.app_key.expose_secret()
    )
}

fn text(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The postings of one search answer, each with its employer.
pub fn postings(answer: &Value) -> Vec<Posting> {
    let results = answer
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    results
        .filter_map(|job| {
            let location = text(job, "/location/display_name").unwrap_or_default();
            let area: Vec<&str> = job
                .pointer("/location/area")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let location = if area.first() == Some(&"Canada") && !is_canadian(&location) {
                format!("{location}, Canada")
            } else {
                location
            };
            let description = text(job, "/description").unwrap_or_default();
            // A predicted salary is Adzuna's guess, not the employer's: left out.
            let stated = job.get("salary_is_predicted").and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            }) == Some("0".into());
            let structured = stated
                .then(|| {
                    pay::yearly(
                        job.get("salary_min")?.as_f64()? as u64,
                        job.get("salary_max")?.as_f64()? as u64,
                    )
                })
                .flatten();
            Some(Posting {
                external_id: job
                    .get("id")
                    .map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned))?,
                employer: text(job, "/company/display_name"),
                title: text(job, "/title")?,
                remote: location.to_lowercase().contains("remote")
                    || description.to_lowercase().contains("fully remote"),
                url: text(job, "/redirect_url")?,
                posted_at: text(job, "/created"),
                pay: structured.or_else(|| pay::from_text(&description)),
                requisition_id: None,
                description,
                location,
                raw: job.clone(),
            })
        })
        .filter(|posting| posting.employer.is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_answers_become_postings_with_their_employer() {
        let answer = json!({"count": 3, "results": [
            {"id": "4412", "title": "Data Scientist", "company": {"display_name": "Desjardins"},
             "location": {"display_name": "Montréal, Québec", "area": ["Canada", "Québec", "Montréal"]},
             "description": "Python and SQL.", "created": "2026-12-08T12:00:00Z",
             "redirect_url": "https://www.adzuna.ca/land/ad/4412", "salary_min": 95000, "salary_max": 115000, "salary_is_predicted": "0"},
            {"id": 4413, "title": "Accountant", "company": {"display_name": "Grant Thornton"},
             "location": {"display_name": "Antigonish", "area": ["Canada", "Nova Scotia", "Antigonish"]},
             "redirect_url": "https://www.adzuna.ca/land/ad/4413", "salary_min": 60000, "salary_max": 70000, "salary_is_predicted": "1"},
            {"id": "4414", "title": "Nameless", "location": {"display_name": "Toronto"}, "redirect_url": "https://x"}
        ]});
        let found = postings(&answer);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].employer.as_deref(), Some("Desjardins"));
        assert_eq!(
            found[0].pay,
            Some(crate::Pay {
                min: 95_000,
                max: 115_000
            })
        );
        assert_eq!(found[1].external_id, "4413");
        assert_eq!(found[1].location, "Antigonish, Canada");
        assert_eq!(found[1].pay, None, "a predicted salary is not used");
        let keys = Keys {
            app_id: "id1".into(),
            app_key: SecretString::from("k2".to_owned()),
        };
        assert_eq!(
            address("https://api.adzuna.com", &keys, "data scientist & ml", 2),
            "https://api.adzuna.com/v1/api/jobs/ca/search/2?app_id=id1&app_key=k2&results_per_page=50&what_phrase=data%20scientist%20%26%20ml&max_days_old=30&sort_by=date&content-type=application/json"
        );
        assert!(!format!("{keys:?}").contains("k2"));
    }
}
