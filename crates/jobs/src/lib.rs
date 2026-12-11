//! Job-board readers, de-duplication, the open check and pay ranges (spec 7.4, M1-06).
//!
//! The readers turn the public board answers of six systems (Greenhouse, Lever, Ashby,
//! SmartRecruiters, Workable, Recruitee) and the search answers of one aggregator (Adzuna)
//! into one [`Posting`] shape, keeping only roles in Canada. [`Reader`] fetches a board with
//! a conditional request, a clear user agent and at most one request a second per source.
//! The server stores the postings (`http::jobs_index`); a posting missing from a later read
//! of its board is closed (the open check).

pub mod adzuna;
pub mod discover;
#[cfg(test)]
mod hostile;
mod html;
pub mod jsonld;
pub mod pay;
pub mod reader;
pub mod robots;

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use reader::{Fetched, ReadError, Reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Greenhouse,
    Lever,
    Ashby,
    SmartRecruiters,
    Workable,
    Recruitee,
    /// An aggregator, searched by role rather than read by company (objective 18).
    Adzuna,
}

impl Source {
    /// The source as the job index stores it (`job_boards.source`).
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Greenhouse => "greenhouse",
            Source::Lever => "lever",
            Source::Ashby => "ashby",
            Source::SmartRecruiters => "smartrecruiters",
            Source::Workable => "workable",
            Source::Recruitee => "recruitee",
            Source::Adzuna => "adzuna",
        }
    }

    /// The sources read company by company: every one but the aggregator.
    pub const BOARDS: [Source; 6] = [
        Source::Greenhouse,
        Source::Lever,
        Source::Ashby,
        Source::SmartRecruiters,
        Source::Workable,
        Source::Recruitee,
    ];

    /// The source a stored name stands for; `None` for one this build does not read.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "greenhouse" => Some(Source::Greenhouse),
            "lever" => Some(Source::Lever),
            "ashby" => Some(Source::Ashby),
            "smartrecruiters" => Some(Source::SmartRecruiters),
            "workable" => Some(Source::Workable),
            "recruitee" => Some(Source::Recruitee),
            "adzuna" => Some(Source::Adzuna),
            _ => None,
        }
    }
}

/// A board as the company file lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CompanyBoard {
    pub source: Source,
    pub board: String,
}

/// A company and its curated labels (objective 15). `None` where nobody has said yet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Company {
    pub name: String,
    pub slug: String,
    pub website: Option<String>,
    /// ISO 3166 alpha-2 of the head office.
    pub hq_country: Option<String>,
    /// One of [`SIZES`].
    pub size: Option<String>,
    /// One of [`INDUSTRIES`].
    pub industry: Option<String>,
    /// One of [`STAGES`].
    pub stage: Option<String>,
    /// The boards oria reads for this company; empty when its careers site has none it can.
    #[serde(default)]
    pub boards: Vec<CompanyBoard>,
    /// The company's own careers page, as checked on `careers_verified_on`.
    #[serde(default)]
    pub careers_url: Option<String>,
    /// The system the careers page runs on, one of [`CAREERS_SYSTEMS`], when it is known
    /// from the company's own pages. Not guessed.
    #[serde(default)]
    pub careers_system: Option<String>,
    /// YYYY-MM-DD: the day someone last looked at the careers page.
    #[serde(default)]
    pub careers_verified_on: Option<String>,
    #[serde(default)]
    pub hq_city: Option<String>,
}

/// The systems a careers page can run on. oria reads the first six through their public
/// boards; the others are recorded so the company is known, and are not read.
pub const CAREERS_SYSTEMS: [&str; 12] = [
    "greenhouse",
    "lever",
    "ashby",
    "smartrecruiters",
    "workable",
    "recruitee",
    "workday",
    "icims",
    "successfactors",
    "taleo",
    "phenom",
    "custom",
];

