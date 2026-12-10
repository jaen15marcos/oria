//! Matching (M1-08, spec 3.4): hard filters in SQL, full-text ranking, a model rerank of the
//! top 30 with one reason each, reasons cached by (profile version, job), and the run
//! skipped when neither the profile nor the candidate postings changed. The worker runs it
//! once a day for each active candidate and writes the daily email to the outbox.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use matching::rerank::{self, Candidate, Person};
use profile::cv::Evidence;
use profile::questions::{Experience, LocationMode};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;
use crate::profile::{Profile, load};

/// How many postings the rerank sees (spec 3.4).
pub const TOP: i64 = 30;
/// Postings older than this are left out (spec 3.6, OWNER CONFIRM: 14 days by default).
pub const MAX_AGE_DAYS: i32 = 14;

/// The hard filters of spec 3.4, shared by the run and the onboarding preview. Binds:
/// $1 roles, $2 level, $3 location mode, $4 city, $5 pay floor, $6 days, $7 blocked
/// employers (lowercase), $8 needs sponsorship.
macro_rules! filters {
    () => {
        "j.closed_at IS NULL
         AND j.role_ids && $1
         AND ($2::text IS NULL OR j.seniority IS NULL OR j.seniority = $2)
         AND (CASE $3::text
                WHEN 'remote' THEN j.remote
                WHEN 'city' THEN $4 = ANY (j.city_ids)
                WHEN 'both' THEN j.remote OR $4 = ANY (j.city_ids)
                ELSE true END)
         AND ($5::int IS NULL OR j.pay_max IS NULL OR j.pay_max >= $5)
         AND coalesce(j.posted_at, j.first_seen_at) >= now() - make_interval(days => $6)
         AND NOT (lower(j.employer) = ANY ($7))
         AND NOT ($8 AND j.description ~* '(no|not|unable to|cannot|can''t|won''t)\\s+(be\\s+able\\s+to\\s+)?(provide|offer|support|sponsor)\\S*\\s*(visa\\s+)?(sponsor|work permit)')"
    };
}

/// What the filters and the ranking need from a person.
struct Inputs {
    profile: Profile,
    evidence: Option<Evidence>,
}

impl Inputs {
    fn blocked(&self) -> Vec<String> {
        // The current employer is on the block list by default (spec 3.6).
        self.evidence
            .iter()
            .flat_map(|e| &e.experience)
            .filter(|job| job.end.as_deref() == Some("present"))
            .map(|job| job.employer.trim().to_lowercase())
            .collect()
    }

    fn needs_sponsorship(&self) -> bool {
        self.profile.work_status.as_deref() == Some("needs_sponsorship")
    }

    fn role_labels(&self) -> Vec<String> {
        self.profile
            .role_ids
            .iter()
            .filter_map(|id| profile::taxonomy::role(id))
            .map(|role| role.label.clone())
            .collect()
    }

    /// A `websearch_to_tsquery` text: the roles as phrases and the CV's skills, any of them.
    fn search(&self) -> String {
        let clean = |term: &str| term.replace(['"', '\''], " ").trim().to_owned();
        let mut terms: Vec<String> = self
            .role_labels()
            .iter()
            .map(|label| format!("\"{}\"", clean(label)))
            .collect();
        terms.extend(
            self.evidence
                .iter()
                .flat_map(|e| &e.skills)
                .take(20)
                .map(|skill| clean(skill))
                .filter(|s| !s.is_empty()),
        );
        terms.join(" or ")
    }

