//! The ten questions (M1-03, spec 3.2 and 3.3): `GET /api/v1/profile`,
//! `PUT /api/v1/profile/answers/{step}` and `GET /api/v1/profile/pay-bands`. What a valid
//! answer is lives in `profile::questions`; this module stores it. Everything runs on behalf
//! of the signed-in user (`db::as_user`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use profile::questions::{self, Answer, Context, Experience};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// One row of `profiles`; every answer is empty until given.
#[derive(Debug, Default, Clone, sqlx::FromRow)]
pub struct Profile {
    pub search_stage: Option<String>,
    pub work_status: Option<String>,
    pub requires_fee_waiver: bool,
    pub role_ids: Vec<String>,
    pub role_waitlist: Option<String>,
    pub experience: Option<String>,
    pub location_mode: Option<String>,
    pub city_id: Option<String>,
    pub employer_kind: Option<String>,
    pub target_companies: Vec<String>,
    pub pay_floor: Option<i32>,
    pub agent_mode: Option<String>,
    pub weekly_applications: Option<i16>,
    pub cv_later: bool,
    pub completed: bool,
    pub version: i32,
    pub reminders: bool,
}

impl Profile {
    /// The first question without an answer; 11 once the profile is complete.
    pub fn next_step(&self) -> u8 {
        let answered = [
            self.search_stage.is_some(),
            self.work_status.is_some(),
            !self.role_ids.is_empty(),
            self.experience.is_some(),
            self.location_mode.is_some(),
            self.employer_kind.is_some(),
            self.pay_floor.is_some(),
            self.agent_mode.is_some(),
            self.weekly_applications.is_some(),
            self.completed,
        ];
        answered
            .iter()
            .position(|done| !done)
            .map_or(questions::TOTAL + 1, |at| at as u8 + 1)
    }

    /// The answers as the API gives them (`GET /api/v1/profile`).
    pub fn json(&self) -> Value {
        json!({
            "search_stage": self.search_stage,
            "work_status": self.work_status,
            "requires_fee_waiver": self.requires_fee_waiver,
            "roles": self.role_ids,
            "waitlist": self.role_waitlist,
            "family": profile::taxonomy::family_of(&self.role_ids),
            "experience": self.experience,
            "location_mode": self.location_mode,
            "city": self.city_id,
            "employer_kind": self.employer_kind,
            "companies": self.target_companies,
            "pay_floor": self.pay_floor,
            "agent_mode": self.agent_mode,
            "weekly_applications": self.weekly_applications,
            "cv_later": self.cv_later,
            "complete": self.completed,
            "reminders": self.reminders,
        })
    }
}

/// The user's profile, or an empty one if they have not answered anything yet.
pub async fn load(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
) -> Result<Profile, sqlx::Error> {
    let found: Option<Profile> = sqlx::query_as(
        "SELECT search_stage, work_status, requires_fee_waiver, role_ids, role_waitlist,
                experience, location_mode, city_id, employer_kind, target_companies, pay_floor,
                agent_mode, weekly_applications, cv_later, completed_at IS NOT NULL AS completed,
                version, reminders
         FROM profiles WHERE user_id = $1",
    )
    .bind(user)
    .fetch_optional(&mut **transaction)
    .await?;
    // No row yet: nothing answered, and reminders on, as the column's default.
    Ok(found.unwrap_or(Profile {
        reminders: true,
        ..Profile::default()
    }))
}

fn answer_json(profile: &Profile) -> Json<Value> {
    Json(json!({ "profile": profile.json(), "next_step": profile.next_step() }))
}

/// `GET /api/v1/profile`.
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let profile = load(&mut transaction, user.id).await.map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(answer_json(&profile))
}

/// `PUT /api/v1/profile/answers/{step}`: stores one answer and answers with the whole
/// profile. A question after the first unanswered one is refused: later questions depend on
/// earlier ones (6 on 3, 7 on 3, 4 and 5).
pub async fn answer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(step): Path<u8>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let before = load(&mut transaction, user.id).await.map_err(database)?;
    if !(1..=questions::TOTAL).contains(&step) {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "unknown_question",
            "There are ten questions.",
        ));
    }
    if step > before.next_step() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "answer_earlier_first",
            "Answer the earlier questions first.",
        ));
    }
    let context = Context {
        roles: &before.role_ids,
    };
    let answer = questions::parse(step, &body, &context).map_err(|problem| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            problem.code,
            &problem.message,
        )
    })?;
    sqlx::query("INSERT INTO profiles (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    store(&mut transaction, user.id, &before, answer)
        .await
        .map_err(database)?;
    let after = load(&mut transaction, user.id).await.map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(answer_json(&after))
}