pub const SIZES: [&str; 5] = ["1-50", "51-200", "201-1000", "1001-5000", "5001+"];
pub const STAGES: [&str; 3] = ["startup", "growth", "enterprise"];
pub const INDUSTRIES: [&str; 18] = [
    "software",
    "ai",
    "security",
    "hardware",
    "fintech",
    "banking",
    "insurance",
    "pension",
    "accounting",
    "consulting",
    "ecommerce",
    "education",
    "health",
    "media",
    "travel",
    "transportation",
    "public_sector",
    "other",
];

#[derive(Deserialize)]
struct CompaniesFile {
    companies: Vec<Company>,
}

/// The companies in `data/companies.json`.
pub fn companies() -> &'static [Company] {
    static FILE: OnceLock<CompaniesFile> = OnceLock::new();
    &FILE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../data/companies.json"))
                .expect("data/companies.json is checked by the tests")
        })
        .companies
}

/// Words that say what kind of legal body an employer is, not who it is.
const LEGAL_FORMS: [&str; 13] = [
    "inc",
    "incorporated",
    "ltd",
    "limited",
    "ltee",
    "ltée",
    "corp",
    "corporation",
    "co",
    "llc",
    "lp",
    "plc",
    "ulc",
];

/// The lowercase words of a name ("AT&T Inc." gives `at`, `and`, `t`, `inc`).
pub(crate) fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// One key for every way an employer's name is written: "Shopify", "shopify inc." and
/// "SHOPIFY, Inc" are all `shopify`. Stored with each posting (`jobs.employer_key`) and used
/// wherever two employers are compared: the block list, named companies, the aggregator.
/// Empty when the name is only legal words or punctuation.
pub fn employer_key(name: &str) -> String {
    words(name)
        .into_iter()
        .filter(|word| !LEGAL_FORMS.contains(&word.as_str()))
        .collect::<Vec<_>>()
        .concat()
}

/// A yearly base-pay range in Canadian dollars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Pay {
    pub min: u32,
    pub max: u32,
}

/// One role, in the same shape whichever board it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Posting {
    pub external_id: String,
    /// The employer, for sources that list many (an aggregator); `None` means the board's.
    pub employer: Option<String>,
    pub title: String,
    pub location: String,
    pub remote: bool,
    pub url: String,
    /// RFC 3339.
    pub posted_at: Option<String>,
    pub pay: Option<Pay>,
    pub requisition_id: Option<String>,
    /// Plain text, at most [`MAX_DESCRIPTION`] characters.
    pub description: String,
    /// The board's own record, kept for parsing again later (spec 7.4).
    pub raw: Value,
}

pub const MAX_DESCRIPTION: usize = 20_000;

/// Raised whenever a reader keeps or reads postings differently: a board read with an older
/// version is read again in full, without a conditional request.
pub const PARSER_VERSION: i32 = 3;

const PROVINCES: [&str; 26] = [
    "alberta",
    "british columbia",
    "manitoba",
    "new brunswick",
    "newfoundland",
    "nova scotia",
    "northwest territories",
    "nunavut",
    "ontario",
    "prince edward island",
    "quebec",
    "québec",
    "saskatchewan",
    "yukon",
    "ab",
    "bc",
    "mb",
    "nb",
    "nl",
    "ns",
    "nt",
    "nu",
    "on",
    "pe",
    "qc",
    "sk",
];

const CITIES: [&str; 16] = [
    "toronto",
    "montreal",
    "montréal",
    "vancouver",
    "calgary",
    "ottawa",
    "edmonton",
    "winnipeg",
    "waterloo",
    "kitchener",
    "mississauga",
    "halifax",
    "victoria",
    "quebec city",
    "markham",
    "gatineau",
];

