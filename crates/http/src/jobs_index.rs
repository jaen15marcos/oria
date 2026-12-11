//! The job index (M1-06, spec 7.4): the boards of `jobs::companies()` read into `jobs`, each
//! posting classified (roles, cities, level) on the way in. A posting missing from a later
//! read of its board is closed: the open check.

use jobs::{Fetched, Posting, ReadError, Reader, Source};
use uuid::Uuid;

use crate::db;
use crate::profile::Profile;

/// Puts every company of the list in `companies` with its curated labels, and its boards in
/// `job_boards`. A board already there keeps its state, so one switched off for failing
/// stays off until its next try.
pub async fn seed(pool: &sqlx::PgPool, companies: &[jobs::Company]) -> Result<(), sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    for company in companies {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO companies (name, slug, website, hq_country, size, industry, stage, labelled_by,
                                    careers_url, careers_system, careers_verified_on, hq_city)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'curated', $8, $9, $10::date, $11)
             ON CONFLICT (slug) DO UPDATE SET name = $1, website = coalesce($3, companies.website),
               hq_country = coalesce($4, companies.hq_country), size = coalesce($5, companies.size),
               industry = coalesce($6, companies.industry), stage = coalesce($7, companies.stage),
               labelled_by = CASE WHEN $4::text IS NULL THEN companies.labelled_by ELSE 'curated' END,
               careers_url = coalesce($8, companies.careers_url),
               careers_system = coalesce($9, companies.careers_system),
               careers_verified_on = coalesce($10::date, companies.careers_verified_on),
               hq_city = coalesce($11, companies.hq_city)
             RETURNING id",
        )
        .bind(&company.name)
        .bind(&company.slug)
        .bind(&company.website)
        .bind(&company.hq_country)
        .bind(&company.size)
        .bind(&company.industry)
        .bind(&company.stage)
        .bind(&company.careers_url)
        // A company with a board oria reads runs on that board's system.
        .bind(
            company
                .careers_system
                .as_deref()
                .or_else(|| company.boards.first().map(|board| board.source.as_str())),
        )
        .bind(&company.careers_verified_on)
        .bind(&company.hq_city)
        .fetch_one(&mut *transaction)
        .await?;
        for board in &company.boards {
            sqlx::query(
                "INSERT INTO job_boards (source, board, employer, company_id) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (source, board) DO UPDATE SET company_id = $4, employer = $3",
            )
            .bind(board.source.as_str())
            .bind(&board.board)
            .bind(&company.name)
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        }
    }
    transaction.commit().await
}

/// What one read of a board did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub boards: usize,
    pub postings: usize,
    pub closed: u64,
    pub unchanged: usize,
    pub problems: usize,
}

type BoardRow = (
    Uuid,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    i32,
);

/// Reads every active board once, one after the other (the reader spaces requests per host).
pub async fn refresh(pool: &sqlx::PgPool, reader: &Reader) -> Result<Outcome, sqlx::Error> {
    refresh_until(pool, reader, || false).await
}

/// Like [`refresh`], but stops before the next board once `stop` says so. A board not read
/// this time keeps its place and is read on the next pass.
pub async fn refresh_until(
    pool: &sqlx::PgPool,
    reader: &Reader,
    stop: impl Fn() -> bool,
) -> Result<Outcome, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let boards: Vec<BoardRow> = sqlx::query_as(
        "SELECT id, source, board, employer, etag, last_modified, parser_version
         FROM job_boards WHERE (active OR next_read_at <= now()) AND source <> 'adzuna' ORDER BY board",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let mut outcome = Outcome::default();
    for (id, source, board, employer, etag, last_modified, parsed_with) in boards {
        if stop() {
            break;
        }
        let Some(source) = Source::parse(&source) else {
            continue;
        };
        // Read with an older parser: ask for everything again.
        let (etag, last_modified) = if parsed_with < jobs::PARSER_VERSION {
            (None, None)
        } else {
            (etag, last_modified)
        };
        outcome.boards += 1;
        match reader
            .read(source, &board, etag.as_deref(), last_modified.as_deref())
            .await
        {
            Ok(Fetched::NotModified) => {
                outcome.unchanged += 1;
                note(pool, id, Read::Ok, None, None).await?;
            }
            Ok(Fetched::Postings {
                postings,
                etag,
                last_modified,
                ..
            }) => {
                let (stored, closed) = store(pool, id, &employer, &postings).await?;
                outcome.postings += stored;
                outcome.closed += closed;
                note(pool, id, Read::Ok, etag, last_modified).await?;
            }
            Err(ReadError::Gone) => {
                outcome.problems += 1;
                tracing::warn!(
                    alert = true,
                    source = source.as_str(),
                    board,
                    "a job board is gone; switched off"
                );
                note(pool, id, Read::Gone, None, None).await?;
            }
            Err(ReadError::Failed(why)) => {
                outcome.problems += 1;
                tracing::warn!(
                    source = source.as_str(),
                    board,
                    why,
                    "a job board could not be read"
                );
                note(pool, id, Read::Failed(&why), etag, last_modified).await?;
            }
        }
    }
    derive_labels(pool).await?;
    tracing::info!(
        boards = outcome.boards,
        postings = outcome.postings,
        closed = outcome.closed,
        "job index refreshed"
    );
    Ok(outcome)
}