async fn store(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
    before: &Profile,
    answer: Answer,
) -> Result<(), sqlx::Error> {
    let query = match answer {
        Answer::SearchStage(value) => {
            sqlx::query("UPDATE profiles SET search_stage = $2, version = version + 1 WHERE user_id = $1")
            .bind(user)
                .bind(value.as_str())
        }
        Answer::WorkStatus(value) => {
            sqlx::query("UPDATE profiles SET work_status = $2, version = version + 1 WHERE user_id = $1")
            .bind(user)
                .bind(value.as_str())
        }
        Answer::Roles { roles, waitlist } => {
            // Question 6's options belong to a family: a new family clears that answer.
            let family_changed = profile::taxonomy::family_of(&roles)
                != profile::taxonomy::family_of(&before.role_ids);
            sqlx::query(
                "UPDATE profiles SET role_ids = $2, role_waitlist = $3,
                    employer_kind = CASE WHEN $4 THEN NULL ELSE employer_kind END,
                    version = version + 1
                 WHERE user_id = $1",
            )
            .bind(user)
            .bind(roles)
            .bind(waitlist)
            .bind(family_changed)
        }
        Answer::Experience(value) => {
            sqlx::query("UPDATE profiles SET experience = $2, version = version + 1 WHERE user_id = $1")
            .bind(user)
                .bind(value.as_str())
        }
        Answer::Location { mode, city } => sqlx::query(
            "UPDATE profiles SET location_mode = $2, city_id = $3, version = version + 1 WHERE user_id = $1",
        )
            .bind(user)
        .bind(mode.as_str())
        .bind(city),
        Answer::Employer { kind, companies } => sqlx::query(
            "UPDATE profiles SET employer_kind = $2, target_companies = $3, version = version + 1
             WHERE user_id = $1",
        )
            .bind(user)
        .bind(kind.as_str())
        .bind(companies),
        Answer::Pay { floor } => {
            sqlx::query("UPDATE profiles SET pay_floor = $2, version = version + 1 WHERE user_id = $1")
            .bind(user)
                .bind(i32::try_from(floor).unwrap_or(i32::MAX))
        }
        Answer::AgentMode(value) => {
            sqlx::query("UPDATE profiles SET agent_mode = $2, version = version + 1 WHERE user_id = $1")
            .bind(user)
                .bind(value.as_str())
        }
        Answer::Weekly(value) => sqlx::query(
            "UPDATE profiles SET weekly_applications = $2, version = version + 1 WHERE user_id = $1",
        )
            .bind(user)
        .bind(value),
        Answer::CvLater => sqlx::query(
            "UPDATE profiles SET cv_later = true, completed_at = coalesce(completed_at, now()),
                version = version + 1
             WHERE user_id = $1",
        )
            .bind(user),
    };
    query.execute(&mut **transaction).await.map(|_| ())
}