    fn person(&self) -> Person {
        let level = self
            .profile
            .experience
            .as_deref()
            .and_then(Experience::parse)
            .map(|level| {
                match level {
                    Experience::Early => "student or under 2 years",
                    Experience::Mid => "2 to 7 years",
                    Experience::Senior => "8 or more years, or leading people",
                }
                .to_owned()
            });
        let city = self
            .profile
            .city_id
            .as_deref()
            .and_then(profile::taxonomy::city)
            .map(|city| city.label());
        let place = match (
            self.profile
                .location_mode
                .as_deref()
                .and_then(LocationMode::parse),
            city,
        ) {
            (Some(LocationMode::Remote), _) | (_, None) => "remote in Canada".to_owned(),
            (Some(LocationMode::Both), Some(city)) => format!("{city}, or remote in Canada"),
            (_, Some(city)) => city,
        };
        let evidence = self.evidence.clone().unwrap_or_default();
        let mut experience = Vec::new();
        for job in &evidence.experience {
            experience.push(format!("{} at {}", job.title, job.employer));
            experience.extend(job.lines.iter().take(3).cloned());
        }
        Person {
            roles: self.role_labels(),
            level,
            place,
            skills: evidence.skills.into_iter().take(20).collect(),
            experience,
        }
    }
}

async fn inputs(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
) -> Result<Inputs, sqlx::Error> {
    let profile = load(transaction, user).await?;
    let evidence: Option<Value> = sqlx::query_scalar(
        "SELECT evidence FROM documents WHERE user_id = $1 AND status = 'done'
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(user)
    .fetch_optional(&mut **transaction)
    .await?
    .flatten();
    Ok(Inputs {
        profile,
        evidence: evidence.and_then(|value| serde_json::from_value(value).ok()),
    })
}

type CandidateRow = (Uuid, String, String, String, bool, Option<i32>, String);

async fn candidates(
    transaction: &mut Transaction<'static, Postgres>,
    inputs: &Inputs,
) -> Result<Vec<Candidate>, sqlx::Error> {
    let targets: Vec<String> = inputs
        .profile
        .target_companies
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let rows: Vec<CandidateRow> = sqlx::query_as(concat!(
        "SELECT j.id, j.title, j.employer, j.location, j.remote, j.pay_max, left(j.description, 600)
         FROM jobs j WHERE ",
        filters!(),
        " ORDER BY (lower(j.employer) = ANY ($9)) DESC,
                   ts_rank(j.search, websearch_to_tsquery('english', $10)) DESC,
                   coalesce(j.posted_at, j.first_seen_at) DESC, j.id
          LIMIT $11"
    ))
    .bind(&inputs.profile.role_ids)
    .bind(&inputs.profile.experience)
    .bind(&inputs.profile.location_mode)
    .bind(&inputs.profile.city_id)
    .bind(inputs.profile.pay_floor)
    .bind(MAX_AGE_DAYS)
    .bind(inputs.blocked())
    .bind(inputs.needs_sponsorship())
    .bind(targets)
    .bind(inputs.search())
    .bind(TOP)
    .fetch_all(&mut **transaction)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, title, employer, location, remote, pay_max, snippet)| Candidate {
                id,
                title,
                employer,
                location,
                remote,
                pay_max,
                snippet,
            },
        )
        .collect())
}

/// What a run did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// False when the profile and the candidate postings were the same as last time.
    pub ran: bool,
    pub matches: usize,
    pub new: usize,
}