/// How a read of a board went, for its health (objective 14).
enum Read<'a> {
    Ok,
    /// 404: switched off, tried again in a week.
    Gone,
    /// Anything else: five in a row switch it off for a day.
    Failed(&'a str),
}

/// After this many failures in a row a board rests for a day.
pub const FAILURES_TO_REST: i16 = 5;

async fn note(
    pool: &sqlx::PgPool,
    id: Uuid,
    read: Read<'_>,
    etag: Option<String>,
    last_modified: Option<String>,
) -> Result<(), sqlx::Error> {
    let (kind, problem) = match read {
        Read::Ok => ("ok", None),
        Read::Gone => ("gone", Some("the board answered 404")),
        Read::Failed(why) => ("failed", Some(why)),
    };
    let mut transaction = db::as_system(pool).await?;
    sqlx::query(
        "UPDATE job_boards SET last_read_at = now(), last_problem = $3,
            etag = coalesce($4, etag), last_modified = coalesce($5, last_modified),
            parser_version = CASE WHEN $2 = 'ok' THEN $6 ELSE parser_version END,
            failures = CASE WHEN $2 = 'ok' THEN 0 ELSE failures + 1 END,
            active = CASE $2 WHEN 'ok' THEN true WHEN 'gone' THEN false ELSE failures + 1 < $7 END,
            next_read_at = CASE
              WHEN $2 = 'gone' THEN now() + interval '7 days'
              WHEN $2 = 'failed' AND failures + 1 >= $7 THEN now() + interval '1 day'
              ELSE NULL END
         WHERE id = $1",
    )
    .bind(id)
    .bind(kind)
    .bind(problem)
    .bind(etag)
    .bind(last_modified)
    .bind(jobs::PARSER_VERSION)
    .bind(FAILURES_TO_REST)
    .execute(&mut *transaction)
    .await?;
    // A board that is switched off cannot say which of its roles are still open: they are
    // closed until it answers again (a read that succeeds opens what it lists).
    sqlx::query(
        "UPDATE jobs SET closed_at = now() WHERE closed_at IS NULL
           AND board_id = (SELECT id FROM job_boards WHERE id = $1 AND NOT active)",
    )
    .bind(id)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await
}

