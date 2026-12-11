//! Matching (M1-08, spec 3.4): hard filters in SQL, full-text ranking, a model rerank of the
//! top 30 with one reason each, reasons cached by (profile version, job), and the run
//! skipped when neither the profile nor the candidate postings changed. The worker runs it
//! once a day for each active candidate (reminders are `reminders.rs`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use matching::rerank::{self, Candidate, Person};
use profile::cv::Evidence;
use profile::questions::{Experience, LocationMode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use std::time::Duration;
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;
use crate::profile::{Profile, load};

/// How many postings the rerank sees (spec 3.4).
pub const TOP: i64 = 30;
/// A posting first published longer ago than this is left out. Spec 3.6 named 14 days,
/// to be confirmed by the owner; measured on the live boards on 2026-12-10, 14 days keeps
/// 349 of 1,817 open roles and 30 days keeps 725, and a new person with a common profile
/// (a mid-level data scientist in Toronto) saw no match at all at 14. 30 until the owner
/// says otherwise (LOG #84).
pub const MAX_AGE_DAYS: i32 = 30;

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
         AND NOT (j.employer_key = ANY ($7))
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
            .map(|job| jobs::employer_key(&job.employer))
            .filter(|key| !key.is_empty())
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
    user: Uuid,
    inputs: &Inputs,
) -> Result<Vec<Candidate>, sqlx::Error> {
    let targets: Vec<String> = inputs
        .profile
        .target_companies
        .iter()
        .map(|name| jobs::employer_key(name))
        .collect();
    let rows: Vec<CandidateRow> = sqlx::query_as(concat!(
        "SELECT j.id, j.title, j.employer, j.location, j.remote, j.pay_max, left(j.description, 600)
         FROM jobs j JOIN job_boards b ON b.id = j.board_id LEFT JOIN companies c ON c.id = b.company_id
         WHERE ",
        filters!(),
        // A role the person marked "not for me" is never offered again.
        " AND NOT EXISTS (SELECT 1 FROM matches d
                          WHERE d.user_id = $13 AND d.job_id = j.id AND d.dismissed_at IS NOT NULL)",
        // Named companies first, then the kind of employer of question 6 (from the company's
        // labels, objective 15), then the text ranking.
        " ORDER BY (j.employer_key = ANY ($9)) DESC,
                   coalesce(CASE $12::text
                     WHEN 'startup' THEN c.stage = 'startup'
                     WHEN 'established_tech' THEN c.stage IN ('growth', 'enterprise')
                       AND c.industry NOT IN ('banking', 'insurance', 'pension', 'accounting', 'consulting', 'public_sector')
                     WHEN 'enterprise_public' THEN c.stage = 'enterprise' OR c.industry IN ('banking', 'insurance', 'pension', 'public_sector')
                     WHEN 'bank_insurer_pension' THEN c.industry IN ('banking', 'insurance', 'pension')
                     WHEN 'accounting_firm' THEN c.industry IN ('accounting', 'consulting')
                     WHEN 'corporate_finance' THEN c.industry NOT IN ('banking', 'insurance', 'pension', 'accounting', 'consulting')
                     ELSE false END, false) DESC,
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
    .bind(&inputs.profile.employer_kind)
    .bind(user)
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

/// Runs matching for one user, waiting for the model as long as it takes: the worker's way.
/// Nothing happens before the profile is complete.
pub async fn run_for(state: &AppState, user: Uuid) -> Result<Run, sqlx::Error> {
    run(state, user, None).await
}

/// A run that waits for the model's reasons at most `patience` (a person is looking at the
/// screen): past it, reasons are written from the facts, as when no model answers, and the
/// model is asked again by a later run.
async fn run(state: &AppState, user: Uuid, patience: Option<Duration>) -> Result<Run, sqlx::Error> {
    // One run at a time for a person in this process: two tabs, or a visit while the worker
    // runs them, would otherwise both ask the model about the same new roles. The second
    // waits, and then finds the first one's reasons kept and asks for nothing.
    let _turn = state.runs.turn(user).await;
    let mut transaction = db::as_user(&state.pool, user).await?;
    let inputs = inputs(&mut transaction, user).await?;
    if !inputs.profile.completed {
        transaction.commit().await?;
        return Ok(Run::default());
    }
    let found = candidates(&mut transaction, user, &inputs).await?;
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
    // Reasons written from the facts while no model answered are stand-ins: with any of
    // them among the current matches, and a model now set up, the run is not skipped, so
    // the model is asked for them.
    let stand_ins: bool = state.ai.is_configured()
        && sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM matches WHERE user_id = $1 AND current AND NOT by_model)",
        )
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
    if last == Some((version, key.clone())) && !stand_ins {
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
    // What the model already said for this profile version is kept (spec 3.4).
    let cached: Vec<(Uuid, Option<String>, i32)> = sqlx::query_as(
        "SELECT job_id, reason, rank FROM matches
         WHERE user_id = $1 AND profile_version = $2 AND job_id = ANY ($3) AND by_model",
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
    let asked = rerank::rerank(&state.ai, user, &person, &fresh);
    let answered = match patience {
        None => asked.await,
        Some(patience) => tokio::time::timeout(patience, asked)
            .await
            .unwrap_or_else(|_| Err(ai::AiError::Failed("slower than a person waits".into()))),
    };
    let (by_model, ranked): (bool, Vec<(Uuid, Option<String>)>) = match answered {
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
            (true, ordered)
        }
        Err(error) => {
            if !matches!(error, ai::AiError::Unavailable) {
                tracing::warn!(user = %user, "the rerank failed; reasons written from the facts");
            }
            let stand_ins = fresh
                .iter()
                .map(|c| (c.id, Some(rerank::fallback(&person, c))))
                .collect();
            (false, stand_ins)
        }
    };
    let mut cached = cached;
    cached.sort_by_key(|(_, _, rank)| *rank);
    // What was just ranked first, then what the model had ranked before; each with whether
    // the model said it.
    let order: Vec<(Uuid, Option<String>, bool)> = ranked
        .into_iter()
        .map(|(id, reason)| (id, reason, by_model))
        .chain(cached.into_iter().map(|(id, reason, _)| (id, reason, true)))
        .collect();

    let mut transaction = db::as_user(&state.pool, user).await?;
    db::one_at_a_time(&mut transaction, db::OneAtATime::Matches, user).await?;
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
    for (rank, (job, reason, by_model)) in order.iter().enumerate() {
        sqlx::query(
            "INSERT INTO matches (user_id, job_id, profile_version, rank, reason, current, by_model)
             VALUES ($1, $2, $3, $4, $5, true, $6)
             ON CONFLICT (user_id, job_id) DO UPDATE
               SET profile_version = $3, rank = $4, reason = $5, current = true, by_model = $6",
        )
        .bind(user)
        .bind(job)
        .bind(version)
        .bind(i32::try_from(rank).unwrap_or(i32::MAX))
        .bind(reason)
        .bind(by_model)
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
    String,
    bool,
    bool,
);

async fn list(state: &AppState, user: Uuid) -> Result<Value, sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let rows: Vec<MatchRow> = sqlx::query_as(
        "SELECT j.id, j.title, j.employer, j.location, j.remote, j.url, j.pay_min, j.pay_max,
                to_char(j.posted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD'), m.reason, b.source,
                m.saved_at IS NOT NULL,
                EXISTS (SELECT 1 FROM applications a WHERE a.user_id = m.user_id AND a.job_id = j.id)
         FROM matches m JOIN jobs j ON j.id = m.job_id JOIN job_boards b ON b.id = j.board_id
         WHERE m.user_id = $1 AND m.reason IS NOT NULL AND j.closed_at IS NULL
           AND m.dismissed_at IS NULL
           -- A saved role stays for as long as its posting is open, after today's matches.
           AND (m.current OR m.saved_at IS NOT NULL)
         ORDER BY m.current DESC, m.rank, m.saved_at",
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
        .map(|(id, title, employer, location, remote, url, pay_min, pay_max, posted_on, reason, source, saved, applied)| {
            // An aggregator's terms ask for its name beside its postings (objective 18).
            let via = (source == "adzuna").then_some("Adzuna");
            // Where the posting came from, so a person can tell a role an employer posted
            // here from one read off the company's own careers site.
            let origin = match source.as_str() {
                "employer" => "employer",
                "adzuna" => "aggregator",
                _ => "careers",
            };
            json!({
                "id": id, "title": title, "employer": employer, "location": location, "remote": remote,
                "url": url, "pay_min": pay_min, "pay_max": pay_max, "posted_on": posted_on, "reason": reason,
                "via": via, "origin": origin, "saved": saved, "applied": applied,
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

/// Whether the person's matches were worked out for their answers as they are now, within
/// the time they stand for (`AppState::matches_fresh`).
async fn fresh(state: &AppState, user: Uuid) -> Result<bool, sqlx::Error> {
    if state.matches_fresh.is_zero() {
        return Ok(false);
    }
    let mut transaction = db::as_user(&state.pool, user).await?;
    let fresh = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM match_runs r JOIN profiles p ON p.user_id = r.user_id
                        WHERE r.user_id = $1 AND r.profile_version = p.version
                          AND r.ran_at > now() - make_interval(secs => $2))",
    )
    .bind(user)
    .bind(state.matches_fresh.as_secs_f64())
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(fresh)
}

/// `POST /api/v1/matches/refresh`: the person's matches, worked out now unless they were
/// worked out moments ago for the same answers. The home screen calls it on every visit and
/// working them out is the costliest thing the server does (docs/LOAD.md), so a run stands
/// for a few minutes: a role published in that time shows on the next visit after it. New
/// answers or a new CV change the profile's version and are worked out at once; a closed
/// role, and what the person keeps or turns down, are read fresh by `list` every time.
pub async fn refresh(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    if !fresh(&state, user.id).await.map_err(database)? {
        run(&state, user.id, Some(state.model_patience))
            .await
            .map_err(database)?;
    }
    list(&state, user.id).await.map(Json).map_err(database)
}

/// `PUT /api/v1/matches/{id}/mark` with `{"mark": "saved" | "dismissed" | "none"}`: keeps a
/// match (it stays on the list for as long as the posting is open), turns it down (it
/// leaves the list and is never offered again), or takes either back. Answers the list as
/// it now stands. The id is the one the list gives. 404 for a role that is not among the
/// person's matches (another person's, or none at all).
pub async fn mark(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(job): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let mark = match body.get("mark").and_then(Value::as_str) {
        Some(mark @ ("saved" | "dismissed" | "none")) => mark.to_owned(),
        _ => {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "unknown_mark",
                "A match can be saved, dismissed, or neither.",
            ));
        }
    };
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    // Taking back "not for me" puts the role on the list again at once; the next run
    // decides whether it still fits.
    let changed = sqlx::query(
        "UPDATE matches
         SET current = current OR (dismissed_at IS NOT NULL AND $3 = 'none'),
             saved_at = CASE WHEN $3 = 'saved' THEN coalesce(saved_at, now()) END,
             dismissed_at = CASE WHEN $3 = 'dismissed' THEN coalesce(dismissed_at, now()) END
         WHERE user_id = $1 AND job_id = $2 AND reason IS NOT NULL",
    )
    .bind(user.id)
    .bind(job)
    .bind(mark)
    .execute(&mut *transaction)
    .await
    .map_err(database)?
    .rows_affected();
    transaction.commit().await.map_err(database)?;
    if changed == 0 {
        return Err(ApiError::not_found());
    }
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
               url, posted_at, pay_min, pay_max, description, raw, dedupe_key, closed_at, employer_key)
             VALUES ($1, gen_random_uuid()::text, $2, $3, $4, $5, $6, $7, $8, 'https://example.invalid/job',
               now() - make_interval(days => $9), $10, $11, $12, '{}', gen_random_uuid()::text,
               CASE WHEN $13 THEN now() END, $14)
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
        .bind(jobs::employer_key(employer))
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
            ("Data Scientist", "TD", json!({"age": 45})),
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
    async fn reasons_written_without_a_model_are_replaced_once_one_answers() {
        let db = TestDb::migrated().await;
        let kept = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        posting(&db, "Data Scientist II", "Clio", json!({})).await;
        // No model: both postings match, with reasons written from the facts.
        let without = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&without, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        assert_eq!(run_for(&without, ada).await.unwrap().matches, 2);
        let reason = |body: &Value| body["matches"][0]["reason"].as_str().unwrap().to_owned();
        assert!(
            reason(&get(&without, &cookie, "/api/v1/matches").await)
                .starts_with("Fits your search")
        );
        // Still no model, same postings: nothing to do.
        assert!(!run_for(&without, ada).await.unwrap().ran);

        // A model arrives (the owner sets the key). Same profile, same postings: the run is
        // not skipped; the model ranks both, keeps one, and its reason replaces the stand-in.
        let answer = format!(
            "{{\"matches\": [{{\"job\": \"{kept}\", \"reason\": \"Your churn models fit their retention work.\"}}]}}"
        );
        let provider = Scripted::new("main", vec![Scripted::text(&answer)]);
        let gateway = ai::Gateway::new(
            vec![provider.clone()],
            Arc::new(ai::MemoryLedger::default()),
            crate::DEFAULT_CEILINGS,
        );
        let with = AppState::with_gateway(db.pool.clone(), gateway);
        assert_eq!(
            run_for(&with, ada).await.unwrap(),
            Run {
                ran: true,
                matches: 1,
                new: 0
            }
        );
        let body = get(&with, &cookie, "/api/v1/matches").await;
        assert_eq!(body["matches"].as_array().unwrap().len(), 1);
        assert_eq!(reason(&body), "Your churn models fit their retention work.");
        // Now everything is the model's: the next run has nothing to do and asks nothing.
        assert!(!run_for(&with, ada).await.unwrap().ran);
        assert_eq!(provider.asked().len(), 1);
        db.drop_schema().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn many_runs_at_once_for_one_person_all_succeed() {
        let db = TestDb::migrated().await;
        for n in 0..12 {
            posting(
                &db,
                &format!("Data Scientist {n}"),
                "Wealthsimple",
                json!({}),
            )
            .await;
        }
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        // A double tap, two tabs, the worker and a visit: each run writes the same rows.
        // Without one writer at a time, the database kills some of them as deadlocks.
        for round in 0..3 {
            // A new posting each round, so no run is skipped.
            posting(
                &db,
                &format!("Data Scientist, round {round}"),
                "Clio",
                json!({}),
            )
            .await;
            let runs: Vec<_> = (0..8)
                .map(|_| {
                    let state = state.clone();
                    tokio::spawn(async move { run_for(&state, ada).await })
                })
                .collect();
            for run in runs {
                run.await.unwrap().expect("no run fails");
            }
        }
        let (rows, distinct): (i64, i64) =
            sqlx::query_as("SELECT count(*), count(DISTINCT job_id) FROM matches WHERE current")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!((rows, distinct), (15, 15));
        db.drop_schema().await;
    }

    async fn put(state: &AppState, cookie: &str, path: &str, body: Value) -> (u16, Value) {
        let request = Request::put(path)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ORIGIN, "http://localhost")
            .header(header::HOST, "localhost")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = send(app(state), request).await;
        (response.status().as_u16(), body_json(response).await)
    }

    #[tokio::test]
    async fn a_role_turned_down_never_comes_back_and_a_saved_one_stays_while_it_is_open() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        let keep = posting(&db, "Data Scientist, Growth", "Wealthsimple", json!({})).await;
        let no = posting(&db, "Data Scientist, Risk", "Clio", json!({})).await;
        let other = posting(&db, "Data Scientist, Search", "Faire", json!({})).await;
        let titles = |list: &Value| -> Vec<(String, bool)> {
            list["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    (
                        m["title"].as_str().unwrap().to_owned(),
                        m["saved"].as_bool().unwrap(),
                    )
                })
                .collect()
        };
        let first = post(&state, &cookie, "/api/v1/matches/refresh").await;
        assert_eq!(titles(&first).len(), 3);
        assert!(titles(&first).iter().all(|(_, saved)| !saved));

        // Only the three answers exist; anything else changes nothing.
        let path = |job: Uuid| format!("/api/v1/matches/{job}/mark");
        for body in [json!({"mark": "liked"}), json!({}), json!({"mark": 1})] {
            let (status, answer) = put(&state, &cookie, &path(keep), body).await;
            assert_eq!(status, 422, "{answer}");
            assert_eq!(answer["error"]["code"], "unknown_mark");
        }
        let (status, _) = put(
            &state,
            &cookie,
            &path(Uuid::now_v7()),
            json!({"mark": "saved"}),
        )
        .await;
        assert_eq!(status, 404);

        // Saved: marked on the list. Turned down: gone from the list at once.
        let (status, list) = put(&state, &cookie, &path(keep), json!({"mark": "saved"})).await;
        assert_eq!(status, 200);
        assert!(titles(&list).contains(&("Data Scientist, Growth".into(), true)));
        let (_, list) = put(&state, &cookie, &path(no), json!({"mark": "dismissed"})).await;
        assert_eq!(titles(&list).len(), 2);
        assert!(
            titles(&list)
                .iter()
                .all(|(title, _)| title != "Data Scientist, Risk")
        );

        // Another person can neither see nor change these marks.
        let (theirs, bob) = signed_up(&state, "bob@example.ca").await;
        ready(&db, bob, "citizen_pr").await;
        let (status, _) = put(&state, &theirs, &path(keep), json!({"mark": "dismissed"})).await;
        assert_eq!(status, 404, "no match of theirs yet");
        let list = post(&state, &theirs, "/api/v1/matches/refresh").await;
        assert_eq!(
            titles(&list).len(),
            3,
            "Bob still sees the role Ada turned down"
        );
        assert!(titles(&list).iter().all(|(_, saved)| !saved));

        // The next runs never offer the role again, and the email about new roles leaves it out.
        let again = post(&state, &cookie, "/api/v1/matches/refresh").await;
        assert_eq!(titles(&again).len(), 2);
        let found: Vec<String> = sqlx::query_scalar(
            "SELECT j.title FROM matches m JOIN jobs j ON j.id = m.job_id
             WHERE m.user_id = $1 AND m.current ORDER BY j.title",
        )
        .bind(ada)
        .fetch_all(&db.admin)
        .await
        .unwrap();
        assert_eq!(found, ["Data Scientist, Growth", "Data Scientist, Search"]);

        // The saved role falls out of today's matches (its posting grew old) and stays on
        // the list, after them; once the posting closes it goes.
        sqlx::query("UPDATE jobs SET posted_at = now() - interval '90 days' WHERE id = $1")
            .bind(keep)
            .execute(&db.admin)
            .await
            .unwrap();
        let later = post(&state, &cookie, "/api/v1/matches/refresh").await;
        assert_eq!(
            titles(&later),
            [
                ("Data Scientist, Search".to_owned(), false),
                ("Data Scientist, Growth".to_owned(), true)
            ]
        );
        sqlx::query("UPDATE jobs SET closed_at = now() WHERE id = $1")
            .bind(keep)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(
            titles(&get(&state, &cookie, "/api/v1/matches").await).len(),
            1
        );

        // Taking "not for me" back puts the role on the list again at once.
        let (_, list) = put(&state, &cookie, &path(no), json!({"mark": "none"})).await;
        assert!(titles(&list).contains(&("Data Scientist, Risk".into(), false)));
        // And taking a save back is only that.
        let (_, list) = put(&state, &cookie, &path(other), json!({"mark": "saved"})).await;
        assert!(titles(&list).contains(&("Data Scientist, Search".into(), true)));
        let (_, list) = put(&state, &cookie, &path(other), json!({"mark": "none"})).await;
        assert!(titles(&list).contains(&("Data Scientist, Search".into(), false)));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_kind_of_employer_chosen_ranks_first_after_named_companies() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await; // question 6: a start-up
        let big = posting(&db, "Data Scientist", "Bigco", json!({})).await;
        let small = posting(&db, "Data Scientist", "Smallco", json!({})).await;
        for (job, name, stage) in [(big, "Bigco", "enterprise"), (small, "Smallco", "startup")] {
            sqlx::query(
                "WITH c AS (INSERT INTO companies (name, slug, stage, industry) VALUES ($2, lower($2), $3, 'software') RETURNING id),
                      b AS (INSERT INTO job_boards (source, board, employer, company_id) SELECT 'ashby', lower($2), $2, id FROM c RETURNING id)
                 UPDATE jobs SET board_id = (SELECT id FROM b) WHERE id = $1",
            )
            .bind(job)
            .bind(name)
            .bind(stage)
            .execute(&db.admin)
            .await
            .unwrap();
        }
        let body = post(&state, &cookie, "/api/v1/matches/refresh").await;
        let order: Vec<&str> = body["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["employer"].as_str().unwrap())
            .collect();
        assert_eq!(order, ["Smallco", "Bigco"]);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn users_not_seen_for_a_week_are_not_run() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        assert_eq!(due(&db.pool).await.unwrap(), [ada], "seen today: due");
        sqlx::query("UPDATE users SET last_seen_at = now() - interval '8 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(due(&db.pool).await.unwrap().is_empty());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn matches_stand_for_a_while_but_new_answers_and_closed_roles_show_at_once() {
        let db = TestDb::migrated().await;
        let mut state = AppState::new(db.pool.clone());
        state.matches_fresh = std::time::Duration::from_secs(300);
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        let first = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let titles = |body: &Value| -> Vec<String> {
            body["matches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["title"].as_str().unwrap().to_owned())
                .collect()
        };
        let runs = || async {
            let ran: Option<String> =
                sqlx::query_scalar("SELECT ran_at::text FROM match_runs WHERE user_id = $1")
                    .bind(ada)
                    .fetch_optional(&db.admin)
                    .await
                    .unwrap();
            ran
        };
        let refresh = "/api/v1/matches/refresh";
        assert_eq!(
            titles(&post(&state, &cookie, refresh).await),
            ["Data Scientist"]
        );
        let ran = runs().await;

        // A role published a moment later: the run just made stands, and is not made again.
        posting(&db, "Data Scientist, Growth", "Mistplay", json!({})).await;
        assert_eq!(
            titles(&post(&state, &cookie, refresh).await),
            ["Data Scientist"]
        );
        assert_eq!(runs().await, ran);
        // A role that closes leaves the list at once all the same.
        sqlx::query("UPDATE jobs SET closed_at = now() WHERE id = $1")
            .bind(first)
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(titles(&post(&state, &cookie, refresh).await).is_empty());
        // New answers are worked out at once: the role published since is found.
        sqlx::query("UPDATE profiles SET version = version + 1 WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(
            titles(&post(&state, &cookie, refresh).await),
            ["Data Scientist, Growth"]
        );
        assert_ne!(runs().await, ran);
        // And once the time is over, a visit works them out again.
        posting(&db, "Data Scientist, Risk", "Faire", json!({})).await;
        sqlx::query(
            "UPDATE match_runs SET ran_at = now() - interval '6 minutes' WHERE user_id = $1",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        assert_eq!(titles(&post(&state, &cookie, refresh).await).len(), 2);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_person_waiting_is_not_kept_for_a_slow_model_and_the_worker_asks_it_later() {
        /// A model that answers well, after a while.
        struct Slow(String);
        impl ai::ModelProvider for Slow {
            fn name(&self) -> &str {
                "slow"
            }
            fn complete<'a>(
                &'a self,
                _: ai::Model,
                _: &'a str,
                _: &'a [ai::Part],
                _: u32,
            ) -> ai::BoxFuture<'a, Result<ai::Reply, ai::ProviderError>> {
                Box::pin(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                    Ok(ai::Reply {
                        text: self.0.clone(),
                        input_tokens: 10,
                        output_tokens: 10,
                    })
                })
            }
        }
        let db = TestDb::migrated().await;
        let (cookie, ada) = signed_up(&AppState::new(db.pool.clone()), "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        let job = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let answer = json!({ "matches": [{ "job": job, "reason": "Your churn models fit their retention work." }] });
        let gateway = ai::Gateway::new(
            vec![std::sync::Arc::new(Slow(answer.to_string()))
                as std::sync::Arc<dyn ai::ModelProvider>],
            crate::ai_ledger::DbLedger::new(db.pool.clone()),
            crate::DEFAULT_CEILINGS,
        );
        let mut state = AppState::with_gateway(db.pool.clone(), gateway);
        state.model_patience = std::time::Duration::from_millis(50);

        // The person gets their match at once, with a reason written from the facts.
        let started = std::time::Instant::now();
        let shown = post(&state, &cookie, "/api/v1/matches/refresh").await;
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
        let reason = shown["matches"][0]["reason"].as_str().unwrap().to_owned();
        assert!(!reason.contains("churn"), "{reason}");
        // The worker, which nobody waits for, gets the model's own reason.
        assert!(run_for(&state, ada).await.unwrap().ran);
        let kept: (String, bool) = sqlx::query_as(
            "SELECT reason, by_model FROM matches WHERE user_id = $1 AND job_id = $2",
        )
        .bind(ada)
        .bind(job)
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(
            kept,
            (
                "Your churn models fit their retention work.".to_owned(),
                true
            )
        );
        db.drop_schema().await;
    }
}