/// Runs matching for one user. Nothing happens before the profile is complete.
pub async fn run_for(state: &AppState, user: Uuid) -> Result<Run, sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let inputs = inputs(&mut transaction, user).await?;
    if !inputs.profile.completed {
        transaction.commit().await?;
        return Ok(Run::default());
    }
    let found = candidates(&mut transaction, &inputs).await?;
    let mut ids: Vec<String> = found.iter().map(|c| c.id.to_string()).collect();
    ids.sort();
    let key: String = Sha256::digest(ids.join(",").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let version = inputs.profile.version;
    let last: Option<(i32, String)> =
        sqlx::query_as("SELECT profile_version, jobs_key FROM match_runs WHERE user_id = $1")
            .bind(user)
            .fetch_optional(&mut *transaction)
            .await?;
    if last == Some((version, key.clone())) {
        sqlx::query("UPDATE match_runs SET ran_at = now() WHERE user_id = $1")
            .bind(user)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        return Ok(Run {
            ran: false,
            ..Run::default()
        });
    }
    // Reasons already written for this profile version are kept (spec 3.4).
    let cached: Vec<(Uuid, Option<String>, i32)> = sqlx::query_as(
        "SELECT job_id, reason, rank FROM matches WHERE user_id = $1 AND profile_version = $2 AND job_id = ANY ($3)",
    )
    .bind(user)
    .bind(version)
    .bind(found.iter().map(|c| c.id).collect::<Vec<_>>())
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    let fresh: Vec<Candidate> = found
        .iter()
        .filter(|c| !cached.iter().any(|(id, _, _)| *id == c.id))
        .cloned()
        .collect();
    let person = inputs.person();
    // The model call is outside any transaction: it can take seconds.
    let ranked: Vec<(Uuid, Option<String>)> = match rerank::rerank(&state.ai, user, &person, &fresh)
        .await
    {
        Ok(ranked) => {
            let mut ordered: Vec<(Uuid, Option<String>)> =
                ranked.into_iter().map(|r| (r.id, Some(r.reason))).collect();
            // A posting the model left out is not a fit: remembered, so it is not asked again.
            let left_out: Vec<(Uuid, Option<String>)> = fresh
                .iter()
                .filter(|c| !ordered.iter().any(|(id, _)| *id == c.id))
                .map(|c| (c.id, None))
                .collect();
            ordered.extend(left_out);
            ordered
        }
        Err(error) => {
            if !matches!(error, ai::AiError::Unavailable) {
                tracing::warn!(user = %user, "the rerank failed; reasons written from the facts");
            }
            fresh
                .iter()
                .map(|c| (c.id, Some(rerank::fallback(&person, c))))
                .collect()
        }
    };
    let mut cached = cached;
    cached.sort_by_key(|(_, _, rank)| *rank);
    let order: Vec<(Uuid, Option<String>)> = ranked
        .into_iter()
        .chain(cached.into_iter().map(|(id, reason, _)| (id, reason)))
        .collect();

    let mut transaction = db::as_user(&state.pool, user).await?;
    let before: Vec<Uuid> =
        sqlx::query_scalar("SELECT job_id FROM matches WHERE user_id = $1 AND reason IS NOT NULL")
            .bind(user)
            .fetch_all(&mut *transaction)
            .await?;
    sqlx::query("UPDATE matches SET current = false WHERE user_id = $1")
        .bind(user)
        .execute(&mut *transaction)
        .await?;
    let mut run = Run {
        ran: true,
        ..Run::default()
    };
    for (rank, (job, reason)) in order.iter().enumerate() {
        sqlx::query(
            "INSERT INTO matches (user_id, job_id, profile_version, rank, reason, current)
             VALUES ($1, $2, $3, $4, $5, true)
             ON CONFLICT (user_id, job_id) DO UPDATE
               SET profile_version = $3, rank = $4, reason = $5, current = true",
        )
        .bind(user)
        .bind(job)
        .bind(version)
        .bind(i32::try_from(rank).unwrap_or(i32::MAX))
        .bind(reason)
        .execute(&mut *transaction)
        .await?;
        if reason.is_some() {
            run.matches += 1;
            if !before.contains(job) {
                run.new += 1;
            }
        }
    }
    sqlx::query(
        "INSERT INTO match_runs (user_id, profile_version, jobs_key, ran_at) VALUES ($1, $2, $3, now())
         ON CONFLICT (user_id) DO UPDATE SET profile_version = $2, jobs_key = $3, ran_at = now()",
    )
    .bind(user)
    .bind(version)
    .bind(&key)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(run)
}

type MatchRow = (
    Uuid,
    String,
    String,
    String,
    bool,
    String,
    Option<i32>,
    Option<i32>,
    Option<String>,
    String,
);

