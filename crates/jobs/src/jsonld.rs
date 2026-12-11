//! Roles a careers page publishes as Schema.org `JobPosting` data.
//!
//! Many company careers sites that have no public board put each role into the page as
//! JSON-LD (`<script type="application/ld+json">`), the same data search engines read. This
//! turns such a page into [`Posting`]s in the shape every other source gives. It reads a
//! page it is handed and fetches nothing: which pages may be fetched is decided by the
//! caller, with [`crate::robots::allows`].
//!
//! A posting whose `validThrough` has passed is left out: a role found on a page is not
//! assumed to be open.

use serde_json::Value;

use crate::{MAX_DESCRIPTION, Pay, Posting, html};

/// A page with more script than this is not read, and at most this many roles are taken.
const MAX_SCRIPT: usize = 1_000_000;
const MAX_POSTINGS: usize = 200;

/// The contents of every JSON-LD script of the page.
fn scripts(page: &str) -> Vec<&str> {
    let lower = page.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find("<script") {
        let start = from + at;
        let Some(tag_end) = lower[start..].find('>') else {
            break;
        };
        let body = start + tag_end + 1;
        let Some(close) = lower[body..].find("</script") else {
            break;
        };
        if lower[start..body].contains("application/ld+json") && close <= MAX_SCRIPT {
            found.push(&page[body..body + close]);
        }
        from = body + close;
    }
    found
}

/// Every object of type `JobPosting` in a JSON-LD value: at the top, in a list, in `@graph`.
fn job_postings<'a>(value: &'a Value, found: &mut Vec<&'a Value>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| job_postings(item, found)),
        Value::Object(fields) => {
            let is = |kind: &Value| kind.as_str() == Some("JobPosting");
            if fields.get("@type").is_some_and(|kind| {
                is(kind) || kind.as_array().is_some_and(|kinds| kinds.iter().any(is))
            }) {
                found.push(value);
            }
            if let Some(graph) = fields.get("@graph") {
                job_postings(graph, found);
            }
        }
        _ => {}
    }
}

/// A text field that sites write as a string or as an object with a `name` or a `value`.
fn text(value: &Value) -> Option<String> {
    let said = match value {
        Value::String(said) => said.clone(),
        Value::Number(number) => number.to_string(),
        Value::Object(fields) => {
            return fields
                .get("name")
                .or_else(|| fields.get("value"))
                .and_then(text);
        }
        _ => return None,
    };
    let said = html::unescape(said.trim());
    (!said.is_empty()).then_some(said)
}

/// "Toronto, ON, CA" from a `Place` (or its `PostalAddress`), or several joined by "; ".
fn place(value: &Value) -> String {
    let one = |place: &Value| -> Option<String> {
        let address = place.get("address").unwrap_or(place);
        if let Some(line) = address.as_str() {
            return Some(line.trim().to_owned());
        }
        let parts: Vec<String> = ["addressLocality", "addressRegion", "addressCountry"]
            .into_iter()
            .filter_map(|key| address.get(key).and_then(text))
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    };
    match value {
        Value::Array(places) => places.iter().filter_map(one).collect::<Vec<_>>().join("; "),
        other => one(other).unwrap_or_default(),
    }
}

/// A date as the board keeps it (RFC 3339): a bare day becomes that day's first moment.
fn dated(value: &Value) -> Option<String> {
    let said = value.as_str()?.trim();
    let day = said.get(..10)?;
    let shaped = day.char_indices().all(|(at, c)| match at {
        4 | 7 => c == '-',
        _ => c.is_ascii_digit(),
    });
    shaped.then(|| {
        if said.len() == 10 {
            format!("{day}T00:00:00Z")
        } else {
            said.to_owned()
        }
    })
}

/// A year's pay in Canadian dollars, when that is what the page gives.
fn pay(value: &Value) -> Option<Pay> {
    if value.get("currency").and_then(Value::as_str) != Some("CAD") {
        return None;
    }
    let amount = value.get("value")?;
    if amount
        .get("unitText")
        .and_then(Value::as_str)
        .map(str::to_ascii_uppercase)
        .as_deref()
        != Some("YEAR")
    {
        return None;
    }
    let number = |key: &str| {
        amount
            .get(key)
            .and_then(Value::as_f64)
            .filter(|pay| (1.0..=5_000_000.0).contains(pay))
    };
    let min = number("minValue").or_else(|| number("value"))?;
    let max = number("maxValue").unwrap_or(min);
    (min <= max).then_some(Pay {
        min: min as u32,
        max: max as u32,
    })
}