/// The labels the postings show (objective 15): the professional areas a company hires for,
/// the Canadian cities, and how many open Canadian postings it has.
pub async fn derive_labels(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    use std::collections::{BTreeSet, HashMap};
    let mut transaction = db::as_system(pool).await?;
    let rows: Vec<(Uuid, Vec<String>, Vec<String>)> = sqlx::query_as(
        "SELECT b.company_id, j.role_ids, j.city_ids FROM jobs j JOIN job_boards b ON b.id = j.board_id
         WHERE j.closed_at IS NULL AND b.company_id IS NOT NULL",
    )
    .fetch_all(&mut *transaction)
    .await?;
    let mut labels: HashMap<Uuid, (BTreeSet<String>, BTreeSet<String>, i32)> = HashMap::new();
    for (company, roles, cities) in rows {
        let entry = labels.entry(company).or_default();
        entry.0.extend(
            roles
                .iter()
                .filter_map(|id| profile::taxonomy::role(id))
                .map(|role| role.family.clone()),
        );
        entry.1.extend(cities);
        entry.2 += 1;
    }
    sqlx::query("UPDATE companies SET areas = '{}', cities = '{}', canada_postings = 0")
        .execute(&mut *transaction)
        .await?;
    for (company, (areas, cities, count)) in labels {
        sqlx::query(
            "UPDATE companies SET areas = $2, cities = $3, canada_postings = $4 WHERE id = $1",
        )
        .bind(company)
        .bind(areas.into_iter().collect::<Vec<_>>())
        .bind(cities.into_iter().collect::<Vec<_>>())
        .bind(count)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await
}

/// One posting into `jobs`, in one statement. Known by its board and id: every field is
/// written again. New: inserted, unless the same role is already there under another id
/// (`dedupe_key`); then an open one is left alone (its own listing keeps it), and a closed
/// one is taken over by this listing (a company that moved to another board system keeps its
/// roles). Answers how many rows it wrote: 1, or 0 for a role left alone.
const STORE: &str = "
WITH known AS (
  UPDATE jobs SET employer = $3, title = $4, location = $5, remote = $6, city_ids = $7, role_ids = $8,
    seniority = $9, url = $10, posted_at = $11::timestamptz, pay_min = $12, pay_max = $13,
    requisition_id = $14, description = $15, raw = $16, dedupe_key = $17, employer_key = $18,
    last_seen_at = now(), closed_at = NULL
  WHERE board_id = $1 AND external_id = $2
  RETURNING id
), added AS (
INSERT INTO jobs (board_id, external_id, employer, title, location, remote, city_ids, role_ids,
  seniority, url, posted_at, pay_min, pay_max, requisition_id, description, raw, dedupe_key, employer_key)
SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::timestamptz, $12, $13, $14, $15, $16, $17, $18
WHERE NOT EXISTS (SELECT 1 FROM known)
ON CONFLICT (dedupe_key) DO UPDATE SET
  board_id = EXCLUDED.board_id, external_id = EXCLUDED.external_id, employer = EXCLUDED.employer,
  title = EXCLUDED.title, location = EXCLUDED.location, remote = EXCLUDED.remote,
  city_ids = EXCLUDED.city_ids, role_ids = EXCLUDED.role_ids, seniority = EXCLUDED.seniority,
  url = EXCLUDED.url, posted_at = EXCLUDED.posted_at, pay_min = EXCLUDED.pay_min, pay_max = EXCLUDED.pay_max,
  requisition_id = EXCLUDED.requisition_id, description = EXCLUDED.description, raw = EXCLUDED.raw,
  employer_key = EXCLUDED.employer_key, last_seen_at = now(), closed_at = NULL
WHERE jobs.closed_at IS NOT NULL
RETURNING id
)
SELECT (SELECT count(*) FROM known) + (SELECT count(*) FROM added)";

/// Stores a board's postings and closes the ones no longer listed. Answers how many were
/// stored and how many closed.
async fn store(
    pool: &sqlx::PgPool,
    board: Uuid,
    employer: &str,
    postings: &[Posting],
) -> Result<(usize, u64), sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let mut stored = 0;
    let board_employer = employer;
    for posting in postings {
        // An aggregator names each posting's employer; a company board is its own.
        let employer = posting.employer.as_deref().unwrap_or(board_employer);
        let roles: Vec<String> = profile::taxonomy::classify_title(&posting.title)
            .iter()
            .map(|role| role.id.clone())
            .collect();
        let cities: Vec<String> = profile::taxonomy::cities_in(&posting.location)
            .iter()
            .map(|city| city.id.clone())
            .collect();
        let level = matching::seniority(&posting.title).map(|level| level.as_str());
        let key = jobs::dedupe_key(
            employer,
            &posting.title,
            &posting.location,
            posting.requisition_id.as_deref(),
        );
        let (pay_min, pay_max) = posting.pay.map_or((None, None), |pay| {
            (Some(pay.min as i32), Some(pay.max as i32))
        });
        // A savepoint per posting: one that cannot be stored (a date the database refuses,
        // a clash no rule below settles) is skipped, not the whole board.
        let mut savepoint = sqlx::Acquire::begin(&mut transaction).await?;
        let result: Result<i64, sqlx::Error> = sqlx::query_scalar(STORE)
            .bind(board)
            .bind(&posting.external_id)
            .bind(employer)
            .bind(&posting.title)
            .bind(&posting.location)
            .bind(posting.remote)
            .bind(&cities)
            .bind(&roles)
            .bind(level)
            .bind(&posting.url)
            .bind(&posting.posted_at)
            .bind(pay_min)
            .bind(pay_max)
            .bind(&posting.requisition_id)
            .bind(&posting.description)
            .bind(&posting.raw)
            .bind(&key)
            .bind(jobs::employer_key(employer))
            .fetch_one(&mut *savepoint)
            .await;
        match result {
            Ok(written) => {
                savepoint.commit().await?;
                // Nothing written: the same role under a second id, already stored.
                stored += usize::from(written > 0);
            }
            Err(_) => {
                savepoint.rollback().await?;
                tracing::warn!(board = %board, "a posting could not be stored and was skipped");
            }
        }
    }
    // `now()` is the same for the whole transaction: what this read saw has exactly it.
    let closed = sqlx::query(
        "UPDATE jobs SET closed_at = now()
         WHERE board_id = $1 AND closed_at IS NULL AND last_seen_at < now()",
    )
    .bind(board)
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    transaction.commit().await?;
    Ok((stored, closed))
}