async fn list(state: &AppState, user: Uuid) -> Result<Value, sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let rows: Vec<MatchRow> = sqlx::query_as(
        "SELECT j.id, j.title, j.employer, j.location, j.remote, j.url, j.pay_min, j.pay_max,
                to_char(j.posted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD'), m.reason
         FROM matches m JOIN jobs j ON j.id = m.job_id
         WHERE m.user_id = $1 AND m.current AND m.reason IS NOT NULL AND j.closed_at IS NULL
         ORDER BY m.rank",
    )
    .bind(user)
    .fetch_all(&mut *transaction)
    .await?;
    let ran_at: Option<String> =
        sqlx::query_scalar("SELECT to_char(ran_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM match_runs WHERE user_id = $1")
            .bind(user)
            .fetch_optional(&mut *transaction)
            .await?;
    transaction.commit().await?;
    let matches: Vec<Value> = rows
        .into_iter()
        .map(|(id, title, employer, location, remote, url, pay_min, pay_max, posted_on, reason)| {
            json!({
                "id": id, "title": title, "employer": employer, "location": location, "remote": remote,
                "url": url, "pay_min": pay_min, "pay_max": pay_max, "posted_on": posted_on, "reason": reason,
            })
        })
        .collect();
    Ok(json!({ "matches": matches, "ran_at": ran_at }))
}

/// `GET /api/v1/matches`: the current matches, best first, each with its reason.
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    list(&state, user.id).await.map(Json).map_err(database)
}

/// `POST /api/v1/matches/refresh`: runs matching now (skipped when nothing changed) and
/// answers the matches. The completion screen calls it (spec 3.3, "then the first matches").
pub async fn refresh(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    run_for(&state, user.id).await.map_err(database)?;
    list(&state, user.id).await.map(Json).map_err(database)
}

/// `GET /api/v1/profile/preview`: how many open roles fit the answers so far (spec 3.3,
/// "a preview of matching roles counting up"). Null before any role is chosen.
pub async fn preview(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let inputs = inputs(&mut transaction, user.id).await.map_err(database)?;
    if inputs.profile.role_ids.is_empty() {
        transaction.commit().await.map_err(database)?;
        return Ok(Json(json!({ "count": null })));
    }
    let count: i64 = sqlx::query_scalar(concat!("SELECT count(*) FROM jobs j WHERE ", filters!()))
        .bind(&inputs.profile.role_ids)
        .bind(&inputs.profile.experience)
        .bind(&inputs.profile.location_mode)
        .bind(&inputs.profile.city_id)
        .bind(inputs.profile.pay_floor)
        .bind(MAX_AGE_DAYS)
        .bind(inputs.blocked())
        .bind(inputs.needs_sponsorship())
        .fetch_one(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "count": count })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailChoice {
    daily: bool,
}

/// `PUT /api/v1/me/email`: turns the daily email on or off.
pub async fn email_choice(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(choice): Json<EmailChoice>,
) -> Result<StatusCode, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    sqlx::query(
        "INSERT INTO profiles (user_id, daily_email) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET daily_email = $2",
    )
    .bind(user.id)
    .bind(choice.daily)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Puts the daily email of new matches in the outbox, once per match, for users who want it.
