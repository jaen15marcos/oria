//! Tailored CVs, part 1 (spec 3.7; step 34 of `docs/ROADMAP.md`): the record and the
//! request. `POST /api/v1/matches/{id}/prepare` asks for a CV written for one of the
//! person's matches; `GET /api/v1/matches/{id}/prepared` says how far it is. One exists per
//! person, role and version of the profile, so asking twice gives the same one and new
//! answers or a new CV make a new one.
//!
//! The model steps that write it (step 35) and the screen that shows it (step 36) are not
//! built yet. Until they are, the whole feature is behind the flag `tailoring`, which is
//! off: both routes answer 404, as if they did not exist.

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
pub const FLAG: &str = "tailoring";

fn switched_on(state: &AppState, user: Uuid) -> Result<(), ApiError> {
    if state.flags.current().is_enabled(FLAG, Some(user)) {
        Ok(())
    } else {
        Err(ApiError::not_found())
    }
}

type Row = (Uuid, String, Option<String>, i32, String);

/// The newest tailored CV of this person for this role, with whether it was written for
/// the profile as it is now.
async fn newest(
    transaction: &mut Transaction<'static, Postgres>,
    user: Uuid,
    job: Uuid,
) -> Result<Option<Value>, sqlx::Error> {
    let row: Option<(Row, i32)> = sqlx::query_as(
        "SELECT (t.id, t.status, t.problem, t.profile_version,
                 to_char(t.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')),
                p.version
         FROM tailored_cvs t JOIN profiles p ON p.user_id = t.user_id
         WHERE t.user_id = $1 AND t.job_id = $2
         ORDER BY t.profile_version DESC LIMIT 1",
    )
    .bind(user)
    .bind(job)
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(
        row.map(|((id, status, problem, version, created_at), now)| {
            json!({
                "prepared": {
                    "id": id, "status": status, "problem": problem,
                    // False once the answers or the CV changed after it was asked for.
                    "current": version == now, "created_at": created_at,
                }
            })
        }),
    )
}

/// `POST /api/v1/matches/{id}/prepare`: asks for a CV tailored to one of the person's
/// matches. 202 with the new record, or 200 with the one already there for this version of
/// the profile. 404 for a role that is not among their open matches (or was turned down),
/// 409 `cv_needed` before a CV has been read: a tailored CV is written from it.
pub async fn prepare(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(job): Path<Uuid>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    switched_on(&state, user.id)?;
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let version: Option<i32> = sqlx::query_scalar(
        "SELECT p.version FROM matches m
         JOIN profiles p ON p.user_id = m.user_id JOIN jobs j ON j.id = m.job_id
         WHERE m.user_id = $1 AND m.job_id = $2 AND m.reason IS NOT NULL
           AND m.dismissed_at IS NULL AND j.closed_at IS NULL",
    )
    .bind(user.id)
    .bind(job)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    let Some(version) = version else {
        return Err(ApiError::not_found());
    };
    let has_cv: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM documents WHERE user_id = $1 AND status = 'done')",
    )
    .bind(user.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if !has_cv {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "cv_needed",
            "Add your CV first: a tailored CV is written from what is in it.",
        ));
    }
    let created = sqlx::query(
        "INSERT INTO tailored_cvs (user_id, job_id, profile_version) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, job_id, profile_version) DO NOTHING",
    )
    .bind(user.id)
    .bind(job)
    .bind(version)
    .execute(&mut *transaction)
    .await
    .map_err(database)?
    .rows_affected()
        == 1;
    let body = newest(&mut transaction, user.id, job)
        .await
        .map_err(database)?
        .ok_or_else(ApiError::not_found)?;
    transaction.commit().await.map_err(database)?;
    let status = if created {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(body)))
}