/// Searches the aggregator for every role of the taxonomy and stores what it finds under one
/// board (objective 18), at most once a day: Adzuna's free keys allow a few thousand calls a
/// month, and one page for each of the 23 roles a day is about 700. Skipped when the owner has
/// not set its keys.
pub async fn refresh_aggregator(
    pool: &sqlx::PgPool,
    reader: &Reader,
    keys: &jobs::adzuna::Keys,
) -> Result<Outcome, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO job_boards (source, board, employer) VALUES ('adzuna', 'ca', 'Adzuna')
         ON CONFLICT (source, board) DO UPDATE SET employer = 'Adzuna' RETURNING id",
    )
    .fetch_one(&mut *transaction)
    .await?;
    let read_today: bool = sqlx::query_scalar(
        "SELECT coalesce(last_read_at > now() - interval '1 day' AND last_problem IS NULL, false) FROM job_boards WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;
    if read_today {
        return Ok(Outcome::default());
    }
    let roles: Vec<String> = profile::taxonomy::roles()
        .iter()
        .map(|role| role.label.clone())
        .collect();
    let mut outcome = Outcome {
        boards: 1,
        ..Outcome::default()
    };
    match reader.search_adzuna(keys, &roles).await {
        Ok(postings) => {
            let postings = not_read_directly(pool, postings).await?;
            let (stored, closed) = store(pool, id, "Adzuna", &postings).await?;
            outcome.postings = stored;
            outcome.closed = closed;
            note(pool, id, Read::Ok, None, None).await?;
        }
        Err(error) => {
            outcome.problems = 1;
            let why = match error {
                ReadError::Failed(why) => why,
                ReadError::Gone => "gone".to_owned(),
            };
            note(pool, id, Read::Failed(&why), None, None).await?;
        }
    }
    Ok(outcome)
}

/// The aggregator's postings without those of employers whose own boards are read: the
/// company's board is the better source, and the same role must not show twice.
async fn not_read_directly(
    pool: &sqlx::PgPool,
    postings: Vec<Posting>,
) -> Result<Vec<Posting>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT c.name FROM companies c JOIN job_boards b ON b.company_id = c.id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let direct: std::collections::HashSet<String> =
        names.iter().map(|name| jobs::employer_key(name)).collect();
    Ok(postings
        .into_iter()
        .filter(|posting| {
            let key = posting
                .employer
                .as_deref()
                .map(jobs::employer_key)
                .unwrap_or_default();
            !key.is_empty() && !direct.contains(&key)
        })
        .collect())
}

