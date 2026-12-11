//! What needs the person today (spec 3.9; step 40 of `docs/ROADMAP.md`): a short list of what
//! waits on them, each with where to go. Worked out from their own rows when asked; nothing
//! is stored. A feature that is off for them adds nothing. Live updates by server-sent events
//! are not built: they need a stream crate the spec's dependency list does not have (D-42).

use axum::Json;
use axum::extract::State;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// An application sent and not moved for this long is asked about, once: for a week.
const QUIET_DAYS: (i32, i32) = (14, 21);

/// `GET /api/v1/today`: `{"items": [{"kind", "text", "href"}]}`, most pressing first.
pub async fn today(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let flags = state.flags.current();
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let mut items = Vec::new();

    // A CV added and waiting to be read is not a missing CV: only none at all, or one that
    // could not be read, asks for another.
    let has_cv: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM documents WHERE user_id = $1 AND kind = 'cv' AND status <> 'failed')",
    )
    .bind(user.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if !has_cv {
        items.push(json!({
            "kind": "cv_needed",
            "text": "Add your CV. Your matches come with reasons from it, and every CV oria prepares is written from it.",
            "href": "/cv",
        }));
    }

    if flags.is_enabled(crate::tailoring::FLAG, Some(user.id)) {
        let written: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT t.job_id, j.title, j.employer FROM tailored_cvs t
             JOIN jobs j ON j.id = t.job_id JOIN profiles p ON p.user_id = t.user_id
             WHERE t.user_id = $1 AND t.status = 'ready' AND t.approved_at IS NULL
               AND t.profile_version = p.version AND j.closed_at IS NULL
             ORDER BY t.updated_at DESC LIMIT 5",
        )
        .bind(user.id)
        .fetch_all(&mut *transaction)
        .await
        .map_err(database)?;
        items.extend(written.into_iter().map(|(job, title, employer)| {
            json!({
                "kind": "approve",
                "text": format!("Your CV for {title} at {employer} is written. Check it and approve it."),
                "href": format!("/matches/{job}/cv"),
            })
        }));
    }

    if flags.is_enabled("applications", Some(user.id)) {
        let quiet: Vec<(String, String)> = sqlx::query_as(
            "SELECT j.title, j.employer FROM applications a JOIN jobs j ON j.id = a.job_id
             WHERE a.user_id = $1 AND a.stage = 'sent'
               AND a.updated_at <= now() - make_interval(days => $2)
               AND a.updated_at > now() - make_interval(days => $3)
             ORDER BY a.updated_at LIMIT 5",
        )
        .bind(user.id)
        .bind(QUIET_DAYS.0)
        .bind(QUIET_DAYS.1)
        .fetch_all(&mut *transaction)
        .await
        .map_err(database)?;
        items.extend(quiet.into_iter().map(|(title, employer)| {
            json!({
                "kind": "follow_up",
                "text": format!("No word on {title} at {employer} for two weeks. Has anything changed?"),
                "href": "/applications",
            })
        }));
    }

    let to_look_at: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM matches m JOIN jobs j ON j.id = m.job_id
         WHERE m.user_id = $1 AND m.current AND m.reason IS NOT NULL
           AND m.saved_at IS NULL AND m.dismissed_at IS NULL AND j.closed_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM applications a WHERE a.user_id = m.user_id AND a.job_id = m.job_id)",
    )
    .bind(user.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if to_look_at > 0 {
        items.push(json!({
            "kind": "look",
            "text": if to_look_at == 1 { "1 role to look at".to_owned() } else { format!("{to_look_at} roles to look at") },
            "href": "/",
        }));
    }
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "items": items })))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, ready, signed_up};
    use crate::test_support::{body_json, send};

    async fn items(state: &AppState, cookie: &str) -> Vec<Value> {
        let request = Request::get("/api/v1/today")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        let response = send(
            crate::with_middleware(crate::routes(state.clone())),
            request,
        )
        .await;
        assert_eq!(response.status(), 200);
        body_json(response).await["items"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn kinds(items: &[Value]) -> Vec<&str> {
        items
            .iter()
            .map(|item| item["kind"].as_str().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn today_lists_what_waits_on_the_person_and_only_theirs() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        // No CV read: that comes first.
        sqlx::query("DELETE FROM documents WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(kinds(&items(&state, &cookie).await), ["cv_needed"]);
        // One that could not be read still asks for a CV; one waiting to be read does not.
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status)
             VALUES ($1, 'cv', 'pasted', 1, sha256('w'), 'w', 'failed')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        assert_eq!(kinds(&items(&state, &cookie).await), ["cv_needed"]);
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status)
             VALUES ($1, 'cv', 'pasted', 1, sha256('q'), 'q', 'queued')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(items(&state, &cookie).await.is_empty());
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status, evidence)
             VALUES ($1, 'cv', 'pasted', 1, sha256('x'), 'x', 'done', '{}')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(items(&state, &cookie).await.is_empty());

        // Two matches waiting for a look; one kept, then one applied to.
        let first = posting(&db, "Data Analyst", "Shopify", json!({})).await;
        let second = posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        for job in [first, second] {
            sqlx::query(
                "INSERT INTO matches (user_id, job_id, profile_version, rank, reason)
                 SELECT $1, $2, version, 0, 'Fits.' FROM profiles WHERE user_id = $1",
            )
            .bind(ada)
            .bind(job)
            .execute(&db.admin)
            .await
            .unwrap();
        }
        assert_eq!(
            items(&state, &cookie).await[0]["text"],
            "2 roles to look at"
        );
        sqlx::query("UPDATE matches SET saved_at = now() WHERE job_id = $1")
            .bind(first)
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(items(&state, &cookie).await[0]["text"], "1 role to look at");

        // Applied two weeks ago with no word since: asked about, for a week, then not again.
        assert!(state.flags.refresh(&db.admin).await);
        sqlx::query(
            "INSERT INTO applications (user_id, job_id, stage, updated_at)
             VALUES ($1, $2, 'sent', now() - interval '15 days')",
        )
        .bind(ada)
        .bind(second)
        .execute(&db.admin)
        .await
        .unwrap();
        let now = items(&state, &cookie).await;
        assert_eq!(kinds(&now), ["follow_up"]);
        assert_eq!(
            now[0]["text"],
            "No word on Data Scientist at Wealthsimple for two weeks. Has anything changed?"
        );
        sqlx::query("UPDATE applications SET updated_at = now() - interval '22 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(items(&state, &cookie).await.is_empty());

        // A tailored CV written and not yet approved, once tailored CVs are on for them.
        sqlx::query(
            "INSERT INTO tailored_cvs (user_id, job_id, profile_version, status, content)
             SELECT $1, $2, version, 'ready', '{\"sections\": []}' FROM profiles WHERE user_id = $1",
        )
        .bind(ada)
        .bind(first)
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(items(&state, &cookie).await.is_empty());
        sqlx::query(
            "UPDATE feature_flags SET enabled = true, rollout_percent = 100 WHERE key = 'tailoring'",
        )
        .execute(&db.admin)
        .await
        .unwrap();
        assert!(state.flags.refresh(&db.admin).await);
        let now = items(&state, &cookie).await;
        assert_eq!(kinds(&now), ["approve"]);
        assert_eq!(now[0]["href"], format!("/matches/{first}/cv"));
        sqlx::query("UPDATE tailored_cvs SET approved_at = now()")
            .execute(&db.admin)
            .await
            .unwrap();
        assert!(items(&state, &cookie).await.is_empty());

        // Someone else sees none of it.
        let (theirs, _) = signed_up(&state, "bob@example.ca").await;
        assert_eq!(kinds(&items(&state, &theirs).await), ["cv_needed"]);
        db.drop_schema().await;
    }
}
