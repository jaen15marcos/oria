//! Applications by stage, part 1 (spec 3.9; step 39 of `docs/ROADMAP.md`): the record.
//! `PUT /api/v1/applications/{id}` with `{"stage": …}` says where the person's application
//! for one of their matches stands; `GET /api/v1/applications` lists them, each with the
//! date of every change. The id is the role's, as in the matches.
//!
//! The stage is the person's own word. The product sends nothing, so nothing here says
//! that it did: "sent" means the person told us they sent it.
//!
//! The feature is behind the flag `applications`, on since migration 0022 (the owner asked
//! for it to be finished on 2026-12-11; the six stages are the suggested list of D-17 in
//! `docs/OPEN_DECISIONS.md`). Switched off, both routes answer 404, as if they did not exist.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// The feature flag everything here is behind.
pub const FLAG: &str = "applications";

/// The stages, in the order an application usually goes through them. The same list is in
/// the checks of migration 0021.
pub const STAGES: [&str; 6] = [
    "prepared",
    "sent",
    "replied",
    "interview",
    "offer",
    "closed",
];

/// The most changes of stage kept for one application. No real application comes near it;
/// without it a script could add rows for as long as it ran.
pub const MAX_CHANGES: i64 = 200;

fn switched_on(state: &AppState, user: Uuid) -> Result<(), ApiError> {
    if state.flags.current().is_enabled(FLAG, Some(user)) {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

/// The person's applications, the one changed last first, each with its history in order.
async fn listed(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
) -> Result<Value, sqlx::Error> {
    let applications: Value = sqlx::query_scalar(
        "SELECT coalesce(jsonb_agg(jsonb_build_object(
                    'id', a.job_id, 'title', j.title, 'employer', j.employer,
                    'stage', a.stage,
                    -- The posting has closed since: the application is still the person's.
                    'posting_open', j.closed_at IS NULL,
                    -- The lines of the CV the person sent, when it was one oria prepared.
                    'sent_cv', a.sent_cv,
                    'history', (SELECT jsonb_agg(jsonb_build_object('stage', e.stage, 'at',
                                    to_char(e.at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))
                                    ORDER BY e.at, e.id)
                                FROM application_events e WHERE e.application_id = a.id)
                ) ORDER BY a.updated_at DESC, a.id), '[]'::jsonb)
         FROM applications a JOIN jobs j ON j.id = a.job_id
         WHERE a.user_id = $1",
    )
    .bind(user)
    .fetch_one(&mut **transaction)
    .await?;
    Ok(json!({ "applications": applications }))
}

/// `GET /api/v1/applications`: the person's applications and where each stands.
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    switched_on(&state, user.id)?;
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let body = listed(&mut transaction, user.id).await.map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

/// Says the person's application for `job` stands at `stage`, keeping the change as a row of
/// its own; answers the application's id. The first time, the role has to be one of the
/// person's matches that they did not turn down (404 otherwise); saying the same stage twice
/// adds nothing.
pub(crate) async fn record(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
    job: Uuid,
    stage: &str,
) -> Result<Uuid, ApiError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM applications WHERE user_id = $1 AND job_id = $2)
             OR EXISTS (SELECT 1 FROM matches WHERE user_id = $1 AND job_id = $2
                        AND reason IS NOT NULL AND dismissed_at IS NULL)",
    )
    .bind(user)
    .bind(job)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)?;
    if !allowed {
        return Err(ApiError::not_found());
    }
    // The first time, the row is made. Several tabs at once: one insert makes it, the others
    // wait for that one and then do nothing, so there is one application whatever happens.
    let made: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO applications (user_id, job_id, stage) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, job_id) DO NOTHING RETURNING id",
    )
    .bind(user)
    .bind(job)
    .bind(stage)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database)?;
    let changed = match made {
        Some(id) => Some(id),
        None => {
            // It was there: locked, so two changes at once are kept one after the other.
            let (id, was): (Uuid, String) = sqlx::query_as(
                "SELECT id, stage FROM applications WHERE user_id = $1 AND job_id = $2 FOR UPDATE",
            )
            .bind(user)
            .bind(job)
            .fetch_one(&mut **transaction)
            .await
            .map_err(database)?;
            if was == stage {
                None
            } else {
                sqlx::query("UPDATE applications SET stage = $2 WHERE id = $1")
                    .bind(id)
                    .bind(stage)
                    .execute(&mut **transaction)
                    .await
                    .map_err(database)?;
                Some(id)
            }
        }
    };
    if let Some(application) = changed {
        let so_far: i64 =
            sqlx::query_scalar("SELECT count(*) FROM application_events WHERE application_id = $1")
                .bind(application)
                .fetch_one(&mut **transaction)
                .await
                .map_err(database)?;
        if so_far >= MAX_CHANGES {
            // Dropping the transaction undoes the change of stage made above.
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "too_many_changes",
                "This application has changed stage too many times for more to be kept.",
            ));
        }
        sqlx::query(
            // The moment the change is made, after any wait for the lock: `now()` would be
            // when the request began, and a tab that waited would sort before the change it
            // followed.
            "INSERT INTO application_events (application_id, user_id, stage, at)
             VALUES ($1, $2, $3, clock_timestamp())",
        )
        .bind(application)
        .bind(user)
        .bind(stage)
        .execute(&mut **transaction)
        .await
        .map_err(database)?;
    }
    sqlx::query_scalar("SELECT id FROM applications WHERE user_id = $1 AND job_id = $2")
        .bind(user)
        .bind(job)
        .fetch_one(&mut **transaction)
        .await
        .map_err(database)
}