/// Whether a location names Canada, a province or territory, or a large Canadian city.
/// A two-letter code counts only after a comma ("Toronto, ON"), so "on-site" is not Ontario.
pub fn is_canadian(location: &str) -> bool {
    let text = location.to_lowercase();
    if has_word(&text, "canada") || has_word(&text, "canadian") {
        return true;
    }
    let parts: Vec<&str> = text
        .split([',', '/', '|', ';', '(', ')', '-'])
        .map(str::trim)
        .collect();
    PROVINCES.iter().any(|province| {
        if province.len() == 2 {
            parts.iter().skip(1).any(|part| part == province)
        } else {
            has_word(&text, province)
        }
    }) || CITIES.iter().any(|city| has_word(&text, city))
}

fn has_word(text: &str, word: &str) -> bool {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(word).any(|(at, found)| {
        !letter(text[..at].chars().next_back()) && !letter(text[at + found.len()..].chars().next())
    })
}

/// Whether a remote role can be done from Canada: its location names Canada (or a place in
/// it), North America or the whole world, or says only "Remote". "Remote Poland" or
/// "Tel Aviv, Israel" on a board that marks every role remote does not count.
pub fn remote_in_canada(location: &str) -> bool {
    if is_canadian(location) {
        return true;
    }
    let text = location.to_lowercase();
    let anywhere = [
        "north america",
        "americas",
        "anywhere",
        "worldwide",
        "global",
    ];
    if anywhere.iter().any(|place| has_word(&text, place)) {
        return true;
    }
    // Nothing but "remote" (and punctuation): no country is named.
    let rest: String = text
        .replace("remote", "")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    rest.is_empty()
}

fn normalise(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The de-duplication key of spec 7.4: employer, normalised title, location, and the
/// requisition id where there is one. The same role on two boards, or listed twice, is one.
pub fn dedupe_key(
    employer: &str,
    title: &str,
    location: &str,
    requisition_id: Option<&str>,
) -> String {
    let title = normalise(title)
        .replace(" remote", "")
        .replace("remote ", "");
    format!(
        "{}|{}|{}|{}",
        normalise(employer),
        title.trim(),
        normalise(location),
        requisition_id.map(normalise).unwrap_or_default()
    )
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn truncate(text: String) -> String {
    if text.chars().count() <= MAX_DESCRIPTION {
        return text;
    }
    text.chars().take(MAX_DESCRIPTION).collect()
}

/// Postings of a Greenhouse board (`/v1/boards/{board}/jobs?content=true&pay_transparency=true`).
pub fn greenhouse(answer: &Value) -> Vec<Posting> {
    let jobs = answer
        .get("jobs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    jobs.filter_map(|job| {
        let location = job
            .pointer("/location/name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let remote = location.to_lowercase().contains("remote");
        let canadian = is_canadian(&location) || (remote && remote_in_canada(&location));
        if !canadian {
            return None;
        }
        let description = truncate(html::to_text(&html::unescape(
            &text(job, "content").unwrap_or_default(),
        )));
        let structured = job
            .get("pay_input_ranges")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|range| range.get("currency_type").and_then(Value::as_str) == Some("CAD"))
            .and_then(|range| {
                let cents = |key: &str| range.get(key).and_then(Value::as_u64).map(|c| c / 100);
                pay::yearly(cents("min_cents")?, cents("max_cents")?)
            });
        Some(Posting {
            employer: None,
            external_id: job.get("id")?.to_string(),
            title: text(job, "title")?,
            remote,
            url: text(job, "absolute_url")?,
            posted_at: text(job, "first_published").or_else(|| text(job, "updated_at")),
            pay: structured.or_else(|| pay::from_text(&description)),
            requisition_id: text(job, "requisition_id"),
            description,
            location,
            raw: job.clone(),
        })
    })
    .collect()
}

/// Postings of a Lever site (`/v0/postings/{site}?mode=json`).
pub fn lever(answer: &Value) -> Vec<Posting> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|job| {
            let categories = job.get("categories").cloned().unwrap_or_default();
            let mut places: Vec<String> = categories
                .get("allLocations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|place| place.as_str().map(str::to_owned))
                .collect();
            if let Some(main) = text(&categories, "location")
                && !places.contains(&main)
            {
                places.insert(0, main);
            }
            let location = places.join("; ");
            let remote = text(job, "workplaceType").as_deref() == Some("remote")
                || location.to_lowercase().contains("remote");
            if !(is_canadian(&location) || (remote && remote_in_canada(&location))) {
                return None;
            }
            let description = truncate(text(job, "descriptionPlain").unwrap_or_default());
            let structured = job.get("salaryRange").and_then(|range| {
                let yearly =
                    range.get("interval").and_then(Value::as_str) == Some("per-year-salary");
                let cad = range.get("currency").and_then(Value::as_str) == Some("CAD");
                if !(yearly && cad) {
                    return None;
                }
                pay::yearly(range.get("min")?.as_u64()?, range.get("max")?.as_u64()?)
            });
            let posted_at = job
                .get("createdAt")
                .and_then(Value::as_i64)
                .map(pay::rfc3339_from_millis);
            Some(Posting {
                employer: None,
                external_id: text(job, "id")?,
                title: text(job, "text")?,
                remote,
                url: text(job, "hostedUrl")?,
                posted_at,
                pay: structured.or_else(|| pay::from_text(&description)),
                requisition_id: None,
                description,
                location,
                raw: job.clone(),
            })
        })
        .collect()
}

