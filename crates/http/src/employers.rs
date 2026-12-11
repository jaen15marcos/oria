//! Employers: a company's profile, the people who act for it, and the roles it posts here
//! (the owner's request of 2026-12-11; the rules are in the `employer` crate).
//!
//! A person acts for a company through a membership. A new one is 'pending' until oria's
//! operator verifies it (`app companies verify <slug> <email>`); a pending member sees and
//! writes only the drafts they wrote themselves, and nothing is shown to candidates until the
//! membership is verified. Someone claiming a company others already act for sees none of
//! its roles before then. A published
//! posting is a row of `jobs` on a board of source `employer`, so matching reaches
//! candidates the way it does for any role, and a match says "posted on oria" rather than
//! "from the careers site".
//!
//! Every handler checks the membership itself and then works in the system's scope, because
//! publishing writes tables no person owns (`companies`, `job_boards`, `jobs`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use employer::posting::{Posting, Workplace, cautions};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// The most companies one person may ask to act for: a real recruiter has one or two.
const MAX_COMPANIES: i64 = 3;
/// The most postings one company may hold, drafts and closed ones included.
const MAX_POSTINGS: i64 = 200;
/// A count of candidates below this is not said: a small number can point at a person.
const SMALLEST_REACH: i64 = 10;

fn refused(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, code, &message.into())
}

type Tx = Transaction<'static, Postgres>;
/// A posting with its company, as `public_job` reads it.
type PublicRow = (
    Uuid,
    Uuid,
    String,
    Value,
    String,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
);

/// The person's membership of a company: `(role, status)`. A stranger and a refused member
/// get 404, as if the company's hiring side did not exist.
async fn member(
    transaction: &mut Tx,
    company: Uuid,
    user: Uuid,
) -> Result<(String, String), ApiError> {
    sqlx::query_as(
        "SELECT role, status FROM company_members
         WHERE company_id = $1 AND user_id = $2 AND status <> 'refused'",
    )
    .bind(company)
    .bind(user)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database)?
    .ok_or_else(ApiError::not_found)
}

const TODAY: &str = "SELECT to_char(now() AT TIME ZONE 'America/Toronto', 'YYYY-MM-DD')";

async fn today(transaction: &mut Tx) -> Result<String, ApiError> {
    sqlx::query_scalar(TODAY)
        .fetch_one(&mut **transaction)
        .await
        .map_err(database)
}

/// Everything the person manages: their companies, each with its postings and how they do.
async fn everything(transaction: &mut Tx, user: Uuid) -> Result<Value, ApiError> {
    let companies: Value = sqlx::query_scalar(
        "SELECT coalesce(jsonb_agg(jsonb_build_object(
            'id', c.id, 'name', c.name, 'slug', c.slug, 'website', c.website,
            'description', c.description, 'role', m.role, 'status', m.status,
            'verified', c.verified_at IS NOT NULL AND m.status = 'verified',
            'postings', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'id', p.id, 'title', p.title, 'status', p.status, 'plan', p.plan, 'views', p.views,
                -- People who said they applied: the product sends nothing, so this is their word.
                'applications', (SELECT count(*) FROM applications a WHERE a.job_id = p.job_id),
                'published_on', to_char(p.published_at AT TIME ZONE 'UTC', 'YYYY-MM-DD'),
                'closes_on', to_char(p.closes_on, 'YYYY-MM-DD')
              ) ORDER BY p.updated_at DESC, p.id), '[]'::jsonb)
              FROM employer_postings p WHERE p.company_id = c.id
                -- Until verified, a member sees only the drafts they wrote.
                AND (m.status = 'verified' OR (p.status = 'draft' AND p.created_by = m.user_id)))
          ) ORDER BY c.name, c.id), '[]'::jsonb)
         FROM company_members m JOIN companies c ON c.id = m.company_id
         WHERE m.user_id = $1 AND m.status <> 'refused'",
    )
    .bind(user)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)?;
    Ok(json!({ "companies": companies }))
}

/// `GET /api/v1/employer`: the person's companies and postings; none is an empty list.
pub async fn overview(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let body = everything(&mut transaction, user.id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

fn text<'a>(body: &'a Value, field: &str) -> &'a str {
    body[field].as_str().unwrap_or("").trim()
}

/// `POST /api/v1/employer/companies` with `name`, and optionally `website` and
/// `description`: asks to act for a company. One that oria already knows by that name is
/// claimed; otherwise it is created. Either way the membership waits to be verified.
pub async fn create_company(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let (name, website, description) = (
        text(&body, "name"),
        text(&body, "website"),
        text(&body, "description"),
    );
    if !(2..=120).contains(&name.chars().count()) {
        return Err(refused("invalid_company", "Give the company's name."));
    }
    if !website.is_empty()
        && (!website.starts_with("https://")
            || website.len() > 200
            || website.contains(char::is_whitespace))
    {
        return Err(refused(
            "invalid_company",
            "Give the website as a link starting with https://.",
        ));
    }
    if description.chars().count() > 2000 {
        return Err(refused(
            "invalid_company",
            "Keep the description under 2,000 characters.",
        ));
    }
    let slug = crate::companies::slug(name);
    if slug.is_empty() {
        return Err(refused(
            "invalid_company",
            "Give the company's name in letters or numbers.",
        ));
    }
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    // Counted under the person's own lock, so ten requests at once cannot all pass.
    db::one_at_a_time(&mut transaction, db::OneAtATime::Companies, user.id)
        .await
        .map_err(database)?;
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM company_members WHERE user_id = $1")
        .bind(user.id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database)?;
    if held >= MAX_COMPANIES {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "too_many_companies",
            "You already act for three companies. Write to us if you need more.",
        ));
    }
    // A company oria already knows keeps its row and what is known about it: claimed, not
    // copied. Two people naming a new one at once both end up with the one row: the second
    // insert waits for the first and then does nothing.
    let created: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO companies (name, slug, website, description) VALUES ($1, $2, nullif($3, ''), nullif($4, ''))
         ON CONFLICT (slug) DO NOTHING RETURNING id",
    )
    .bind(name)
    .bind(&slug)
    .bind(website)
    .bind(description)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    let company = match created {
        Some(id) => id,
        None => sqlx::query_scalar("SELECT id FROM companies WHERE slug = $1")
            .bind(&slug)
            .fetch_one(&mut *transaction)
            .await
            .map_err(database)?,
    };
    sqlx::query(
        "INSERT INTO company_members (company_id, user_id) VALUES ($1, $2)
         ON CONFLICT (company_id, user_id) DO NOTHING",
    )
    .bind(company)
    .bind(user.id)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    let body = everything(&mut transaction, user.id).await?;
    transaction.commit().await.map_err(database)?;
    Ok((StatusCode::CREATED, Json(body)))
}