pub async fn queue_email(state: &AppState, user: Uuid, app_url: &str) -> Result<bool, sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let wanted: Option<(String, bool)> = sqlx::query_as(
        "SELECT u.email, p.daily_email FROM users u JOIN profiles p ON p.user_id = u.id WHERE u.id = $1",
    )
    .bind(user)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((to, true)) = wanted else {
        transaction.commit().await?;
        return Ok(false);
    };
    let fresh: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT m.id, j.title, j.employer, m.reason FROM matches m JOIN jobs j ON j.id = m.job_id
         WHERE m.user_id = $1 AND m.current AND m.reason IS NOT NULL AND m.emailed_at IS NULL AND j.closed_at IS NULL
         ORDER BY m.rank",
    )
    .bind(user)
    .fetch_all(&mut *transaction)
    .await?;
    let lines: Vec<notify::MatchLine> = fresh
        .iter()
        .map(|(_, title, employer, reason)| notify::MatchLine {
            title: title.clone(),
            employer: employer.clone(),
            reason: reason.clone(),
        })
        .collect();
    let Some(email) = notify::daily_matches(&to, &lines, app_url, &format!("{app_url}/settings"))
    else {
        transaction.commit().await?;
        return Ok(false);
    };
    sqlx::query(
        "INSERT INTO emails (user_id, to_address, kind, subject, body) VALUES ($1, $2, 'daily_matches', $3, $4)",
    )
    .bind(user)
    .bind(&email.to)
    .bind(&email.subject)
    .bind(&email.text)
    .execute(&mut *transaction)
    .await?;
    sqlx::query("UPDATE matches SET emailed_at = now() WHERE id = ANY ($1)")
        .bind(fresh.iter().map(|(id, ..)| *id).collect::<Vec<_>>())
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(true)
}