/// Postings of an Ashby board (`/posting-api/job-board/{board}?includeCompensation=true`).
pub fn ashby(answer: &Value) -> Vec<Posting> {
    let jobs = answer
        .get("jobs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    jobs.filter_map(|job| {
        if job.get("isListed").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let mut places: Vec<String> = text(job, "location").into_iter().collect();
        places.extend(
            job.get("secondaryLocations")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|place| text(place, "location")),
        );
        let mut location = places.join("; ");
        // Some boards name an office ("KOHO (CAN)") and put the country in the address.
        let country = job
            .pointer("/address/postalAddress/addressCountry")
            .and_then(Value::as_str);
        if country == Some("Canada") && !is_canadian(&location) {
            location = if location.is_empty() {
                "Canada".into()
            } else {
                format!("{location}, Canada")
            };
        }
        let remote = job.get("isRemote").and_then(Value::as_bool) == Some(true)
            || text(job, "workplaceType").as_deref() == Some("Remote");
        if !(is_canadian(&location) || (remote && remote_in_canada(&location))) {
            return None;
        }
        let description = truncate(text(job, "descriptionPlain").unwrap_or_default());
        let structured = job
            .pointer("/compensation/summaryComponents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|part| {
                part.get("compensationType").and_then(Value::as_str) == Some("Salary")
                    && part.get("currencyCode").and_then(Value::as_str) == Some("CAD")
                    && part.get("interval").and_then(Value::as_str) == Some("1 YEAR")
            })
            .and_then(|part| {
                pay::yearly(
                    part.get("minValue")?.as_f64()? as u64,
                    part.get("maxValue")?.as_f64()? as u64,
                )
            });
        Some(Posting {
            employer: None,
            external_id: text(job, "id")?,
            title: text(job, "title")?,
            remote,
            url: text(job, "jobUrl")?,
            posted_at: text(job, "publishedAt"),
            pay: structured.or_else(|| pay::from_text(&description)),
            requisition_id: None,
            description,
            location,
            raw: job.clone(),
        })
    })
    .collect()
}

/// How many postings a board's answer holds, wherever they are.
pub fn count(source: Source, answer: &Value) -> usize {
    if let Some(total) = answer.get("totalFound").and_then(Value::as_u64) {
        return usize::try_from(total).unwrap_or(usize::MAX);
    }
    let list = match source {
        Source::Lever => answer.as_array(),
        Source::SmartRecruiters => answer.get("content").and_then(Value::as_array),
        Source::Recruitee => answer.get("offers").and_then(Value::as_array),
        Source::Adzuna => answer.get("results").and_then(Value::as_array),
        _ => answer.get("jobs").and_then(Value::as_array),
    };
    list.map_or(0, Vec::len)
}