/// `PUT /api/v1/applications/{id}` with `{"stage": "prepared" | "sent" | "replied" |
/// "interview" | "offer" | "closed"}`: says where the application for this role stands, and
/// answers the list. The first time, the role has to be one of the person's matches that
/// they did not turn down; after that it can be moved even when the posting has closed.
/// A change of stage is kept as a row of its own; saying the same stage twice adds nothing.
pub async fn set_stage(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(job): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    switched_on(&state, user.id)?;
    let stage = body["stage"]
        .as_str()
        .filter(|stage| STAGES.contains(stage))
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "unknown_stage",
                "Choose one of: prepared, sent, replied, interview, offer, closed.",
            )
        })?;
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    record(&mut transaction, user.id, job, stage).await?;
    let body = listed(&mut transaction, user.id).await.map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, signed_up};
    use crate::test_support::call;

    async fn matched(db: &TestDb, user: Uuid, job: Uuid) {
        sqlx::query(
            "INSERT INTO matches (user_id, job_id, profile_version, rank, reason) VALUES ($1, $2, 1, 0, 'Fits.')",
        )
        .bind(user)
        .bind(job)
        .execute(&db.admin)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_application_moves_through_fixed_stages_and_every_change_is_kept() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        let job = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let one = format!("/api/v1/applications/{job}");
        let all = "/api/v1/applications";
        let sent = Some(json!({ "stage": "sent" }));

        // Behind its flag: switched off, the routes are not there.
        sqlx::query("UPDATE feature_flags SET enabled = false WHERE key = $1")
            .bind(FLAG)
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(state.flags.refresh(&db.admin).await);
        assert_eq!(call(&state, &cookie, "GET", all, None).await.0, 404);
        // Nothing is on for them, and the session says so.
        let (_, me) = call(&state, &cookie, "GET", "/api/v1/me", None).await;
        assert_eq!(me["features"], json!([]));
        assert_eq!(
            call(&state, &cookie, "PUT", &one, sent.clone()).await.0,
            404
        );
        sqlx::query(
            "UPDATE feature_flags SET enabled = true, rollout_percent = 100 WHERE key = $1",
        )
        .bind(FLAG)
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(state.flags.refresh(&db.admin).await);

        let (_, me) = call(&state, &cookie, "GET", "/api/v1/me", None).await;
        assert_eq!(me["features"], json!(["applications"]));

        // Nothing yet; and a role that is not a match of theirs cannot be started.
        let (status, none) = call(&state, &cookie, "GET", all, None).await;
        assert_eq!((status, &none), (200, &json!({ "applications": [] })));
        assert_eq!(
            call(&state, &cookie, "PUT", &one, sent.clone()).await.0,
            404
        );
        sqlx::query(
            "INSERT INTO profiles (user_id, role_ids, completed_at) VALUES ($1, '{data-scientist}', now())",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        matched(&db, ada, job).await;

        // A stage outside the list is refused, and says which there are.
        let (status, refused) = call(
            &state,
            &cookie,
            "PUT",
            &one,
            Some(json!({ "stage": "hired" })),
        )
        .await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (422, Some("unknown_stage"))
        );
        assert_eq!(
            call(&state, &cookie, "PUT", &one, Some(json!({}))).await.0,
            422
        );

        // Sent; saying so again adds nothing; an interview is a second row of history.
        let (status, first) = call(&state, &cookie, "PUT", &one, sent.clone()).await;
        assert_eq!(status, 200, "{first}");
        let application = &first["applications"][0];
        assert_eq!(application["id"], json!(job));
        // The match says it was applied for, and where its posting came from.
        let (_, matches) = call(&state, &cookie, "GET", "/api/v1/matches", None).await;
        assert_eq!(matches["matches"][0]["applied"], true, "{matches}");
        assert_eq!(matches["matches"][0]["origin"], "careers");
        assert_eq!(application["title"], "Data Scientist");
        assert_eq!(application["employer"], "Wealthsimple");
        assert_eq!(application["stage"], "sent");
        assert_eq!(application["posting_open"], true);
        assert_eq!(application["history"].as_array().map(Vec::len), Some(1));
        let (_, again) = call(&state, &cookie, "PUT", &one, sent.clone()).await;
        assert_eq!(again, first);
        let interview = Some(json!({ "stage": "interview" }));
        let (_, moved) = call(&state, &cookie, "PUT", &one, interview).await;
        let stages: Vec<&str> = moved["applications"][0]["history"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|event| event["stage"].as_str())
            .collect();
        assert_eq!(stages, ["sent", "interview"]);
        assert_eq!(moved["applications"][0]["stage"], "interview");
        assert_eq!(call(&state, &cookie, "GET", all, None).await.1, moved);

        // The posting closes and the match is turned down: the application is still theirs
        // and can still be moved.
        sqlx::query("UPDATE jobs SET closed_at = now() WHERE id = $1")
            .bind(job)
            .execute(&db.admin)
            .await
            .unwrap();
        sqlx::query("UPDATE matches SET dismissed_at = now() WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        let offer = Some(json!({ "stage": "offer" }));
        let (status, last) = call(&state, &cookie, "PUT", &one, offer).await;
        assert_eq!(status, 200);
        assert_eq!(last["applications"][0]["stage"], "offer");
        assert_eq!(last["applications"][0]["posting_open"], false);

        // Another person sees none of it, and cannot start one for a role that is not
        // their match.
        let (theirs, _) = signed_up(&state, "bob@example.ca").await;
        assert_eq!(
            call(&state, &theirs, "GET", all, None).await.1,
            json!({ "applications": [] })
        );
        assert_eq!(call(&state, &theirs, "PUT", &one, sent).await.0, 404);

        // The export holds them.
        let (status, export) = call(&state, &cookie, "GET", "/api/v1/me/export", None).await;
        assert_eq!(status, 200);
        assert_eq!(export["applications"][0]["stage"], "offer");
        assert_eq!(
            export["applications"][0]["history"]
                .as_array()
                .map(Vec::len),
            Some(3)
        );
        // A script cannot add rows without end: past the limit a change is refused, and the
        // stage stays where it was.
        sqlx::query(
            "INSERT INTO application_events (application_id, user_id, stage)
             SELECT a.id, a.user_id, 'sent' FROM applications a, generate_series(1, $1)",
        )
        .bind(MAX_CHANGES)
        .execute(&db.admin)
        .await
        .unwrap();
        let closed = Some(json!({ "stage": "closed" }));
        let (status, refused) = call(&state, &cookie, "PUT", &one, closed).await;
        assert_eq!(
            (status, refused["error"]["code"].as_str()),
            (409, Some("too_many_changes"))
        );
        let (_, still) = call(&state, &cookie, "GET", all, None).await;
        assert_eq!(still["applications"][0]["stage"], "offer");

        // Deleting the account takes every row with it.
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        let rows: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM applications), (SELECT count(*) FROM application_events)",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(rows, (0, 0));
        db.drop_schema().await;
    }
}