/// `PUT /api/v1/employer/companies/{id}` with `website` and `description`: what a verified
/// member says about the company. Its name is not changed here: it is what was verified.
pub async fn update_company(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(company): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let (website, description) = (text(&body, "website"), text(&body, "description"));
    if !website.is_empty()
        && (!website.starts_with("https://")
            || website.len() > 200
            || website.contains(char::is_whitespace))
    {
        return Err(refused(
            "invalid_company",
            "Give the website as a link starting with https://.",
        ));
    }
    if description.chars().count() > 2000 {
        return Err(refused(
            "invalid_company",
            "Keep the description under 2,000 characters.",
        ));
    }
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (_, status) = member(&mut transaction, company, user.id).await?;
    if status != "verified" {
        return Err(unverified());
    }
    sqlx::query(
        "UPDATE companies SET website = nullif($2, ''), description = nullif($3, '') WHERE id = $1",
    )
    .bind(company)
    .bind(website)
    .bind(description)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    let body = everything(&mut transaction, user.id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

fn unverified() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "company_unverified",
        "We check every company before its roles are shown. Yours is being checked: you can keep writing drafts.",
    )
}

/// A posting sent by the employer, read strictly: an unknown field is refused, not ignored.
fn read(body: Value) -> Result<Posting, ApiError> {
    let posting: Posting = serde_json::from_value(body).map_err(|error| {
        let said = error.to_string();
        let unknown = said.contains("unknown field");
        refused(
            if unknown { "unknown_field" } else { "invalid_posting" },
            if unknown {
                "A posting is aimed by the kind of role, the level and the place. Nothing else about a person can be used."
            } else {
                "Part of the posting is not what it should be: check the numbers and the choices."
            },
        )
    })?;
    match posting.oversized() {
        Some(found) => Err(refused(
            "too_long",
            format!("{}: {}", found.field, found.message),
        )),
        None => Ok(posting),
    }
}

/// One posting as its editor needs it: what was written, what is missing, what to reword.
async fn one(transaction: &mut Tx, id: Uuid) -> Result<Value, ApiError> {
    let (company, status, plan, details, views, applications, job): (
        Uuid,
        String,
        String,
        Value,
        i32,
        i64,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT p.company_id, p.status, p.plan, p.details, p.views,
                    (SELECT count(*) FROM applications a WHERE a.job_id = p.job_id), p.job_id
             FROM employer_postings p WHERE p.id = $1",
    )
    .bind(id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)?;
    let posting: Posting = serde_json::from_value(details.clone()).unwrap_or_default();
    let today = today(transaction).await?;
    Ok(json!({ "posting": {
        "id": id, "company_id": company, "status": status, "plan": plan, "details": details,
        "views": views, "applications": applications, "job_id": job,
        "problems": posting.problems(&today), "cautions": cautions(&posting),
    }}))
}

/// The posting's company, after checking that the person may manage it: a verified member
/// manages every posting of the company; a pending one only the drafts they wrote, and for
/// them any other posting is not there (404).
async fn managed(
    transaction: &mut Tx,
    posting: Uuid,
    user: Uuid,
) -> Result<(Uuid, String), ApiError> {
    let (company, draft_of_theirs): (Uuid, bool) = sqlx::query_as(
        "SELECT company_id, status = 'draft' AND created_by IS NOT DISTINCT FROM $2
         FROM employer_postings WHERE id = $1 FOR UPDATE",
    )
    .bind(posting)
    .bind(user)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database)?
    .ok_or_else(ApiError::not_found)?;
    let (_, status) = member(transaction, company, user).await?;
    if status != "verified" && !draft_of_theirs {
        return Err(ApiError::not_found());
    }
    Ok((company, status))
}

/// Room for one more posting in the company, counted under its lock: members writing or
/// copying at once cannot pass the limit together.
async fn room_for_one(transaction: &mut Tx, company: Uuid) -> Result<(), ApiError> {
    db::one_at_a_time(transaction, db::OneAtATime::Postings, company)
        .await
        .map_err(database)?;
    let held: i64 =
        sqlx::query_scalar("SELECT count(*) FROM employer_postings WHERE company_id = $1")
            .bind(company)
            .fetch_one(&mut **transaction)
            .await
            .map_err(database)?;
    if held >= MAX_POSTINGS {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "too_many_postings",
            "This company has 200 postings. Remove some before adding more.",
        ));
    }
    Ok(())
}

/// `POST /api/v1/employer/companies/{id}/postings`: a new draft from the posting sent.
pub async fn create_posting(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(company): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let posting = read(body)?;
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    member(&mut transaction, company, user.id).await?;
    room_for_one(&mut transaction, company).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO employer_postings (company_id, created_by, title, details) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(company)
    .bind(user.id)
    .bind(posting.title.trim())
    .bind(json!(posting))
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    let body = one(&mut transaction, id).await?;
    transaction.commit().await.map_err(database)?;
    Ok((StatusCode::CREATED, Json(body)))
}