/// The postings in a board's answer.
pub fn postings(source: Source, answer: &Value) -> Vec<Posting> {
    match source {
        Source::Greenhouse => greenhouse(answer),
        Source::Lever => lever(answer),
        Source::Ashby => ashby(answer),
        Source::SmartRecruiters => smartrecruiters(answer),
        Source::Workable => workable(answer),
        Source::Recruitee => recruitee(answer),
        Source::Adzuna => adzuna::postings(answer),
    }
}

/// The company name a board's answer carries, where it has one: a token that belongs to
/// another company is refused by discovery (objective 17).
pub fn board_name(source: Source, answer: &Value) -> Option<String> {
    let name = match source {
        Source::SmartRecruiters => answer.pointer("/content/0/company/name"),
        Source::Workable => answer.get("name"),
        Source::Recruitee => answer.pointer("/offers/0/company_name"),
        _ => None,
    };
    name.and_then(Value::as_str).map(str::to_owned)
}

/// "2026-12-09 10:27:30 UTC" or "2026-12-09" as RFC 3339.
fn rfc3339(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(" UTC");
    let (date, time) = text.split_once([' ', 'T']).unwrap_or((text, "00:00:00"));
    // Digits where digits belong, so a board's odd text is refused here and not by the
    // database (and `get` rather than a slice: the text may hold longer characters).
    let shaped = |text: &str, marks: [usize; 2], mark: u8| {
        text.len() == 8 + usize::from(mark == b'-') * 2
            && text.bytes().enumerate().all(|(at, byte)| {
                if marks.contains(&at) {
                    byte == mark
                } else {
                    byte.is_ascii_digit()
                }
            })
    };
    let time = time.get(..8)?;
    (shaped(date, [4, 7], b'-') && shaped(time, [2, 5], b':')).then(|| format!("{date}T{time}Z"))
}

/// Postings of a SmartRecruiters company (`/v1/companies/{id}/postings`, pages merged by the
/// reader). The list carries no description; the posting page has it.
pub fn smartrecruiters(answer: &Value) -> Vec<Posting> {
    let jobs = answer
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    jobs.filter_map(|job| {
        let place = job.get("location").cloned().unwrap_or_default();
        let location = text(&place, "fullLocation").unwrap_or_else(|| {
            let mut parts: Vec<String> = ["city", "region"]
                .iter()
                .filter_map(|k| text(&place, k))
                .collect();
            match place.get("country").and_then(Value::as_str) {
                Some("ca") => parts.push("Canada".into()),
                Some(code) => parts.push(code.to_uppercase()),
                None => {}
            }
            parts.join(", ")
        });
        let in_canada = place.get("country").and_then(Value::as_str) == Some("ca");
        let remote = place.get("remote").and_then(Value::as_bool) == Some(true);
        if !(in_canada || is_canadian(&location) || (remote && remote_in_canada(&location))) {
            return None;
        }
        let company = job.pointer("/company/identifier").and_then(Value::as_str)?;
        let id = text(job, "id")?;
        Some(Posting {
            employer: None,
            url: format!("https://jobs.smartrecruiters.com/{company}/{id}"),
            external_id: id,
            title: text(job, "name")?,
            location,
            remote,
            posted_at: text(job, "releasedDate"),
            pay: None,
            requisition_id: text(job, "refNumber"),
            description: String::new(),
            raw: job.clone(),
        })
    })
    .collect()
}