/// Posted pay midpoints for roles like this person's (question 7): open postings with a
/// range, in one of their roles, at their level or none stated, remote or in their city.
pub async fn pay_midpoints(
    pool: &sqlx::PgPool,
    profile: &Profile,
) -> Result<Vec<u32>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let midpoints: Vec<i32> = sqlx::query_scalar(
        "SELECT ((pay_min + pay_max) / 2)::int FROM jobs
         WHERE closed_at IS NULL AND pay_min IS NOT NULL AND pay_max IS NOT NULL
           AND role_ids && $1
           AND (seniority IS NULL OR seniority = $2)
           AND ($3::text IS NULL OR remote OR $3 = ANY (city_ids))",
    )
    .bind(&profile.role_ids)
    .bind(&profile.experience)
    .bind(&profile.city_id)
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(midpoints
        .into_iter()
        .filter_map(|pay| u32::try_from(pay).ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::get;
    use jobs::reader::Bases;
    use serde_json::{Value, json};

    use super::*;
    use crate::db::tests::TestDb;

    fn greenhouse_job(id: u64, title: &str, location: &str, pay: Option<(u64, u64)>) -> Value {
        let ranges: Vec<Value> = pay
            .map(|(min, max)| json!({"min_cents": min * 100, "max_cents": max * 100, "currency_type": "CAD"}))
            .into_iter()
            .collect();
        json!({
            "id": id, "title": title, "location": {"name": location},
            "absolute_url": format!("https://boards.greenhouse.io/faire/jobs/{id}"),
            "first_published": "2026-12-01T10:00:00Z", "content": "&lt;p&gt;Python and SQL.&lt;/p&gt;",
            "pay_input_ranges": ranges,
        })
    }

    /// Three boards: Faire changes between reads, Wealthsimple answers 304 the second time,
    /// "gone" is 404 and "busy" 503.
    async fn stand_in() -> Bases {
        let faire = |headers: HeaderMap| async move {
            let second = headers.get("if-none-match").is_some();
            let mut jobs = vec![greenhouse_job(
                1,
                "Senior Data Scientist",
                "Toronto, ON",
                Some((140_000, 175_000)),
            )];
            if !second {
                jobs.push(greenhouse_job(
                    2,
                    "Accountant",
                    "Waterloo, Ontario",
                    Some((70_000, 85_000)),
                ));
                // The same role listed twice under two ids: kept once.
                jobs.push(greenhouse_job(
                    3,
                    "Accountant",
                    "Waterloo, Ontario",
                    Some((70_000, 85_000)),
                ));
            }
            (
                StatusCode::OK,
                [("etag", if second { "\"v2\"" } else { "\"v1\"" })],
                json!({ "jobs": jobs }).to_string(),
            )
        };
        let wealthsimple = |headers: HeaderMap| async move {
            if headers.get("if-none-match").is_some() {
                return (
                    StatusCode::NOT_MODIFIED,
                    [("etag", "\"w1\"")],
                    String::new(),
                );
            }
            let body = json!([{
                "id": "m1", "text": "Machine Learning Engineer", "hostedUrl": "https://jobs.lever.co/wealthsimple/m1",
                "categories": {"location": "Toronto, ON", "allLocations": ["Toronto, ON", "Vancouver, BC"]},
                "createdAt": 1796223600000_i64, "descriptionPlain": "Ranking models.", "workplaceType": "hybrid",
            }]);
            (StatusCode::OK, [("etag", "\"w1\"")], body.to_string())
        };
        // The aggregator: one result per role searched, on the first page only.
        let adzuna = |axum::extract::RawQuery(query): axum::extract::RawQuery| async move {
            let query = query.unwrap_or_default();
            if !query.contains("app_key=secret") {
                return (StatusCode::UNAUTHORIZED, String::new());
            }
            let role = query
                .split("what_phrase=")
                .nth(1)
                .unwrap_or("")
                .split('&')
                .next()
                .unwrap_or("")
                .to_owned();
            let body = if role == "Data%20scientist" {
                json!({"results": [{"id": "a1", "title": "Data Scientist", "company": {"display_name": "Desjardins"},
                    "location": {"display_name": "Montréal, Québec", "area": ["Canada", "Québec", "Montréal"]},
                    "description": "Python.", "redirect_url": "https://www.adzuna.ca/land/ad/a1"}]})
            } else {
                json!({"results": []})
            };
            (StatusCode::OK, body.to_string())
        };
        let app = axum::Router::new()
            .route("/v1/boards/faire/jobs", get(faire))
            .route("/v0/postings/wealthsimple", get(wealthsimple))
            .route(
                "/v0/postings/busy",
                get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
            )
            .route("/v1/api/jobs/ca/search/{page}", get(adzuna));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Bases::all(&base)
    }

    fn board(source: Source, name: &str, employer: &str) -> jobs::Company {
        jobs::Company {
            name: employer.into(),
            slug: crate::companies::slug(employer),
            website: None,
            hq_country: Some("CA".into()),
            size: Some("201-1000".into()),
            industry: Some("software".into()),
            stage: Some("growth".into()),
            boards: vec![jobs::CompanyBoard {
                source,
                board: name.into(),
            }],
            careers_url: None,
            careers_system: None,
            careers_verified_on: None,
            hq_city: None,
        }
    }

    type JobRow = (
        String,
        Vec<String>,
        Vec<String>,
        Option<String>,
        Option<i32>,
        Option<i32>,
        bool,
    );

    async fn jobs(db: &TestDb) -> Vec<JobRow> {
        sqlx::query_as(
            "SELECT title, role_ids, city_ids, seniority, pay_min, pay_max, closed_at IS NULL FROM jobs ORDER BY title",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn boards_are_read_classified_deduplicated_and_closed_when_gone() {
        let db = TestDb::migrated().await;
        let boards = [
            board(Source::Greenhouse, "faire", "Faire"),
            board(Source::Lever, "wealthsimple", "Wealthsimple"),
            board(Source::Ashby, "gone", "Gone Inc"),
            board(Source::Lever, "busy", "Busy Ltd"),
        ];
        seed(&db.pool, &boards).await.unwrap();
        seed(&db.pool, &boards).await.unwrap();
        let reader = Reader::new(stand_in().await, Duration::ZERO);

        let first = refresh(&db.pool, &reader).await.unwrap();
        assert_eq!(
            first,
            Outcome {
                boards: 4,
                // Four listed; the role listed twice under two ids is stored once.
                postings: 3,
                closed: 0,
                unchanged: 0,
                problems: 2
            }
        );
        let rows = jobs(&db).await;
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert_eq!(
            rows[0],
            (
                "Accountant".into(),
                vec!["accountant".into()],
                vec!["waterloo-on".into()],
                None,
                Some(70_000),
                Some(85_000),
                true
            )
        );
        assert_eq!(rows[1].1, ["machine-learning-engineer"]);
        assert_eq!(rows[1].2, ["toronto-on", "vancouver-bc"]);
        assert_eq!(
            rows[2],
            (
                "Senior Data Scientist".into(),
                vec!["data-scientist".into()],
                vec!["toronto-on".into()],
                Some("senior".into()),
                Some(140_000),
                Some(175_000),
                true
            )
        );
        let states: Vec<(String, bool, Option<String>)> =
            sqlx::query_as("SELECT board, active, last_problem FROM job_boards ORDER BY board")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(states[0], ("busy".into(), true, Some("status 503".into())));
        assert_eq!(
            states[2],
            ("gone".into(), false, Some("the board answered 404".into()))
        );

        // Second read: Faire no longer lists the accountant role; Wealthsimple has not
        // changed; the gone board is not asked again.
        let second = refresh(&db.pool, &reader).await.unwrap();
        assert_eq!(
            second,
            Outcome {
                boards: 3,
                postings: 1,
                closed: 1,
                unchanged: 1,
                problems: 1
            }
        );
        let rows = jobs(&db).await;
        assert!(!rows[0].6, "the accountant role is closed");
        assert!(rows[1].6 && rows[2].6);
        // A board read with an older parser is read again in full, despite its ETag.
        sqlx::query("UPDATE job_boards SET parser_version = 0 WHERE board = 'wealthsimple'")
            .execute(&db.admin)
            .await
            .unwrap();
        let third = refresh(&db.pool, &reader).await.unwrap();
        assert_eq!((third.unchanged, third.postings), (0, 2));
        let versions: Vec<i32> =
            sqlx::query_scalar("SELECT parser_version FROM job_boards WHERE active ORDER BY board")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(versions, [0, jobs::PARSER_VERSION, jobs::PARSER_VERSION]);
        let etags: Vec<Option<String>> =
            sqlx::query_scalar("SELECT etag FROM job_boards ORDER BY board")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            etags,
            [None, Some("\"v2\"".into()), None, Some("\"w1\"".into())]
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn companies_get_labels_from_their_postings_and_failing_boards_rest() {
        let db = TestDb::migrated().await;
        let reader = Reader::new(stand_in().await, Duration::ZERO);
        seed(
            &db.pool,
            &[
                board(Source::Greenhouse, "faire", "Faire"),
                board(Source::Lever, "busy", "Busy Ltd"),
            ],
        )
        .await
        .unwrap();
        refresh(&db.pool, &reader).await.unwrap();
        let (areas, cities, count, labelled): (Vec<String>, Vec<String>, i32, String) = sqlx::query_as(
            "SELECT areas, cities, canada_postings, labelled_by FROM companies WHERE slug = 'faire'",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(areas, ["finance", "tech"]);
        assert_eq!(cities, ["toronto-on", "waterloo-on"]);
        assert_eq!((count, labelled.as_str()), (2, "curated"));

        // A board that fails five times in a row rests for a day, then is tried again.
        for _ in 1..FAILURES_TO_REST {
            refresh(&db.pool, &reader).await.unwrap();
        }
        let (active, failures, rests): (bool, i16, bool) = sqlx::query_as(
            "SELECT active, failures, next_read_at > now() + interval '23 hours' FROM job_boards WHERE board = 'busy'",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!((active, failures, rests), (false, FAILURES_TO_REST, true));
        assert_eq!(
            refresh(&db.pool, &reader).await.unwrap().boards,
            1,
            "resting"
        );
        sqlx::query(
            "UPDATE job_boards SET next_read_at = now() - interval '1 second' WHERE board = 'busy'",
        )
        .execute(&db.admin)
        .await
        .unwrap();
        assert_eq!(
            refresh(&db.pool, &reader).await.unwrap().boards,
            2,
            "tried again"
        );

        // A later seed keeps labels nobody re-states.
        let mut unlabelled = board(Source::Greenhouse, "faire", "Faire");
        unlabelled.size = None;
        seed(&db.pool, &[unlabelled]).await.unwrap();
        let size: Option<String> =
            sqlx::query_scalar("SELECT size FROM companies WHERE slug = 'faire'")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(size.as_deref(), Some("201-1000"));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_aggregator_is_searched_by_role_and_keeps_each_employer() {
        let db = TestDb::migrated().await;
        let reader = Reader::new(stand_in().await, Duration::ZERO);
        let keys = jobs::adzuna::Keys {
            app_id: "id".into(),
            app_key: secrecy::SecretString::from("secret".to_owned()),
        };
        let outcome = refresh_aggregator(&db.pool, &reader, &keys).await.unwrap();
        assert_eq!(
            (outcome.boards, outcome.postings, outcome.problems),
            (1, 1, 0)
        );
        let stored: (String, String, String) = sqlx::query_as(
            "SELECT j.employer, j.url, b.source FROM jobs j JOIN job_boards b ON b.id = j.board_id",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(
            stored,
            (
                "Desjardins".into(),
                "https://www.adzuna.ca/land/ad/a1".into(),
                "adzuna".into()
            )
        );
        // Board reads leave the aggregator alone.
        let boards = refresh(&db.pool, &reader).await.unwrap();
        assert_eq!(boards.boards, 0);
        // Read once a day: a second search the same day asks nothing.
        assert_eq!(
            refresh_aggregator(&db.pool, &reader, &keys)
                .await
                .unwrap()
                .boards,
            0
        );
        // Wrong keys (a day later): a problem noted, nothing lost.
        sqlx::query("UPDATE job_boards SET last_read_at = now() - interval '2 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        let wrong = jobs::adzuna::Keys {
            app_id: "id".into(),
            app_key: secrecy::SecretString::from("nope".to_owned()),
        };
        let outcome = refresh_aggregator(&db.pool, &reader, &wrong).await.unwrap();
        assert_eq!(outcome.problems, 1);
        let open = || async {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM jobs WHERE closed_at IS NULL")
                .fetch_one(&db.admin)
                .await
                .unwrap()
        };
        assert_eq!(open().await, 1);

        // Once the employer's own board is read, the aggregator's copy of its roles goes:
        // the same role must not show twice, and the company's board is the better source.
        seed(
            &db.pool,
            &[board(Source::Lever, "desjardins", "Desjardins Inc.")],
        )
        .await
        .unwrap();
        sqlx::query("UPDATE job_boards SET last_read_at = now() - interval '2 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        let outcome = refresh_aggregator(&db.pool, &reader, &keys).await.unwrap();
        assert_eq!((outcome.postings, outcome.closed), (0, 1));
        assert_eq!(open().await, 0);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_board_that_is_off_closes_its_roles_and_a_new_listing_takes_them_over() {
        let db = TestDb::migrated().await;
        seed(
            &db.pool,
            &[
                board(Source::Greenhouse, "faire", "Faire"),
                board(Source::Lever, "faire-new", "Faire"),
            ],
        )
        .await
        .unwrap();
        let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM job_boards ORDER BY board")
            .fetch_all(&db.admin)
            .await
            .unwrap();
        let (old, new) = (ids[0], ids[1]);
        let listing = |id: &str, url: &str| Posting {
            external_id: id.into(),
            employer: None,
            title: "Senior Data Scientist".into(),
            location: "Toronto, ON".into(),
            remote: false,
            url: url.into(),
            posted_at: None,
            pay: None,
            requisition_id: None,
            description: String::new(),
            raw: json!({}),
        };
        assert_eq!(
            store(&db.pool, old, "Faire", &[listing("1", "https://old")])
                .await
                .unwrap(),
            (1, 0)
        );
        // The same role on the company's other board while the first still lists it: the
        // first keeps it.
        assert_eq!(
            store(&db.pool, new, "Faire", &[listing("n1", "https://new")])
                .await
                .unwrap(),
            (0, 0)
        );
        let state = || async {
            sqlx::query_as::<_, (Uuid, String, bool)>(
                "SELECT board_id, url, closed_at IS NULL FROM jobs",
            )
            .fetch_all(&db.admin)
            .await
            .unwrap()
        };
        assert_eq!(state().await, [(old, "https://old".to_owned(), true)]);

        // The old board answers 404: it is switched off, and what it listed is closed.
        note(&db.pool, old, Read::Gone, None, None).await.unwrap();
        assert_eq!(state().await, [(old, "https://old".to_owned(), false)]);
        // The new board's listing now takes the role over: one row, open, with the new link.
        assert_eq!(
            store(&db.pool, new, "Faire", &[listing("n1", "https://new")])
                .await
                .unwrap(),
            (1, 0)
        );
        assert_eq!(state().await, [(new, "https://new".to_owned(), true)]);
        // A posting the database refuses (a date that is none) is skipped, not the board.
        let mut odd = listing("n2", "https://new/2");
        odd.title = "Accountant".into();
        odd.posted_at = Some("not a date".into());
        assert_eq!(
            store(&db.pool, new, "Faire", &[odd, listing("n1", "https://new")])
                .await
                .unwrap(),
            (1, 0)
        );
        db.drop_schema().await;
    }

    /// Slug, careers page, its system, the day checked, head-office city, status, boards.
    type CareersRow = (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        i64,
    );

    #[tokio::test]
    async fn a_company_is_known_by_its_careers_page_even_when_no_board_is_read() {
        let db = TestDb::migrated().await;
        let read = board(Source::Greenhouse, "faire", "Faire");
        let known = jobs::Company {
            name: "CIBC".into(),
            slug: "cibc".into(),
            boards: vec![],
            careers_url: Some("https://www.cibc.com/en/about-cibc/careers.html".into()),
            careers_system: Some("workday".into()),
            careers_verified_on: Some("2026-12-11".into()),
            hq_city: Some("Toronto".into()),
            ..board(Source::Greenhouse, "unused", "CIBC")
        };
        seed(&db.pool, &[read, known.clone()]).await.unwrap();
        // Seeded again, as on every round of the worker: nothing doubles or is lost.
        seed(&db.pool, &[known]).await.unwrap();
        let rows: Vec<CareersRow> = sqlx::query_as(
            "SELECT c.slug, c.careers_url, c.careers_system, to_char(c.careers_verified_on, 'YYYY-MM-DD'), c.hq_city,
                    c.status, (SELECT count(*) FROM job_boards b WHERE b.company_id = c.id)
             FROM companies c ORDER BY c.slug",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);
        // Known by its careers page, with the day it was checked, and no board to read.
        assert_eq!(
            rows[0],
            (
                "cibc".to_owned(),
                Some("https://www.cibc.com/en/about-cibc/careers.html".to_owned()),
                Some("workday".to_owned()),
                Some("2026-12-11".to_owned()),
                Some("Toronto".to_owned()),
                "active".to_owned(),
                0
            )
        );
        // A company with a board oria reads runs on that board's system.
        assert_eq!(
            (rows[1].0.as_str(), rows[1].2.as_deref(), rows[1].6),
            ("faire", Some("greenhouse"), 1)
        );
        // A careers page cannot be recorded without the day it was checked.
        let unchecked =
            sqlx::query("UPDATE companies SET careers_verified_on = NULL WHERE slug = 'cibc'")
                .execute(&db.admin)
                .await;
        assert!(unchecked.is_err());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn pay_midpoints_follow_roles_level_and_place() {
        let db = TestDb::migrated().await;
        seed(&db.pool, &[board(Source::Greenhouse, "faire", "Faire")])
            .await
            .unwrap();
        let reader = Reader::new(stand_in().await, Duration::ZERO);
        refresh(&db.pool, &reader).await.unwrap();
        let profile = |roles: &[&str], experience: &str, city: Option<&str>| Profile {
            role_ids: roles.iter().map(|r| r.to_string()).collect(),
            experience: Some(experience.into()),
            city_id: city.map(Into::into),
            ..Profile::default()
        };
        let got = pay_midpoints(
            &db.pool,
            &profile(&["data-scientist"], "senior", Some("toronto-on")),
        )
        .await
        .unwrap();
        assert_eq!(got, [157_500]);
        assert!(
            pay_midpoints(&db.pool, &profile(&["data-scientist"], "early", None))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            pay_midpoints(
                &db.pool,
                &profile(&["data-scientist"], "senior", Some("calgary-ab"))
            )
            .await
            .unwrap()
            .is_empty()
        );
        assert_eq!(
            pay_midpoints(&db.pool, &profile(&["accountant"], "mid", None))
                .await
                .unwrap(),
            [77_500]
        );
        db.drop_schema().await;
    }
}