/// `GET /api/v1/profile/pay-bands`: the three floors of question 7, for this person's roles,
/// city and experience (spec 3.2).
pub async fn pay_bands(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let profile = load(&mut transaction, user.id).await.map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let experience = profile.experience.as_deref().and_then(Experience::parse);
    let (Some(family), Some(experience)) =
        (profile::taxonomy::family_of(&profile.role_ids), experience)
    else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "answer_earlier_first",
            "Answer the earlier questions first.",
        ));
    };
    let observed = crate::jobs_index::pay_midpoints(&state.pool, &profile)
        .await
        .map_err(database)?;
    let bands = profile::pay::bands(family, experience, &observed);
    Ok(Json(
        json!({ "bands": bands, "from_postings": observed.len() >= profile::pay::MIN_OBSERVED }),
    ))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};
    use serde_json::json;

    use super::*;
    use crate::db::tests::TestDb;
    use crate::test_support::{body_json, send};

    fn app(state: AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state))
    }

    /// Signs a new user up and answers with their session cookie.
    async fn signed_up(state: &AppState, email: &str) -> String {
        let body =
            json!({ "email": email, "password": "a long enough password", "age_confirmed": true });
        let request = Request::post("/api/v1/auth/sign-up")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = send(app(state.clone()), request).await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let set = response.headers()[header::SET_COOKIE].to_str().unwrap();
        set.split(';').next().unwrap().to_owned()
    }

    async fn put(state: &AppState, cookie: &str, step: u8, body: Value) -> (StatusCode, Value) {
        let request = Request::put(format!("/api/v1/profile/answers/{step}"))
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookie)
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = send(app(state.clone()), request).await;
        (response.status(), body_json(response).await)
    }

    async fn get(state: &AppState, cookie: Option<&str>, path: &str) -> (StatusCode, Value) {
        let mut request = Request::get(path);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let response = send(app(state.clone()), request.body(Body::empty()).unwrap()).await;
        (response.status(), body_json(response).await)
    }

    #[tokio::test]
    async fn the_ten_answers_are_stored_in_order_and_complete_the_profile() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let ada = signed_up(&state, "ada@example.ca").await;

        let (status, empty) = get(&state, Some(&ada), "/api/v1/profile").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(empty["next_step"], 1);
        assert_eq!(empty["profile"]["complete"], false);
        assert_eq!(
            get(&state, None, "/api/v1/profile").await.0,
            StatusCode::UNAUTHORIZED
        );

        // Skipping ahead is refused: later questions depend on earlier ones.
        let (status, body) = put(&state, &ada, 3, json!({"roles": ["data-scientist"]})).await;
        assert_eq!(
            (status, body["error"]["code"].as_str()),
            (StatusCode::CONFLICT, Some("answer_earlier_first"))
        );
        let (status, _) = get(&state, Some(&ada), "/api/v1/profile/pay-bands").await;
        assert_eq!(status, StatusCode::CONFLICT);

        let answers = [
            json!({"value": "now"}),
            json!({"value": "work_permit"}),
            json!({"roles": ["data-scientist", "machine-learning-engineer"]}),
            json!({"value": "mid"}),
            json!({"mode": "both", "city": "toronto-on"}),
            json!({"kind": "startup", "companies": ["Shopify", " shopify "]}),
            json!({"floor": 125000}),
            json!({"value": "copilot"}),
            json!({"value": 15}),
        ];
        let mut last = Value::Null;
        for (at, answer) in answers.into_iter().enumerate() {
            let step = at as u8 + 1;
            if step == 7 {
                let (status, bands) = get(&state, Some(&ada), "/api/v1/profile/pay-bands").await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(
                    bands,
                    json!({"bands": [100000, 125000, 150000], "from_postings": false})
                );
            }
            let (status, body) = put(&state, &ada, step, answer).await;
            assert_eq!(status, StatusCode::OK, "step {step}: {body}");
            assert_eq!(body["next_step"], step + 1);
            last = body;
        }
        let profile = &last["profile"];
        assert_eq!(profile["requires_fee_waiver"], true);
        assert_eq!(profile["family"], "tech");
        assert_eq!(profile["companies"], json!(["Shopify"]));
        assert_eq!(profile["city"], "toronto-on");
        assert_eq!(profile["complete"], false);

        let (status, body) = put(&state, &ada, 10, json!({"value": "later"})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["next_step"], 11);
        assert_eq!(body["profile"]["complete"], true);
        assert_eq!(body["profile"]["cv_later"], true);

        // An earlier answer can still be changed; the version rises with every change.
        let (version,): (i32,) = sqlx::query_as("SELECT version FROM profiles")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        let (status, body) = put(&state, &ada, 2, json!({"value": "citizen_pr"})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["profile"]["requires_fee_waiver"], false);
        let (after,): (i32,) = sqlx::query_as("SELECT version FROM profiles")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(after, version + 1);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn bad_answers_are_refused_and_a_new_family_clears_the_employer_answer() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let ada = signed_up(&state, "ada@example.ca").await;
        for (step, answer) in [
            (1, json!({"value": "now"})),
            (2, json!({"value": "citizen_pr"})),
        ] {
            assert_eq!(put(&state, &ada, step, answer).await.0, StatusCode::OK);
        }
        for (step, answer, code) in [
            (3, json!({"roles": ["astronaut"]}), "unknown_role"),
            (
                3,
                json!({"roles": ["accountant"], "admin": true}),
                "invalid_answer",
            ),
            (11, json!({"value": "x"}), "unknown_question"),
        ] {
            let (status, body) = put(&state, &ada, step, answer).await;
            assert!(status.is_client_error(), "{step}: {status}");
            assert_eq!(body["error"]["code"], code);
        }
        // A field outside the beta: the note is kept and the question stays open.
        let (status, body) =
            put(&state, &ada, 3, json!({"roles": [], "waitlist": "Nursing"})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            (
                body["next_step"].clone(),
                body["profile"]["waitlist"].clone()
            ),
            (json!(3), json!("Nursing"))
        );

        for (step, answer) in [
            (3, json!({"roles": ["accountant"]})),
            (4, json!({"value": "early"})),
            (5, json!({"mode": "remote"})),
            (6, json!({"kind": "accounting_firm"})),
        ] {
            assert_eq!(put(&state, &ada, step, answer).await.0, StatusCode::OK);
        }
        let (_, bands) = get(&state, Some(&ada), "/api/v1/profile/pay-bands").await;
        assert_eq!(bands["bands"], json!([55000, 65000, 75000]));
        // Same family: the employer answer stays. Another family: it is cleared.
        let (_, body) = put(&state, &ada, 3, json!({"roles": ["financial-analyst"]})).await;
        assert_eq!(body["profile"]["employer_kind"], "accounting_firm");
        let (_, body) = put(&state, &ada, 3, json!({"roles": ["software-engineer"]})).await;
        assert_eq!(body["profile"]["employer_kind"], Value::Null);
        assert_eq!(body["next_step"], 6);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn one_user_never_sees_another_users_answers() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let ada = signed_up(&state, "ada@example.ca").await;
        let grace = signed_up(&state, "grace@example.ca").await;
        assert_eq!(
            put(&state, &ada, 1, json!({"value": "later"})).await.0,
            StatusCode::OK
        );
        let (_, theirs) = get(&state, Some(&grace), "/api/v1/profile").await;
        assert_eq!(theirs["profile"]["search_stage"], Value::Null);
        assert_eq!(theirs["next_step"], 1);
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM profiles")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(rows, 1);
        db.drop_schema().await;
    }
}