/// Postings of a Workable account (`/api/v1/widget/accounts/{account}`).
pub fn workable(answer: &Value) -> Vec<Posting> {
    let jobs = answer
        .get("jobs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    jobs.filter_map(|job| {
        let mut places: Vec<String> = Vec::new();
        let main: Vec<String> = ["city", "state", "country"]
            .iter()
            .filter_map(|k| text(job, k))
            .collect();
        if !main.is_empty() {
            places.push(main.join(", "));
        }
        for place in job
            .get("locations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let parts: Vec<String> = ["city", "region", "country"]
                .iter()
                .filter_map(|k| text(place, k))
                .collect();
            let joined = parts.join(", ");
            if !joined.is_empty() && !places.contains(&joined) {
                places.push(joined);
            }
        }
        let location = places.join("; ");
        let remote = job.get("telecommuting").and_then(Value::as_bool) == Some(true);
        if !(is_canadian(&location) || (remote && remote_in_canada(&location))) {
            return None;
        }
        Some(Posting {
            employer: None,
            external_id: text(job, "shortcode")?,
            title: text(job, "title")?,
            location,
            remote,
            url: text(job, "url").or_else(|| text(job, "shortlink"))?,
            posted_at: text(job, "published_on").and_then(|date| rfc3339(&date)),
            pay: None,
            requisition_id: text(job, "code"),
            description: String::new(),
            raw: job.clone(),
        })
    })
    .collect()
}