/// `GET /api/v1/employer/postings/{id}`: the posting, for its editor.
pub async fn show_posting(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    managed(&mut transaction, id, user.id).await?;
    let body = one(&mut transaction, id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

/// Writes the posting to the job board, or brings its row up to date, and answers its id.
async fn publish(
    transaction: &mut Tx,
    company: Uuid,
    id: Uuid,
    posting: &Posting,
    renew: bool,
) -> Result<Uuid, ApiError> {
    let (name, slug): (String, String) =
        sqlx::query_as("SELECT name, slug FROM companies WHERE id = $1")
            .bind(company)
            .fetch_one(&mut **transaction)
            .await
            .map_err(database)?;
    let board: Uuid = sqlx::query_scalar(
        "INSERT INTO job_boards (source, board, employer, company_id) VALUES ('employer', $1, $2, $3)
         ON CONFLICT (source, board) DO UPDATE SET employer = EXCLUDED.employer, active = true RETURNING id",
    )
    .bind(&slug)
    .bind(&name)
    .bind(company)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)?;
    let job: Uuid = sqlx::query_scalar(
        "SELECT coalesce(job_id, uuidv7()) FROM employer_postings WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)?;
    let remote = posting.workplace == Workplace::Remote;
    let location = if remote && posting.location.trim().is_empty() {
        "Remote, Canada".to_owned()
    } else {
        posting.location.trim().to_owned()
    };
    let mut cities: Vec<String> = profile::taxonomy::cities_in(&location)
        .iter()
        .map(|city| city.id.clone())
        .collect();
    for city in &posting.audience.cities {
        if !cities.contains(city) {
            cities.push(city.clone());
        }
    }
    // One level chosen is the role's level; several, or none, leave it to the title.
    let level = match posting.audience.levels.as_slice() {
        [only] => Some(only.as_str()),
        _ => matching::seniority(&posting.title).map(|level| level.as_str()),
    };
    // The board's pay is in Canadian dollars: a range in another currency is in the text only.
    let canadian = posting.currency == employer::posting::Currency::Cad;
    let pay = |amount: Option<u32>| {
        amount
            .filter(|_| canadian)
            .and_then(|amount| i32::try_from(amount).ok())
    };
    sqlx::query(
        "INSERT INTO jobs (id, board_id, external_id, employer, title, location, remote, city_ids, role_ids,
                           seniority, url, posted_at, pay_min, pay_max, description, raw, dedupe_key, employer_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, '/jobs/' || $1::text, now(), $11, $12, $13, $14,
                 'employer:' || $3, $15)
         ON CONFLICT (id) DO UPDATE SET
           title = EXCLUDED.title, location = EXCLUDED.location, remote = EXCLUDED.remote,
           city_ids = EXCLUDED.city_ids, role_ids = EXCLUDED.role_ids, seniority = EXCLUDED.seniority,
           pay_min = EXCLUDED.pay_min, pay_max = EXCLUDED.pay_max, description = EXCLUDED.description,
           raw = EXCLUDED.raw, employer = EXCLUDED.employer, last_seen_at = now(), closed_at = NULL,
           posted_at = CASE WHEN $16 THEN now() ELSE jobs.posted_at END",
    )
    .bind(job)
    .bind(board)
    .bind(id.to_string())
    .bind(&name)
    .bind(posting.title.trim())
    .bind(&location)
    .bind(remote)
    .bind(&cities)
    .bind(&posting.audience.roles)
    .bind(level)
    .bind(pay(posting.pay_min))
    .bind(pay(posting.pay_max))
    .bind(posting.description())
    .bind(json!(posting))
    .bind(jobs::employer_key(&name))
    .bind(renew)
    .execute(&mut **transaction)
    .await
    .map_err(database)?;
    Ok(job)
}

/// `PUT /api/v1/employer/postings/{id}`: keeps the posting as sent. A draft may be half
/// written; one that is published must stay complete, and candidates see the change at once.
pub async fn update_posting(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let posting = read(body)?;
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (company, _) = managed(&mut transaction, id, user.id).await?;
    let status: String = sqlx::query_scalar("SELECT status FROM employer_postings WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database)?;
    if status == "published" {
        let today = today(&mut transaction).await?;
        if let Some(first) = posting.problems(&today).first() {
            return Err(refused(
                "incomplete",
                format!(
                    "This role is published, so it has to stay complete. {}",
                    first.message
                ),
            ));
        }
        publish(&mut transaction, company, id, &posting, false).await?;
    }
    sqlx::query(
        "UPDATE employer_postings SET title = $2, details = $3, closes_on = $4::date WHERE id = $1",
    )
    .bind(id)
    .bind(posting.title.trim())
    .bind(json!(posting))
    .bind(
        posting
            .deadline
            .as_deref()
            .filter(|_| status == "published"),
    )
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    let body = one(&mut transaction, id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

/// `POST /api/v1/employer/postings/{id}/status` with `{"status": "published" | "paused" |
/// "closed"}`: publishes (or renews) a complete posting of a verified company, pauses a
/// published one, or closes any. Pausing and closing take the role off the board at once.
pub async fn set_status(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let to = body["status"].as_str().unwrap_or("");
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (company, membership) = managed(&mut transaction, id, user.id).await?;
    // Publishing, pausing and closing are for verified members only.
    if membership != "verified" {
        return Err(unverified());
    }
    let (was, details): (String, Value) =
        sqlx::query_as("SELECT status, details FROM employer_postings WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(database)?;
    match (was.as_str(), to) {
        (_, "published") => {
            let verified: bool =
                sqlx::query_scalar("SELECT verified_at IS NOT NULL FROM companies WHERE id = $1")
                    .bind(company)
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(database)?;
            if membership != "verified" || !verified {
                return Err(unverified());
            }
            let posting: Posting = serde_json::from_value(details).unwrap_or_default();
            let today = today(&mut transaction).await?;
            if let Some(first) = posting.problems(&today).first() {
                return Err(refused("incomplete", first.message.clone()));
            }
            // Publishing a closed role again is a renewal: it is dated today.
            let job = publish(&mut transaction, company, id, &posting, was == "closed").await?;
            sqlx::query(
                "UPDATE employer_postings SET status = 'published', job_id = $2, closes_on = $3::date,
                        published_at = CASE WHEN status = 'closed' THEN now() ELSE coalesce(published_at, now()) END
                 WHERE id = $1",
            )
            .bind(id)
            .bind(job)
            .bind(&posting.deadline)
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
        }
        ("published", "paused") | (_, "closed") => {
            sqlx::query("UPDATE jobs SET closed_at = now() WHERE id = (SELECT job_id FROM employer_postings WHERE id = $1) AND closed_at IS NULL")
                .bind(id)
                .execute(&mut *transaction)
                .await
                .map_err(database)?;
            sqlx::query("UPDATE employer_postings SET status = $2 WHERE id = $1")
                .bind(id)
                .bind(to)
                .execute(&mut *transaction)
                .await
                .map_err(database)?;
        }
        _ => {
            return Err(refused(
                "unknown_status",
                "A posting can be published, paused while it is published, or closed.",
            ));
        }
    }
    let body = one(&mut transaction, id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

/// `POST /api/v1/employer/postings/{id}/duplicate`: a new draft with the same words.
pub async fn duplicate(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (company, _) = managed(&mut transaction, id, user.id).await?;
    room_for_one(&mut transaction, company).await?;
    let copy: Uuid = sqlx::query_scalar(
        "INSERT INTO employer_postings (company_id, created_by, title, details)
         SELECT company_id, $2, title, details FROM employer_postings WHERE id = $1 RETURNING id",
    )
    .bind(id)
    .bind(user.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    let body = one(&mut transaction, copy).await?;
    transaction.commit().await.map_err(database)?;
    Ok((StatusCode::CREATED, Json(body)))
}

/// `GET /api/v1/employer/postings/{id}/reach`: about how many candidates the posting is
/// aimed at, from their own answers: the kind of role, the level, the place. A count, never
/// a person; below ten it is not said, because a small number can point at someone. Work
/// status and everything else about a candidate play no part.
pub async fn reach(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    managed(&mut transaction, id, user.id).await?;
    let details: Value = sqlx::query_scalar("SELECT details FROM employer_postings WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database)?;
    let posting: Posting = serde_json::from_value(details).unwrap_or_default();
    let levels: Vec<&str> = posting
        .audience
        .levels
        .iter()
        .map(|level| level.as_str())
        .collect();
    let anywhere = posting.workplace == Workplace::Remote;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM profiles
         WHERE completed_at IS NOT NULL AND role_ids && $1
           AND (cardinality($2::text[]) = 0 OR experience = ANY($2))
           AND ($3 OR cardinality($4::text[]) = 0 OR city_id = ANY($4))",
    )
    .bind(&posting.audience.roles)
    .bind(&levels)
    .bind(anywhere)
    .bind(&posting.audience.cities)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let reach = if count < SMALLEST_REACH {
        json!({ "candidates": null, "says": "Fewer than 10 candidates so far" })
    } else {
        let about = count / 10 * 10;
        json!({ "candidates": about, "says": format!("About {about} candidates") })
    };
    Ok(Json(
        json!({ "reach": reach, "by": ["kind of role", "level of experience", "place"] }),
    ))
}

/// `GET /api/v1/jobs/{id}`: a role an employer posted here, as candidates see it. A member
/// of the company can also see it before it is published (the preview), and a view by a
/// member is not counted.
pub async fn public_job(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let found: Option<PublicRow> = sqlx::query_as(
        "SELECT p.id, p.company_id, p.status, p.details, c.name, c.description, c.website,
                c.verified_at IS NOT NULL, to_char(p.published_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')
         FROM employer_postings p JOIN companies c ON c.id = p.company_id
         WHERE p.job_id = $1 OR p.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    let Some((
        posting,
        _company,
        status,
        details,
        name,
        description,
        website,
        verified,
        published_on,
    )) = found
    else {
        return Err(ApiError::not_found());
    };
    // Seen as its manager only by those who may manage it (a verified member, or a pending one
    // for their own draft); anyone else sees what every candidate sees.
    let manages = managed(&mut transaction, posting, user.id).await.is_ok();
    if status != "published" && !manages {
        return Err(ApiError::not_found());
    }
    if !manages {
        sqlx::query("UPDATE employer_postings SET views = views + 1 WHERE id = $1")
            .bind(posting)
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
    }
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "job": {
        "status": status, "details": details, "published_on": published_on,
        "company": { "name": name, "description": description, "website": website, "verified": verified },
    }})))
}

/// Closes the published postings that cannot stay open: those whose last day to apply has
/// passed, and those of a company nobody verified acts for any more (the last such person
/// deleted their account). Answers how many. The worker calls it on every round.
pub async fn close_expired(pool: &sqlx::PgPool) -> Result<u64, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    sqlx::query(
        "UPDATE jobs SET closed_at = now() WHERE closed_at IS NULL AND id IN (
           SELECT job_id FROM employer_postings WHERE status = 'published' AND (
             closes_on < (now() AT TIME ZONE 'America/Toronto')::date
             OR NOT EXISTS (SELECT 1 FROM company_members m
                            WHERE m.company_id = employer_postings.company_id AND m.status = 'verified')))",
    )
    .execute(&mut *transaction)
    .await?;
    let closed = sqlx::query(
        "UPDATE employer_postings SET status = 'closed' WHERE status = 'published' AND (
           closes_on < (now() AT TIME ZONE 'America/Toronto')::date
           OR NOT EXISTS (SELECT 1 FROM company_members m
                          WHERE m.company_id = employer_postings.company_id AND m.status = 'verified'))",
    )
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    transaction.commit().await?;
    Ok(closed)
}

/// What the operator decides about a person's claim to act for a company
/// (`app companies verify|refuse <slug> <email>`). Answers whether there was such a claim.
/// Refusing takes the company's roles off the board if nobody verified is left.
pub async fn decide(
    pool: &sqlx::PgPool,
    slug: &str,
    email: &str,
    verified: bool,
) -> Result<bool, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let company: Option<Uuid> = sqlx::query_scalar(
        "UPDATE company_members m SET status = $3 FROM companies c, users u
         WHERE c.id = m.company_id AND u.id = m.user_id AND c.slug = $1 AND lower(u.email) = lower($2)
         RETURNING c.id",
    )
    .bind(slug)
    .bind(email)
    .bind(if verified { "verified" } else { "refused" })
    .fetch_optional(&mut *transaction)
    .await?;
    let Some(company) = company else {
        return Ok(false);
    };
    if verified {
        sqlx::query(
            "UPDATE companies SET verified_at = coalesce(verified_at, now()) WHERE id = $1",
        )
        .bind(company)
        .execute(&mut *transaction)
        .await?;
    } else {
        // Nobody verified is left to answer for what the company posted.
        sqlx::query(
            "UPDATE jobs SET closed_at = now() WHERE closed_at IS NULL
               AND id IN (SELECT job_id FROM employer_postings WHERE company_id = $1)
               AND NOT EXISTS (SELECT 1 FROM company_members WHERE company_id = $1 AND status = 'verified')",
        )
        .bind(company)
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "UPDATE employer_postings SET status = 'closed' WHERE company_id = $1 AND status IN ('published', 'paused')
               AND NOT EXISTS (SELECT 1 FROM company_members WHERE company_id = $1 AND status = 'verified')",
        )
        .bind(company)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{ready, signed_up};
    use crate::test_support::{body_json, send};

    async fn call(
        state: &AppState,
        cookie: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::ORIGIN, "http://localhost")
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let app = crate::with_middleware(crate::routes(state.clone()));
        let response = send(app, request).await;
        (response.status().as_u16(), body_json(response).await)
    }

    type JobRow = (
        String,
        String,
        String,
        Vec<String>,
        Option<String>,
        Vec<String>,
        Option<i32>,
        bool,
    );

    fn complete() -> Value {
        json!({
            "title": "Data Scientist",
            "employment_type": "full_time",
            "workplace": "hybrid",
            "location": "Toronto, ON",
            "vacancies": 2,
            "overview": "You will build the churn and pricing models our retention team acts on, with two other scientists.",
            "responsibilities": ["Build and ship churn models"],
            "required": ["Three years of Python and SQL"],
            "pay_min": 110000, "pay_max": 135000, "currency": "CAD",
            "apply_by": "link", "apply_to": "https://northwind.example/careers/data-scientist",
            "questions": ["Are you legally entitled to work in Canada?"],
            "audience": { "roles": ["data-scientist"], "levels": ["mid"], "cities": ["toronto-on"] }
        })
    }

    #[tokio::test]
    async fn an_employer_posts_a_role_only_for_a_verified_company_and_only_its_members_manage_it() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, _) = signed_up(&state, "ada@northwind.example").await;
        let (bob, _) = signed_up(&state, "bob@example.ca").await;
        let (cat, cat_id) = signed_up(&state, "cat@example.ca").await;
        ready(&db, cat_id, "citizen_pr").await;

        // Nobody manages anything yet.
        let (status, none) = call(&state, &ada, "GET", "/api/v1/employer", None).await;
        assert_eq!((status, &none), (200, &json!({ "companies": [] })));
        for bad in [
            json!({ "name": "N" }),
            json!({ "name": "Northwind", "website": "northwind.example" }),
            json!({ "name": "!!!" }),
            json!({ "name": "Northwind", "description": "d".repeat(2001) }),
        ] {
            let (status, refused) = call(
                &state,
                &ada,
                "POST",
                "/api/v1/employer/companies",
                Some(bad),
            )
            .await;
            assert_eq!(
                (status, refused["error"]["code"].as_str()),
                (422, Some("invalid_company"))
            );
        }

        // A company asked for is pending: drafts can be written, nothing can be published.
        let asked = json!({ "name": "Northwind Traders", "website": "https://northwind.example", "description": "We trade." });
        let (status, made) = call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(asked.clone()),
        )
        .await;
        assert_eq!(status, 201, "{made}");
        let company = made["companies"][0]["id"].as_str().unwrap().to_owned();
        assert_eq!(made["companies"][0]["slug"], "northwind-traders");
        assert_eq!(made["companies"][0]["status"], "pending");
        assert_eq!(made["companies"][0]["verified"], false);
        // Asked for again: the same company, not a second one.
        call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(asked),
        )
        .await;
        let rows: i64 =
            sqlx::query_scalar("SELECT count(*) FROM companies WHERE slug = 'northwind-traders'")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(rows, 1);

        // A half-written draft is kept, and says what it still needs.
        let postings = format!("/api/v1/employer/companies/{company}/postings");
        let (status, draft) = call(
            &state,
            &ada,
            "POST",
            &postings,
            Some(json!({ "title": "Data Scientist" })),
        )
        .await;
        assert_eq!(status, 201, "{draft}");
        let id = draft["posting"]["id"].as_str().unwrap().to_owned();
        assert_eq!(draft["posting"]["status"], "draft");
        assert!(draft["posting"]["problems"].as_array().unwrap().len() >= 5);
        let one = format!("/api/v1/employer/postings/{id}");
        let status_of = format!("{one}/status");
        let to = |status: &str| Some(json!({ "status": status }));

        // Something about a person that is not their work cannot be sent, under any name.
        for field in ["age", "gender", "work_status", "citizenship"] {
            let mut aimed = complete();
            aimed["audience"][field] = json!("x");
            let (status, refused) = call(&state, &ada, "PUT", &one, Some(aimed)).await;
            assert_eq!(
                (status, refused["error"]["code"].as_str()),
                (422, Some("unknown_field")),
                "{field}"
            );
        }
        let (status, refused) = call(
            &state,
            &ada,
            "PUT",
            &one,
            Some(json!({ "vacancies": "many" })),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("invalid_posting"))
        );
        let (status, refused) = call(
            &state,
            &ada,
            "PUT",
            &one,
            Some(json!({ "title": "t".repeat(121) })),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("too_long"))
        );

        // Complete, with one phrase the law treats as excluding: pointed out, not hidden.
        let mut worded = complete();
        worded["required"] = json!(["Three years of Python and SQL", "Canadian experience"]);
        let (status, kept) = call(&state, &ada, "PUT", &one, Some(worded)).await;
        assert_eq!(status, 200, "{kept}");
        assert_eq!(kept["posting"]["problems"], json!([]));
        assert_eq!(
            kept["posting"]["cautions"][0]["phrase"],
            "canadian experience"
        );
        let (_, kept) = call(&state, &ada, "PUT", &one, Some(complete())).await;
        assert_eq!(kept["posting"]["cautions"], json!([]));

        // Not verified yet: it cannot be published, and candidates cannot see it.
        let (status, refused) = call(&state, &ada, "POST", &status_of, to("published")).await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (403, Some("company_unverified"))
        );
        let (status, _) = call(
            &state,
            &ada,
            "PUT",
            &format!("/api/v1/employer/companies/{company}"),
            Some(json!({ "description": "x" })),
        )
        .await;
        assert_eq!(status, 403);
        assert_eq!(
            call(&state, &cat, "GET", &format!("/api/v1/jobs/{id}"), None)
                .await
                .0,
            404
        );
        // The member can preview it as candidates will see it.
        let (status, preview) =
            call(&state, &ada, "GET", &format!("/api/v1/jobs/{id}"), None).await;
        assert_eq!(status, 200);
        assert_eq!(preview["job"]["company"]["verified"], false);

        // The operator verifies the claim; a claim nobody made is said to be unknown.
        assert!(
            !decide(&db.pool, "northwind-traders", "bob@example.ca", true)
                .await
                .unwrap()
        );
        assert!(
            decide(&db.pool, "northwind-traders", "Ada@Northwind.example", true)
                .await
                .unwrap()
        );
        let (_, now) = call(&state, &ada, "GET", "/api/v1/employer", None).await;
        assert_eq!(now["companies"][0]["verified"], true);
        let (status, said) = call(&state, &ada, "PUT", &format!("/api/v1/employer/companies/{company}"),
            Some(json!({ "website": "https://northwind.example", "description": "We trade in data." }))).await;
        assert_eq!(status, 200);
        assert_eq!(said["companies"][0]["description"], "We trade in data.");

        // An incomplete one still cannot go out; the complete one does, onto the one board.
        let (_, half) = call(
            &state,
            &ada,
            "POST",
            &postings,
            Some(json!({ "title": "Analyst" })),
        )
        .await;
        let half = half["posting"]["id"].as_str().unwrap().to_owned();
        let (status, refused) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/employer/postings/{half}/status"),
            to("published"),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("incomplete"))
        );
        let (status, out) = call(&state, &ada, "POST", &status_of, to("published")).await;
        assert_eq!(status, 200, "{out}");
        assert_eq!(out["posting"]["status"], "published");
        let job = out["posting"]["job_id"].as_str().unwrap().to_owned();
        let (source, employer, url, roles, level, cities, pay, closed): JobRow =
            sqlx::query_as(
                "SELECT b.source, j.employer, j.url, j.role_ids, j.seniority, j.city_ids, j.pay_max, j.closed_at IS NOT NULL
                 FROM jobs j JOIN job_boards b ON b.id = j.board_id WHERE j.id = $1::uuid",
            )
            .bind(&job)
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(
            (source.as_str(), employer.as_str()),
            ("employer", "Northwind Traders")
        );
        assert_eq!(url, format!("/jobs/{job}"));
        assert_eq!(
            (roles, level.as_deref(), cities),
            (
                vec!["data-scientist".to_owned()],
                Some("mid"),
                vec!["toronto-on".to_owned()]
            )
        );
        assert_eq!((pay, closed), (Some(135_000), false));

        // A candidate it is matched to sees where it came from, opens it, and is counted once
        // per view; the member's own look is not counted.
        sqlx::query("INSERT INTO matches (user_id, job_id, profile_version, rank, reason) VALUES ($1, $2::uuid, 1, 0, 'Fits.')")
            .bind(cat_id).bind(&job).execute(&db.admin).await.unwrap();
        let (_, matches) = call(&state, &cat, "GET", "/api/v1/matches", None).await;
        assert_eq!(matches["matches"][0]["origin"], "employer", "{matches}");
        assert_eq!(matches["matches"][0]["url"], format!("/jobs/{job}"));
        let (status, seen) = call(&state, &cat, "GET", &format!("/api/v1/jobs/{job}"), None).await;
        assert_eq!(status, 200);
        assert_eq!(seen["job"]["details"]["title"], "Data Scientist");
        assert_eq!(
            seen["job"]["company"],
            json!({ "name": "Northwind Traders", "description": "We trade in data.", "website": "https://northwind.example", "verified": true })
        );
        call(&state, &ada, "GET", &format!("/api/v1/jobs/{job}"), None).await;
        call(
            &state,
            &cat,
            "PUT",
            &format!("/api/v1/applications/{job}"),
            Some(json!({ "stage": "sent" })),
        )
        .await;
        let (_, board) = call(&state, &ada, "GET", "/api/v1/employer", None).await;
        let listed = board["companies"][0]["postings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == json!(id))
            .unwrap()
            .clone();
        assert_eq!(
            (listed["views"].as_i64(), listed["status"].as_str()),
            (Some(1), Some("published"))
        );

        // Reach: a count from the candidates' own answers, never below ten, and blind to
        // work status: twelve more people who need sponsorship count like anyone.
        let (_, few) = call(&state, &ada, "GET", &format!("{one}/reach"), None).await;
        assert_eq!(
            few["reach"],
            json!({ "candidates": null, "says": "Fewer than 10 candidates so far" })
        );
        sqlx::query(
            "WITH people AS (INSERT INTO users (email, password_hash) SELECT 'p' || n || '@example.ca', 'x' FROM generate_series(1, 12) n RETURNING id)
             INSERT INTO profiles (user_id, work_status, role_ids, experience, location_mode, city_id, completed_at)
             SELECT id, 'needs_sponsorship', '{data-scientist}', 'mid', 'city', 'toronto-on', now() FROM people",
        )
        .execute(&db.admin).await.unwrap();
        let (_, more) = call(&state, &ada, "GET", &format!("{one}/reach"), None).await;
        assert_eq!(
            more["reach"],
            json!({ "candidates": 10, "says": "About 10 candidates" })
        );
        assert_eq!(
            more["by"],
            json!(["kind of role", "level of experience", "place"])
        );

        // A stranger manages none of it: every route answers as if it were not there.
        for (method, path, body) in [
            ("GET", one.clone(), None),
            ("PUT", one.clone(), Some(complete())),
            ("POST", status_of.clone(), to("closed")),
            ("POST", format!("{one}/duplicate"), None),
            ("GET", format!("{one}/reach"), None),
            ("POST", postings.clone(), Some(complete())),
            (
                "PUT",
                format!("/api/v1/employer/companies/{company}"),
                Some(json!({})),
            ),
        ] {
            assert_eq!(
                call(&state, &bob, method, &path, body).await.0,
                404,
                "{method} {path}"
            );
        }
        assert_eq!(
            call(&state, &bob, "GET", "/api/v1/employer", None).await.1,
            json!({ "companies": [] })
        );

        // Published, it has to stay complete; an edit reaches the board at once.
        let (status, refused) = call(
            &state,
            &ada,
            "PUT",
            &one,
            Some(json!({ "title": "Data Scientist" })),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("incomplete"))
        );
        let mut renamed = complete();
        renamed["title"] = json!("Senior Data Scientist");
        renamed["currency"] = json!("USD");
        call(&state, &ada, "PUT", &one, Some(renamed)).await;
        let (title, pay): (String, Option<i32>) =
            sqlx::query_as("SELECT title, pay_max FROM jobs WHERE id = $1::uuid")
                .bind(&job)
                .fetch_one(&db.admin)
                .await
                .unwrap();
        // Pay in another currency is not put on a board that counts in Canadian dollars.
        assert_eq!((title.as_str(), pay), ("Senior Data Scientist", None));

        // Paused: off the board at once. Published again: back. A state that is not one: refused.
        let open = "SELECT closed_at IS NULL FROM jobs WHERE id = $1::uuid";
        call(&state, &ada, "POST", &status_of, to("paused")).await;
        assert!(
            !sqlx::query_scalar::<_, bool>(open)
                .bind(&job)
                .fetch_one(&db.admin)
                .await
                .unwrap()
        );
        assert_eq!(
            call(&state, &cat, "GET", &format!("/api/v1/jobs/{job}"), None)
                .await
                .0,
            404
        );
        call(&state, &ada, "POST", &status_of, to("published")).await;
        assert!(
            sqlx::query_scalar::<_, bool>(open)
                .bind(&job)
                .fetch_one(&db.admin)
                .await
                .unwrap()
        );
        let (status, refused) = call(&state, &ada, "POST", &status_of, to("archived")).await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("unknown_status"))
        );
        let (status, _) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/employer/postings/{half}/status"),
            to("paused"),
        )
        .await;
        assert_eq!(status, 422);

        // A copy is a new draft; the last day to apply closes a role the day after it.
        let (status, copy) = call(&state, &ada, "POST", &format!("{one}/duplicate"), None).await;
        assert_eq!(
            (status, copy["posting"]["status"].as_str()),
            (201, Some("draft"))
        );
        assert_ne!(copy["posting"]["id"], json!(id));
        assert_eq!(close_expired(&db.pool).await.unwrap(), 0);
        sqlx::query(
            "UPDATE employer_postings SET closes_on = current_date - 2 WHERE id = $1::uuid",
        )
        .bind(&id)
        .execute(&db.admin)
        .await
        .unwrap();
        assert_eq!(close_expired(&db.pool).await.unwrap(), 1);
        assert!(
            !sqlx::query_scalar::<_, bool>(open)
                .bind(&job)
                .fetch_one(&db.admin)
                .await
                .unwrap()
        );
        let (_, closed) = call(&state, &ada, "GET", &one, None).await;
        assert_eq!(closed["posting"]["status"], "closed");
        // Renewed: open again and dated today.
        call(&state, &ada, "POST", &status_of, to("published")).await;
        let fresh: bool = sqlx::query_scalar("SELECT closed_at IS NULL AND posted_at > now() - interval '1 minute' FROM jobs WHERE id = $1::uuid")
            .bind(&job).fetch_one(&db.admin).await.unwrap();
        assert!(fresh);

        // The download says which companies the person acts for.
        let (_, export) = call(&state, &ada, "GET", "/api/v1/me/export", None).await;
        assert_eq!(
            export["companies_acted_for"][0]["company"],
            "Northwind Traders"
        );
        assert_eq!(export["companies_acted_for"][0]["status"], "verified");

        // At most three companies; and a claim refused takes the roles off the board and
        // the person out of the company.
        for name in ["Second Co", "Third Co"] {
            assert_eq!(
                call(
                    &state,
                    &ada,
                    "POST",
                    "/api/v1/employer/companies",
                    Some(json!({ "name": name }))
                )
                .await
                .0,
                201
            );
        }
        let (status, refused) = call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(json!({ "name": "Fourth Co" })),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (409, Some("too_many_companies"))
        );
        assert!(
            decide(
                &db.pool,
                "northwind-traders",
                "ada@northwind.example",
                false
            )
            .await
            .unwrap()
        );
        assert!(
            !sqlx::query_scalar::<_, bool>(open)
                .bind(&job)
                .fetch_one(&db.admin)
                .await
                .unwrap()
        );
        assert_eq!(call(&state, &ada, "GET", &one, None).await.0, 404);
        let (_, left) = call(&state, &ada, "GET", "/api/v1/employer", None).await;
        assert_eq!(left["companies"].as_array().map(Vec::len), Some(2));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_role_comes_off_the_board_when_nobody_verified_acts_for_its_company_any_more() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, ada_id) = signed_up(&state, "ada@northwind.example").await;
        let (_, made) = call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(json!({ "name": "Northwind Traders" })),
        )
        .await;
        let company = made["companies"][0]["id"].as_str().unwrap().to_owned();
        assert!(
            decide(&db.pool, "northwind-traders", "ada@northwind.example", true)
                .await
                .unwrap()
        );
        let (_, draft) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/employer/companies/{company}/postings"),
            Some(complete()),
        )
        .await;
        let id = draft["posting"]["id"].as_str().unwrap().to_owned();
        let (status, out) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/employer/postings/{id}/status"),
            Some(json!({ "status": "published" })),
        )
        .await;
        assert_eq!(status, 200, "{out}");
        // Someone verified acts for it: it stays.
        assert_eq!(close_expired(&db.pool).await.unwrap(), 0);

        // The only such person deletes their account: the posting is the company's and is
        // kept, but nobody answers for it, so it leaves the board on the worker's next round.
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(ada_id)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(close_expired(&db.pool).await.unwrap(), 1);
        let (status, open): (String, bool) = sqlx::query_as(
            "SELECT p.status, j.closed_at IS NULL FROM employer_postings p JOIN jobs j ON j.id = p.job_id WHERE p.id = $1::uuid",
        )
        .bind(&id)
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!((status.as_str(), open), ("closed", false));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn someone_claiming_a_known_company_sees_and_changes_only_their_own_drafts_until_verified()
     {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, _) = signed_up(&state, "ada@northwind.example").await;
        let (mallory, _) = signed_up(&state, "mallory@example.ca").await;
        let name = json!({ "name": "Northwind Traders" });
        let (status, made) = call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(name.clone()),
        )
        .await;
        assert_eq!(status, 201, "{made}");
        let company = made["companies"][0]["id"].as_str().unwrap().to_owned();
        assert!(
            decide(&db.pool, "northwind-traders", "ada@northwind.example", true)
                .await
                .unwrap()
        );
        let postings = format!("/api/v1/employer/companies/{company}/postings");
        let (_, live) = call(&state, &ada, "POST", &postings, Some(complete())).await;
        let live = live["posting"]["id"].as_str().unwrap().to_owned();
        let one = format!("/api/v1/employer/postings/{live}");
        let (status, _) = call(
            &state,
            &ada,
            "POST",
            &format!("{one}/status"),
            Some(json!({ "status": "published" })),
        )
        .await;
        assert_eq!(status, 200);

        // Mallory claims the same company: pending, and none of its roles are hers to see.
        let (status, claimed) = call(
            &state,
            &mallory,
            "POST",
            "/api/v1/employer/companies",
            Some(name),
        )
        .await;
        assert_eq!(status, 201, "{claimed}");
        assert_eq!(claimed["companies"][0]["status"], "pending");
        assert_eq!(claimed["companies"][0]["postings"], json!([]));
        let mut changed = complete();
        changed["title"] = json!("Send your SIN to mallory@example.ca");
        for (method, path, body) in [
            ("GET", one.clone(), None),
            ("PUT", one.clone(), Some(changed)),
            (
                "POST",
                format!("{one}/status"),
                Some(json!({ "status": "closed" })),
            ),
            (
                "POST",
                format!("{one}/status"),
                Some(json!({ "status": "paused" })),
            ),
            ("POST", format!("{one}/duplicate"), None),
            ("GET", format!("{one}/reach"), None),
        ] {
            let (status, _) = call(&state, &mallory, method, &path, body).await;
            assert_eq!(status, 404, "{method} {path}");
        }
        let (title, closed): (String, bool) = sqlx::query_as(
            "SELECT j.title, j.closed_at IS NOT NULL FROM jobs j
             JOIN employer_postings p ON p.job_id = j.id WHERE p.id = $1::uuid",
        )
        .bind(&live)
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!((title.as_str(), closed), ("Data Scientist", false));

        // Her own draft is hers to write, but not to publish or close until she is verified.
        let (status, draft) = call(&state, &mallory, "POST", &postings, Some(complete())).await;
        assert_eq!(status, 201, "{draft}");
        let mine = format!(
            "/api/v1/employer/postings/{}",
            draft["posting"]["id"].as_str().unwrap()
        );
        assert_eq!(
            call(&state, &mallory, "PUT", &mine, Some(complete()))
                .await
                .0,
            200
        );
        for to in ["published", "closed"] {
            let (status, answer) = call(
                &state,
                &mallory,
                "POST",
                &format!("{mine}/status"),
                Some(json!({ "status": to })),
            )
            .await;
            assert_eq!(
                (status, answer["error"]["code"].as_str()),
                (403, Some("company_unverified")),
                "{to}"
            );
        }
        let (_, seen) = call(&state, &mallory, "GET", "/api/v1/employer", None).await;
        assert_eq!(
            seen["companies"][0]["postings"].as_array().unwrap().len(),
            1
        );
        // Ada, verified, manages both.
        let (_, hers) = call(&state, &ada, "GET", "/api/v1/employer", None).await;
        assert_eq!(
            hers["companies"][0]["postings"].as_array().unwrap().len(),
            2
        );

        // A role's own page: Mallory sees only what any candidate sees, not Ada's draft and not
        // a role paused; Ada sees both.
        let (_, hidden) = call(
            &state,
            &ada,
            "POST",
            &postings,
            Some(json!({ "title": "Unannounced VP of Data" })),
        )
        .await;
        let hidden = format!("/api/v1/jobs/{}", hidden["posting"]["id"].as_str().unwrap());
        assert_eq!(call(&state, &mallory, "GET", &hidden, None).await.0, 404);
        assert_eq!(call(&state, &ada, "GET", &hidden, None).await.0, 200);
        let (_, paused) = call(
            &state,
            &ada,
            "POST",
            &format!("{one}/status"),
            Some(json!({ "status": "paused" })),
        )
        .await;
        let page = format!(
            "/api/v1/jobs/{}",
            paused["posting"]["job_id"].as_str().unwrap()
        );
        assert_eq!(call(&state, &mallory, "GET", &page, None).await.0, 404);
        assert_eq!(call(&state, &ada, "GET", &page, None).await.0, 200);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn copying_a_posting_counts_against_the_limit() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, _) = signed_up(&state, "ada@northwind.example").await;
        let (_, made) = call(
            &state,
            &ada,
            "POST",
            "/api/v1/employer/companies",
            Some(json!({ "name": "Northwind Traders" })),
        )
        .await;
        let company = made["companies"][0]["id"].as_str().unwrap().to_owned();
        let postings = format!("/api/v1/employer/companies/{company}/postings");
        let (_, first) = call(&state, &ada, "POST", &postings, Some(complete())).await;
        let first = first["posting"]["id"].as_str().unwrap().to_owned();
        sqlx::query(
            "INSERT INTO employer_postings (company_id, title, details)
             SELECT $1::uuid, 'Filler', '{}'::jsonb FROM generate_series(1, $2)",
        )
        .bind(&company)
        .bind(i32::try_from(MAX_POSTINGS).unwrap() - 2)
        .execute(&db.admin)
        .await
        .unwrap();
        let copy = format!("/api/v1/employer/postings/{first}/duplicate");
        assert_eq!(call(&state, &ada, "POST", &copy, None).await.0, 201);
        let (status, refused) = call(&state, &ada, "POST", &copy, None).await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (409, Some("too_many_postings"))
        );
        let held: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM employer_postings WHERE company_id = $1::uuid",
        )
        .bind(&company)
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(held, MAX_POSTINGS);
        db.drop_schema().await;
    }
}