/// `GET /api/v1/matches/{id}/prepared`: the newest tailored CV asked for this role and how
/// far it is; 404 when none was asked for.
pub async fn prepared(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(job): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    switched_on(&state, user.id)?;
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let body = newest(&mut transaction, user.id, job)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    body.map(Json).ok_or_else(ApiError::not_found)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, signed_up};
    use crate::test_support::{body_json, send};

    async fn call(state: &AppState, cookie: &str, method: &str, path: &str) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, cookie)
            .header(header::ORIGIN, "http://localhost")
            .header(header::HOST, "localhost")
            .body(Body::empty())
            .unwrap();
        let app = crate::with_middleware(crate::routes(state.clone()));
        let response = send(app, request).await;
        (response.status().as_u16(), body_json(response).await)
    }

    async fn switch_on(db: &TestDb, state: &AppState) {
        sqlx::query(
            "UPDATE feature_flags SET enabled = true, rollout_percent = 100 WHERE key = $1",
        )
        .bind(FLAG)
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(state.flags.refresh(&db.admin).await);
    }

    #[tokio::test]
    async fn a_tailored_cv_is_asked_for_once_per_role_and_version_of_the_profile() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        let job = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let prepare = format!("/api/v1/matches/{job}/prepare");
        let prepared = format!("/api/v1/matches/{job}/prepared");

        // Behind its flag, which the migration leaves off: the routes are not there.
        assert_eq!(call(&state, &cookie, "POST", &prepare).await.0, 404);
        assert_eq!(call(&state, &cookie, "GET", &prepared).await.0, 404);
        switch_on(&db, &state).await;

        // Not a match of theirs yet: nothing to prepare.
        assert_eq!(call(&state, &cookie, "POST", &prepare).await.0, 404);

        // A match, but no CV has been read: a tailored CV is written from one.
        sqlx::query(
            "INSERT INTO profiles (user_id, role_ids, completed_at) VALUES ($1, '{data-scientist}', now())",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO matches (user_id, job_id, profile_version, rank, reason) VALUES ($1, $2, 1, 0, 'Fits.')",
        )
        .bind(ada)
        .bind(job)
        .execute(&db.admin)
        .await
        .unwrap();
        let (status, answer) = call(&state, &cookie, "POST", &prepare).await;
        assert_eq!(
            (status, answer["error"]["code"].as_str()),
            (409, Some("cv_needed"))
        );
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status, evidence)
             VALUES ($1, 'cv', 'pasted', 1, sha256('x'), 'x', 'done', '{}')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        assert_eq!(call(&state, &cookie, "GET", &prepared).await.0, 404);

        // Asked for: queued. Asked again: the same one.
        let (status, first) = call(&state, &cookie, "POST", &prepare).await;
        assert_eq!(status, 202, "{first}");
        assert_eq!(first["prepared"]["status"], "queued");
        assert_eq!(first["prepared"]["current"], true);
        let (status, again) = call(&state, &cookie, "POST", &prepare).await;
        assert_eq!(status, 200);
        assert_eq!(again["prepared"]["id"], first["prepared"]["id"]);
        assert_eq!(call(&state, &cookie, "GET", &prepared).await.1, first);

        // New answers: the one there is no longer current, and asking makes a new one.
        sqlx::query("UPDATE profiles SET version = version + 1 WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(
            call(&state, &cookie, "GET", &prepared).await.1["prepared"]["current"],
            false
        );
        let (status, newer) = call(&state, &cookie, "POST", &prepare).await;
        assert_eq!(status, 202);
        assert_ne!(newer["prepared"]["id"], first["prepared"]["id"]);
        assert_eq!(newer["prepared"]["current"], true);

        // Another person cannot ask for, or see, a CV for a role that is not their match.
        let (theirs, _) = signed_up(&state, "bob@example.ca").await;
        assert_eq!(call(&state, &theirs, "POST", &prepare).await.0, 404);
        assert_eq!(call(&state, &theirs, "GET", &prepared).await.0, 404);

        // A role turned down, or closed, is not prepared.
        sqlx::query("UPDATE matches SET dismissed_at = now() WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        sqlx::query("UPDATE profiles SET version = version + 1 WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(call(&state, &cookie, "POST", &prepare).await.0, 404);

        // Deleting the account takes the records with it.
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM tailored_cvs")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(rows, 2);
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM tailored_cvs")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(rows, 0);
        db.drop_schema().await;
    }
}