/// Complete profiles of users seen in the last 7 days with no run today (spec 3.4: active
/// means signed in within 7 days; the runs stop after that and resume at the next sign-in).
pub async fn due(pool: &sqlx::PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let users = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN profiles p ON p.user_id = u.id
         LEFT JOIN match_runs r ON r.user_id = u.id
         WHERE p.completed_at IS NOT NULL
           AND u.last_seen_at > now() - interval '7 days'
           AND (r.ran_at IS NULL OR r.ran_at < date_trunc('day', now()))
         ORDER BY u.id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(users)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use ai::testing::Scripted;
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::test_support::{body_json, send};

    fn app(state: &AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state.clone()))
    }

    pub(crate) async fn signed_up(state: &AppState, email: &str) -> (String, Uuid) {
        let body =
            json!({ "email": email, "password": "a long enough password", "age_confirmed": true });
        let request = Request::post("/api/v1/auth/sign-up")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = send(app(state), request).await;
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let id = body_json(response).await["user"]["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        (cookie, id)
    }

    /// A complete profile: data scientist or ML engineer, 2 to 7 years, Toronto, at least
    /// C$100,000, Faire named; a CV with Shopify as the current employer and Python, SQL.
    pub(crate) async fn ready(db: &TestDb, user: Uuid, work_status: &str) {
        sqlx::query(
            "INSERT INTO profiles (user_id, search_stage, work_status, role_ids, experience, location_mode, city_id,
               employer_kind, target_companies, pay_floor, agent_mode, weekly_applications, cv_later, completed_at)
             VALUES ($1, 'now', $2, '{data-scientist,machine-learning-engineer}', 'mid', 'city', 'toronto-on',
               'startup', '{Faire}', 100000, 'copilot', 15, false, now())",
        )
        .bind(user)
        .bind(work_status)
        .execute(&db.admin)
        .await
        .unwrap();
        let evidence = json!({
            "summary": null,
            "experience": [{"employer": "Shopify", "title": "Data scientist", "start": "2020", "end": "present", "lines": ["Built churn models"]}],
            "education": [], "skills": ["Python", "SQL"], "projects": [],
        });
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status, evidence)
             VALUES ($1, 'cv', 'pasted', 10, sha256('x'), 'x', 'done', $2)",
        )
        .bind(user)
        .bind(evidence)
        .execute(&db.admin)
        .await
        .unwrap();
    }

    /// Adds a posting; answers its id.
    pub(crate) async fn posting(db: &TestDb, title: &str, employer: &str, fields: Value) -> Uuid {
        let board: Uuid = sqlx::query_scalar(
            "INSERT INTO job_boards (source, board, employer) VALUES ('greenhouse', 'test', 'Test')
             ON CONFLICT (source, board) DO UPDATE SET employer = 'Test' RETURNING id",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        let text = |key: &str, default: &str| {
            fields
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        let roles: Vec<String> = fields
            .get("roles")
            .and_then(Value::as_array)
            .map(|roles| {
                roles
                    .iter()
                    .filter_map(|r| r.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_else(|| vec!["data-scientist".into()]);
        sqlx::query_scalar(
            "INSERT INTO jobs (board_id, external_id, employer, title, location, remote, city_ids, role_ids, seniority,
               url, posted_at, pay_min, pay_max, description, raw, dedupe_key, closed_at)
             VALUES ($1, gen_random_uuid()::text, $2, $3, $4, $5, $6, $7, $8, 'https://example.invalid/job',
               now() - make_interval(days => $9), $10, $11, $12, '{}', gen_random_uuid()::text,
               CASE WHEN $13 THEN now() END)
             RETURNING id",
        )
        .bind(board)
        .bind(employer)
        .bind(title)
        .bind(text("location", "Toronto, ON"))
        .bind(fields.get("remote").and_then(Value::as_bool).unwrap_or(false))
        .bind(vec![text("city", "toronto-on")])
        .bind(roles)
        .bind(fields.get("seniority").and_then(Value::as_str))
        .bind(fields.get("age").and_then(Value::as_i64).unwrap_or(1) as i32)
        .bind(fields.get("pay_max").and_then(Value::as_i64).map(|pay| pay as i32 - 20_000))
        .bind(fields.get("pay_max").and_then(Value::as_i64).map(|pay| pay as i32))
        .bind(text("description", "Python and SQL every day."))
        .bind(fields.get("closed").and_then(Value::as_bool).unwrap_or(false))
        .fetch_one(&db.admin)
        .await
        .unwrap()
    }

    async fn get(state: &AppState, cookie: &str, path: &str) -> Value {
        let request = Request::get(path)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        body_json(send(app(state), request).await).await
    }

    async fn post(state: &AppState, cookie: &str, path: &str) -> Value {
        let request = Request::post(path)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        body_json(send(app(state), request).await).await
    }

    #[tokio::test]
    async fn hard_filters_leave_only_roles_that_fit_with_reasons_from_the_facts() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        assert_eq!(
            get(&state, &cookie, "/api/v1/profile/preview").await["count"],
            Value::Null
        );
        ready(&db, ada, "needs_sponsorship").await;

        let fits = posting(
            &db,
            "Data Scientist",
            "Wealthsimple",
            json!({"pay_max": 150000}),
        )
        .await;
        let target = posting(
            &db,
            "Machine Learning Engineer",
            "Faire",
            json!({"roles": ["machine-learning-engineer"]}),
        )
        .await;
        let remote = posting(
            &db,
            "Data Scientist, Remote",
            "Clio",
            json!({"remote": true, "city": "nowhere"}),
        )
        .await;
        for (title, employer, fields) in [
            ("Data Scientist", "Shopify", json!({})),
            (
                "Data Scientist",
                "Cohere",
                json!({"city": "vancouver-bc", "location": "Vancouver, BC"}),
            ),
            (
                "Senior Data Scientist",
                "Ada",
                json!({"seniority": "senior"}),
            ),
            ("Data Scientist", "RBC", json!({"pay_max": 90000})),
            ("Data Scientist", "TD", json!({"age": 30})),
            ("Accountant", "KPMG", json!({"roles": ["accountant"]})),
            (
                "Data Scientist",
                "Stripe",
                json!({"description": "We cannot provide visa sponsorship for this role."}),
            ),
            ("Data Scientist", "Gone Ltd", json!({"closed": true})),
        ] {
            posting(&db, title, employer, fields).await;
        }
        assert_eq!(
            get(&state, &cookie, "/api/v1/profile/preview").await["count"],
            2
        );

        let body = post(&state, &cookie, "/api/v1/matches/refresh").await;
        let ids: Vec<&str> = body["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, [target.to_string(), fits.to_string()]);
        assert_eq!(
            body["matches"][1]["reason"],
            "Fits your search for data scientist roles in Toronto, ON, and pays up to $150,000; it asks for Python and SQL, which your CV shows."
        );
        assert!(body["ran_at"].as_str().unwrap().ends_with('Z'));
        let _ = remote;

        // Nothing changed: the run is skipped.
        assert_eq!(
            run_for(&state, ada).await.unwrap(),
            Run {
                ran: false,
                matches: 0,
                new: 0
            }
        );
        assert_eq!(
            get(&state, &cookie, "/api/v1/matches").await["matches"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_model_ranks_new_postings_and_cached_reasons_are_not_asked_again() {
        let db = TestDb::migrated().await;
        let first = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let second = posting(&db, "Data Scientist II", "Clio", json!({})).await;
        let answer = format!(
            "{{\"matches\": [{{\"job\": \"{second}\", \"reason\": \"Your churn models fit their retention work.\"}}]}}"
        );
        let provider = Scripted::new(
            "main",
            vec![Scripted::text(&answer), Scripted::text("{\"matches\": []}")],
        );
        let gateway = ai::Gateway::new(
            vec![provider.clone()],
            Arc::new(ai::MemoryLedger::default()),
            crate::DEFAULT_CEILINGS,
        );
        let state = AppState::with_gateway(db.pool.clone(), gateway);
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;

        assert_eq!(
            run_for(&state, ada).await.unwrap(),
            Run {
                ran: true,
                matches: 1,
                new: 1
            }
        );
        let body = get(&state, &cookie, "/api/v1/matches").await;
        assert_eq!(body["matches"][0]["id"], second.to_string());
        assert_eq!(
            body["matches"].as_array().unwrap().len(),
            1,
            "the posting left out is not a match"
        );

        // A new posting: only it goes to the model.
        let third = posting(&db, "Data Scientist, Growth", "Ada", json!({})).await;
        assert_eq!(
            run_for(&state, ada).await.unwrap(),
            Run {
                ran: true,
                matches: 1,
                new: 0
            }
        );
        let ai::Part::Text(prompt) = &provider.asked()[1].1[0] else {
            panic!("a text part")
        };
        assert!(prompt.contains(&third.to_string()));
        assert!(!prompt.contains(&first.to_string()) && !prompt.contains(&second.to_string()));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_daily_email_goes_to_the_outbox_once_and_only_if_wanted() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        assert_eq!(due(&db.pool).await.unwrap(), [ada]);
        run_for(&state, ada).await.unwrap();
        assert!(due(&db.pool).await.unwrap().is_empty(), "already ran today");

        assert!(
            queue_email(&state, ada, "https://app.example")
                .await
                .unwrap()
        );
        assert!(
            !queue_email(&state, ada, "https://app.example")
                .await
                .unwrap(),
            "nothing new"
        );
        let (subject, body, status): (String, String, String) =
            sqlx::query_as("SELECT subject, body, status FROM emails")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            subject,
            "1 new role fits you: Data Scientist at Wealthsimple"
        );
        assert!(body.contains("https://app.example/settings"));
        assert_eq!(status, "held");

        let request = Request::put("/api/v1/me/email")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"daily\": false}"))
            .unwrap();
        assert_eq!(
            send(app(&state), request).await.status(),
            StatusCode::NO_CONTENT
        );
        posting(&db, "Data Scientist II", "Clio", json!({})).await;
        run_for(&state, ada).await.unwrap();
        assert!(
            !queue_email(&state, ada, "https://app.example")
                .await
                .unwrap(),
            "turned off"
        );
        let (cookie_b, grace) = signed_up(&state, "grace@example.ca").await;
        let _ = cookie_b;
        assert!(
            !queue_email(&state, grace, "https://app.example")
                .await
                .unwrap(),
            "no profile"
        );
        // An incomplete profile is not run.
        assert_eq!(run_for(&state, grace).await.unwrap(), Run::default());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn users_not_seen_for_a_week_are_not_run() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        sqlx::query("UPDATE users SET last_seen_at = now() - interval '8 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(due(&db.pool).await.unwrap().is_empty());
        db.drop_schema().await;
    }
}