/// Postings of a Recruitee company (`https://{company}.recruitee.com/api/offers/`).
pub fn recruitee(answer: &Value) -> Vec<Posting> {
    let jobs = answer
        .get("offers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    jobs.filter_map(|job| {
        let mut places: Vec<String> = text(job, "location").into_iter().collect();
        for place in job
            .get("locations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let parts: Vec<String> = ["city", "state", "country"]
                .iter()
                .filter_map(|k| text(place, k))
                .collect();
            let joined = parts.join(", ");
            if !joined.is_empty() && !places.contains(&joined) {
                places.push(joined);
            }
        }
        let location = places.join("; ");
        let in_canada = job.get("country_code").and_then(Value::as_str) == Some("CA");
        let remote = job.get("remote").and_then(Value::as_bool) == Some(true);
        if !(in_canada || is_canadian(&location) || (remote && remote_in_canada(&location))) {
            return None;
        }
        let description = truncate(html::to_text(&text(job, "description").unwrap_or_default()));
        let structured = job.get("salary").and_then(|salary| {
            let yearly = salary.get("period").and_then(Value::as_str) == Some("year");
            let cad = salary.get("currency").and_then(Value::as_str) == Some("CAD");
            if !(yearly && cad) {
                return None;
            }
            let amount = |key: &str| {
                salary
                    .get(key)
                    .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
            };
            pay::yearly(amount("min")? as u64, amount("max")? as u64)
        });
        Some(Posting {
            employer: None,
            external_id: job.get("id")?.to_string(),
            title: text(job, "title")?,
            location,
            remote,
            url: text(job, "careers_url")?,
            posted_at: text(job, "published_at").and_then(|at| rfc3339(&at)),
            pay: structured.or_else(|| pay::from_text(&description)),
            requisition_id: None,
            description,
            raw: job.clone(),
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn the_company_list_parses_with_known_labels_and_no_duplicates() {
        let mut boards_seen = std::collections::HashSet::new();
        let mut slugs = std::collections::HashSet::new();
        assert!(companies().len() >= 50);
        for company in companies() {
            assert!(slugs.insert(company.slug.as_str()), "{}", company.slug);
            assert!(
                company
                    .slug
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
            // Every company leads to its roles: a board oria reads, or its careers page.
            assert!(
                !company.boards.is_empty() || company.careers_url.is_some(),
                "{}",
                company.name
            );
            // A careers page is recorded with the day it was checked, over https.
            assert_eq!(
                company.careers_url.is_some(),
                company.careers_verified_on.is_some(),
                "{}",
                company.name
            );
            assert!(
                company
                    .careers_url
                    .as_deref()
                    .is_none_or(|url| url.starts_with("https://")),
                "{}",
                company.name
            );
            assert!(
                company
                    .careers_system
                    .as_deref()
                    .is_none_or(|system| CAREERS_SYSTEMS.contains(&system)),
                "{}",
                company.name
            );
            for board in &company.boards {
                assert!(
                    boards_seen.insert((board.source, board.board.clone())),
                    "{board:?}"
                );
            }
            assert!(
                company
                    .size
                    .as_deref()
                    .is_none_or(|size| SIZES.contains(&size)),
                "{}",
                company.name
            );
            assert!(
                company
                    .stage
                    .as_deref()
                    .is_none_or(|stage| STAGES.contains(&stage)),
                "{}",
                company.name
            );
            assert!(
                company
                    .industry
                    .as_deref()
                    .is_none_or(|i| INDUSTRIES.contains(&i)),
                "{}",
                company.name
            );
            assert!(
                company
                    .hq_country
                    .as_deref()
                    .is_none_or(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
            );
        }
        assert_eq!(employer_key("SHOPIFY, Inc."), "shopify");
        assert_eq!(employer_key("Loblaw Companies Ltd"), "loblawcompanies");
        assert_eq!(employer_key("AT&T"), "atandt");
        assert_eq!(employer_key("Inc."), "");
        assert_eq!(Source::parse("workday"), None);
    }

    #[test]
    fn canadian_locations_are_recognised() {
        for place in [
            "Toronto, ON",
            "Remote - Canada",
            "Vancouver, British Columbia",
            "Montréal",
            "Ottawa, Ontario, Canada",
            "Halifax, NS",
        ] {
            assert!(is_canadian(place), "{place}");
        }
        for place in [
            "San Francisco, CA",
            "London, UK",
            "New York, NY",
            "On-site, Berlin",
            "Remote - US",
            "Onboarding Specialist",
        ] {
            assert!(!is_canadian(place), "{place}");
        }
        assert!(remote_in_canada("Remote"));
        assert!(remote_in_canada(" - Remote - "));
        assert!(remote_in_canada("Remote, North America"));
        assert!(remote_in_canada("Remote (United States | Canada)"));
        assert!(remote_in_canada("Anywhere"));
        // Seen on live boards that mark every role remote.
        for place in [
            "Remote (US only)",
            "Remote, EMEA",
            "Remote Poland",
            "Remote - Spain",
            "Tel Aviv, Israel",
            "United Kingdom",
        ] {
            assert!(!remote_in_canada(place), "{place}");
        }
    }

    #[test]
    fn the_same_role_listed_twice_has_one_key() {
        let a = dedupe_key(
            "Faire",
            "Senior Data Scientist (Remote)",
            "Toronto, ON",
            None,
        );
        let b = dedupe_key(
            "FAIRE ",
            "Senior  Data Scientist - Remote",
            "toronto on",
            None,
        );
        assert_eq!(a, b);
        assert_ne!(
            a,
            dedupe_key(
                "Faire",
                "Senior Data Scientist",
                "Toronto, ON",
                Some("R-12")
            )
        );
        assert_ne!(
            a,
            dedupe_key("Faire", "Data Scientist", "Toronto, ON", None)
        );
    }

    #[test]
    fn greenhouse_postings_keep_canada_and_read_pay() {
        let postings = greenhouse(&fixture("greenhouse.json"));
        let titles: Vec<&str> = postings.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Senior Data Scientist",
                "Software Engineer, Payments",
                "Accountant"
            ]
        );
        let first = &postings[0];
        assert_eq!(first.external_id, "4001");
        assert_eq!(
            first.pay,
            Some(Pay {
                min: 140_000,
                max: 175_000
            })
        );
        assert_eq!(first.requisition_id.as_deref(), Some("R-100"));
        assert_eq!(
            first.posted_at.as_deref(),
            Some("2026-12-01T10:00:00-05:00")
        );
        assert!(first.description.starts_with("About the role"));
        assert!(!first.description.contains('<'));
        assert!(postings[1].remote);
        // No structured CAD range: read from the text.
        assert_eq!(
            postings[2].pay,
            Some(Pay {
                min: 70_000,
                max: 85_000
            })
        );
        assert!(greenhouse(&Value::Null).is_empty());
    }

    #[test]
    fn lever_postings_keep_canada_and_read_pay() {
        let postings = lever(&fixture("lever.json"));
        assert_eq!(postings.len(), 2);
        assert_eq!(postings[0].title, "Machine Learning Engineer");
        assert_eq!(
            postings[0].pay,
            Some(Pay {
                min: 150_000,
                max: 190_000
            })
        );
        assert_eq!(
            postings[0].posted_at.as_deref(),
            Some("2026-12-02T15:00:00Z")
        );
        assert_eq!(postings[0].location, "Toronto, ON; Vancouver, BC");
        assert!(postings[1].remote);
        assert_eq!(postings[1].pay, None);
    }

    #[test]
    fn ashby_postings_skip_unlisted_and_read_compensation() {
        let found = ashby(&fixture("ashby.json"));
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[1].location.as_str(), found[1].remote),
            ("KOHO (CAN), Canada", true)
        );
        assert_eq!(found[0].title, "Product Manager, Platform");
        assert_eq!(
            found[0].pay,
            Some(Pay {
                min: 160_000,
                max: 200_000
            })
        );
        assert_eq!(found[0].location, "San Francisco; Toronto");
        assert_eq!(
            super::postings(Source::Ashby, &fixture("ashby.json")).len(),
            2
        );
        assert_eq!(
            super::postings(Source::Lever, &fixture("lever.json")).len(),
            2
        );
        assert_eq!(
            super::postings(Source::Greenhouse, &fixture("greenhouse.json")).len(),
            3
        );
    }

    #[test]
    fn smartrecruiters_workable_and_recruitee_postings_keep_canada() {
        let sr = smartrecruiters(&fixture("smartrecruiters.json"));
        assert_eq!(
            sr.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
            ["Data Analyst", "Software Engineer"]
        );
        assert_eq!(
            sr[0].url,
            "https://jobs.smartrecruiters.com/Ubisoft2/744000166453320"
        );
        assert_eq!(sr[0].requisition_id.as_deref(), Some("REF1"));
        assert_eq!(sr[1].location, "Montreal, Canada");
        assert_eq!(
            count(Source::SmartRecruiters, &fixture("smartrecruiters.json")),
            3
        );
        assert_eq!(
            board_name(Source::SmartRecruiters, &fixture("smartrecruiters.json")).as_deref(),
            Some("Ubisoft")
        );

        let wk = workable(&fixture("workable.json"));
        assert_eq!(wk.len(), 1);
        assert_eq!(
            (wk[0].external_id.as_str(), wk[0].location.as_str()),
            ("A1B2C3", "Ottawa, Ontario, Canada")
        );
        assert_eq!(wk[0].posted_at.as_deref(), Some("2026-12-01T00:00:00Z"));
        assert_eq!(
            board_name(Source::Workable, &fixture("workable.json")).as_deref(),
            Some("Fellow")
        );
        assert_eq!(count(Source::Workable, &fixture("workable.json")), 2);

        let rc = recruitee(&fixture("recruitee.json"));
        assert_eq!(rc.len(), 1);
        assert_eq!(
            rc[0].pay,
            Some(Pay {
                min: 85_000,
                max: 100_000
            })
        );
        assert_eq!(rc[0].posted_at.as_deref(), Some("2026-12-09T10:27:30Z"));
        assert_eq!(rc[0].description, "FP&A for our clinics.");
        assert_eq!(
            board_name(Source::Recruitee, &fixture("recruitee.json")).as_deref(),
            Some("Maple")
        );
        assert_eq!(count(Source::Recruitee, &fixture("recruitee.json")), 2);
        assert_eq!(board_name(Source::Lever, &fixture("lever.json")), None);
        for source in Source::BOARDS {
            assert_eq!(Source::parse(source.as_str()), Some(source));
        }
        assert_eq!(rfc3339("yesterday"), None);
    }

    #[test]
    fn long_descriptions_are_cut() {
        assert_eq!(
            truncate("é".repeat(MAX_DESCRIPTION + 5)).chars().count(),
            MAX_DESCRIPTION
        );
    }
}