/// The roles the page publishes that are still open on `today` (YYYY-MM-DD). `page_url` is
/// where the page was read from: a role with no link of its own is attributed to it.
pub fn postings(page: &str, page_url: &str, today: &str) -> Vec<Posting> {
    let parsed: Vec<Value> = scripts(page)
        .into_iter()
        .filter_map(|script| serde_json::from_str(script.trim()).ok())
        .collect();
    let mut found = Vec::new();
    for value in &parsed {
        job_postings(value, &mut found);
    }
    found
        .into_iter()
        .filter_map(|job| {
            let title = job.get("title").and_then(text)?;
            // Past its last day: not open, whatever the page still shows.
            let through = job
                .get("validThrough")
                .and_then(|value| value.as_str())
                .and_then(|day| day.get(..10));
            if through.is_some_and(|day| day < today) {
                return None;
            }
            let url = job
                .get("url")
                .and_then(text)
                .filter(|url| url.starts_with("https://"))
                .unwrap_or_else(|| page_url.to_owned());
            // A PropertyValue names its scheme and gives the number as its value.
            let requisition = job
                .get("identifier")
                .and_then(|id| id.get("value").and_then(text).or_else(|| text(id)));
            let mut description =
                html::to_text(job.get("description").and_then(Value::as_str).unwrap_or(""));
            if let Some((cut, _)) = description.char_indices().nth(MAX_DESCRIPTION) {
                description.truncate(cut);
            }
            Some(Posting {
                external_id: requisition.clone().unwrap_or_else(|| url.clone()),
                employer: job.get("hiringOrganization").and_then(text),
                title,
                location: job.get("jobLocation").map(place).unwrap_or_default(),
                remote: job.get("jobLocationType").and_then(Value::as_str) == Some("TELECOMMUTE"),
                url,
                posted_at: job.get("datePosted").and_then(dated),
                pay: job.get("baseSalary").and_then(pay),
                requisition_id: requisition,
                description,
                raw: job.clone(),
            })
        })
        .take(MAX_POSTINGS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head>
<script type="application/ld+json">
{ "@context": "https://schema.org", "@type": "JobPosting",
  "title": "Senior Data Analyst &amp; Modeller",
  "identifier": { "@type": "PropertyValue", "name": "Northwind", "value": "R-1042" },
  "hiringOrganization": { "@type": "Organization", "name": "Northwind Traders" },
  "jobLocation": { "@type": "Place", "address": { "@type": "PostalAddress",
     "addressLocality": "Toronto", "addressRegion": "ON", "addressCountry": "CA" } },
  "datePosted": "2026-12-01", "validThrough": "2027-01-31T23:59:00-05:00",
  "employmentType": "FULL_TIME",
  "baseSalary": { "@type": "MonetaryAmount", "currency": "CAD",
     "value": { "@type": "QuantitativeValue", "minValue": 95000, "maxValue": 120000, "unitText": "YEAR" } },
  "description": "<p>Build the <b>revenue</b> reporting.</p><ul><li>SQL</li><li>Python</li></ul>",
  "url": "https://northwind.example/careers/r-1042" }
</script>
<SCRIPT TYPE='application/ld+json'>
{ "@graph": [
  { "@type": "Organization", "name": "Northwind Traders" },
  { "@type": ["JobPosting"], "title": "Support Specialist", "jobLocationType": "TELECOMMUTE",
    "hiringOrganization": "Northwind Traders",
    "jobLocation": [ { "address": "Canada" }, { "address": { "addressLocality": "Halifax", "addressRegion": "NS" } } ],
    "datePosted": "2026-12-05T09:30:00Z",
    "baseSalary": { "currency": "USD", "value": { "minValue": 50000, "unitText": "YEAR" } } },
  { "@type": "JobPosting", "title": "Closed Role", "validThrough": "2026-12-10" },
  { "@type": "JobPosting", "hiringOrganization": "No title" }
] }
</script>
<script type="application/ld+json">{ not json </script>
<script type="application/ld+json">{ "@type": "WebSite", "name": "Careers" }</script>
<script>var jobs = [{ "@type": "JobPosting", "title": "In plain script" }];</script>
</head><body>Careers</body></html>"#;

    #[test]
    fn a_careers_page_gives_its_open_roles_in_the_common_shape() {
        let found = postings(PAGE, "https://northwind.example/careers", "2026-12-11");
        let titles: Vec<&str> = found.iter().map(|posting| posting.title.as_str()).collect();
        // The role past its last day, the one without a title, the broken script, the page's
        // own data and a script that is not JSON-LD are all left out.
        assert_eq!(
            titles,
            ["Senior Data Analyst & Modeller", "Support Specialist"]
        );

        let analyst = &found[0];
        assert_eq!(analyst.external_id, "R-1042");
        assert_eq!(analyst.requisition_id.as_deref(), Some("R-1042"));
        assert_eq!(analyst.employer.as_deref(), Some("Northwind Traders"));
        assert_eq!(analyst.location, "Toronto, ON, CA");
        assert!(!analyst.remote);
        assert_eq!(analyst.url, "https://northwind.example/careers/r-1042");
        assert_eq!(analyst.posted_at.as_deref(), Some("2026-12-01T00:00:00Z"));
        assert_eq!(
            analyst.pay,
            Some(Pay {
                min: 95_000,
                max: 120_000
            })
        );
        assert!(analyst.description.contains("Build the revenue reporting."));
        assert!(analyst.description.contains("SQL") && !analyst.description.contains('<'));
        assert_eq!(analyst.raw["employmentType"], "FULL_TIME");

        // No link or number of its own: attributed to the page it was read from. Pay in
        // another currency is not put on a board that counts in Canadian dollars.
        let support = &found[1];
        assert_eq!(support.external_id, "https://northwind.example/careers");
        assert_eq!(support.url, "https://northwind.example/careers");
        assert!(support.remote);
        assert_eq!(support.location, "Canada; Halifax, NS");
        assert_eq!(support.posted_at.as_deref(), Some("2026-12-05T09:30:00Z"));
        assert_eq!(support.pay, None);
        assert_eq!(support.requisition_id, None);
    }

    #[test]
    fn a_role_is_open_through_its_last_day_and_odd_pages_give_nothing() {
        let last_day = |today| {
            postings(PAGE, "https://x.example", today)
                .iter()
                .any(|posting| posting.title == "Closed Role")
        };
        assert!(last_day("2026-12-10"));
        assert!(!last_day("2026-12-11"));
        assert_eq!(postings("", "https://x.example", "2026-12-11"), vec![]);
        assert_eq!(
            postings(
                "<script type=\"application/ld+json\">",
                "https://x.example",
                "2026-12-11"
            ),
            vec![]
        );
        assert_eq!(
            postings(
                "<script type=\"application/ld+json\">[1, \"a\", null]</script>",
                "https://x.example",
                "2026-12-11"
            ),
            vec![]
        );
        // A page cannot hand over more than a page's worth of roles, or a book as one.
        let many = format!(
            "<script type=\"application/ld+json\">[{}]</script>",
            vec![r#"{"@type":"JobPosting","title":"Analyst"}"#; 250].join(",")
        );
        assert_eq!(
            postings(&many, "https://x.example", "2026-12-11").len(),
            200
        );
        let long = format!(
            "<script type=\"application/ld+json\">{{\"@type\":\"JobPosting\",\"title\":\"T\",\"description\":\"{}\"}}</script>",
            "word ".repeat(10_000)
        );
        assert!(
            postings(&long, "https://x.example", "2026-12-11")[0]
                .description
                .chars()
                .count()
                <= MAX_DESCRIPTION
        );
        // Pay by the hour, or upside down, is not a year's range.
        let hourly = r#"<script type="application/ld+json">{"@type":"JobPosting","title":"T","baseSalary":{"currency":"CAD","value":{"minValue":30,"unitText":"HOUR"}}}</script>"#;
        assert_eq!(
            postings(hourly, "https://x.example", "2026-12-11")[0].pay,
            None
        );
        let single = r#"<script type="application/ld+json">{"@type":"JobPosting","title":"T","datePosted":"soon","baseSalary":{"currency":"CAD","value":{"value":80000,"unitText":"year"}}}</script>"#;
        let found = postings(single, "https://x.example", "2026-12-11");
        assert_eq!(
            found[0].pay,
            Some(Pay {
                min: 80_000,
                max: 80_000
            })
        );
        assert_eq!(found[0].posted_at, None);
    }
}
