//! A person's own data (objective 30, spec 11): everything oria holds about them as one JSON
//! file. Deleting the account is `accounts::delete_account`.

use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

/// Every table that holds the person's rows, read under their row-level security. Never the
/// password hash or session tokens. Uploaded files are given as the text read from them.
const EXPORT: &str = "SELECT json_build_object(
    'exported_at', now(),
    'account', (SELECT json_build_object('email', email, 'role', role, 'created_at', created_at,
                'age_confirmed_at', age_confirmed_at, 'last_seen_at', last_seen_at,
                'channel', channel, 'heard_from', heard_from) FROM users WHERE id = $1),
    'profile', (SELECT to_jsonb(p) - 'user_id' FROM profiles p WHERE p.user_id = $1),
    'documents', coalesce((SELECT json_agg(json_build_object('filename', filename, 'source', source,
                'size_bytes', size_bytes, 'status', status, 'text', text, 'evidence', evidence,
                'created_at', created_at) ORDER BY created_at) FROM documents WHERE user_id = $1), '[]'),
    'evidence', coalesce((SELECT json_agg(to_jsonb(e) - 'user_id') FROM evidence_items e WHERE e.user_id = $1), '[]'),
    'matches', coalesce((SELECT json_agg(json_build_object('title', j.title, 'employer', j.employer, 'url', j.url,
                'reason', m.reason, 'created_at', m.created_at, 'saved_at', m.saved_at,
                'dismissed_at', m.dismissed_at) ORDER BY m.created_at)
                FROM matches m JOIN jobs j ON j.id = m.job_id WHERE m.user_id = $1), '[]'),
    'companies_acted_for', coalesce((SELECT json_agg(json_build_object('company', c.name, 'role', m.role,
                'status', m.status, 'since', m.created_at) ORDER BY m.created_at)
                FROM company_members m JOIN companies c ON c.id = m.company_id WHERE m.user_id = $1), '[]'),
    'postings_written', coalesce((SELECT json_agg(json_build_object('company', c.name, 'title', p.title,
                'status', p.status, 'created_at', p.created_at) ORDER BY p.created_at)
                FROM employer_postings p JOIN companies c ON c.id = p.company_id WHERE p.created_by = $1), '[]'),
    'company_invites', coalesce((SELECT json_agg(json_build_object('company', c.name, 'role', i.role,
                'made_by_you', i.created_by IS NOT DISTINCT FROM $1, 'created_at', i.created_at,
                'used_at', i.used_at) ORDER BY i.created_at)
                FROM company_invites i JOIN companies c ON c.id = i.company_id
                WHERE i.created_by = $1 OR i.used_by = $1), '[]'),
    'cv', (SELECT json_build_object('format', format, 'contact', contact, 'content', content,
                'updated_at', updated_at) FROM cvs WHERE user_id = $1),
    'tailored_cvs', coalesce((SELECT json_agg(json_build_object('title', j.title, 'employer', j.employer,
                'status', t.status, 'content', t.content, 'approved_at', t.approved_at,
                'created_at', t.created_at) ORDER BY t.created_at)
                FROM tailored_cvs t JOIN jobs j ON j.id = t.job_id WHERE t.user_id = $1), '[]'),
    'applications', coalesce((SELECT json_agg(json_build_object('title', j.title, 'employer', j.employer,
                'stage', a.stage, 'created_at', a.created_at, 'sent_cv', a.sent_cv,
                'history', (SELECT json_agg(json_build_object('stage', e.stage, 'at', e.at) ORDER BY e.at, e.id)
                            FROM application_events e WHERE e.application_id = a.id)) ORDER BY a.created_at)
                FROM applications a JOIN jobs j ON j.id = a.job_id WHERE a.user_id = $1), '[]'),
    'posting_reports', coalesce((SELECT json_agg(json_build_object('title', j.title, 'employer', j.employer,
                'reason', r.reason, 'details', r.details, 'at', r.updated_at) ORDER BY r.created_at)
                FROM posting_reports r JOIN jobs j ON j.id = r.job_id WHERE r.user_id = $1), '[]'),
    'emails', coalesce((SELECT json_agg(json_build_object('kind', kind, 'subject', subject, 'body', body,
                'status', status, 'created_at', created_at) ORDER BY created_at) FROM emails WHERE user_id = $1), '[]'),
    'model_calls', coalesce((SELECT json_agg(to_jsonb(c) - 'user_id') FROM model_calls c WHERE c.user_id = $1), '[]'),
    'model_spend', coalesce((SELECT json_agg(json_build_object('day', starts, 'cost_usd', cost_usd) ORDER BY starts)
                FROM model_spend WHERE user_id = $1), '[]'),
    'match_runs', coalesce((SELECT json_agg(json_build_object('profile_version', profile_version, 'ran_at', ran_at)
                ORDER BY ran_at) FROM match_runs WHERE user_id = $1), '[]'),
    'sessions', coalesce((SELECT json_agg(json_build_object('created_at', created_at, 'expires_at', expires_at)
                ORDER BY created_at) FROM sessions WHERE user_id = $1), '[]'),
    'feature_flags', coalesce((SELECT json_agg(json_build_object('key', f.key, 'enabled', u.enabled,
                'created_at', u.created_at) ORDER BY f.key)
                FROM feature_flag_users u JOIN feature_flags f ON f.id = u.flag_id WHERE u.user_id = $1), '[]')
)::text";

/// `GET /api/v1/me/export`: a download of everything held about the person.
pub async fn export(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    let body: String = sqlx::query_scalar(EXPORT)
        .bind(user.id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"oria-data.json\""),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};
    use serde_json::json;

    use super::EXPORT;
    use crate::AppState;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{ready, signed_up};
    use crate::test_support::{body_json, send};

    fn app(state: &AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state.clone()))
    }

    async fn export(state: &AppState, cookie: &str) -> axum::response::Response {
        let request = Request::get("/api/v1/me/export")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        send(app(state), request).await
    }

    async fn delete(state: &AppState, cookie: &str, typed: &str) -> axum::response::Response {
        let request = Request::delete("/api/v1/me")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "email": typed }).to_string()))
            .unwrap();
        send(app(state), request).await
    }

    #[tokio::test]
    async fn people_download_their_own_data_and_nobody_else_s() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, ada_id) = signed_up(&state, "ada@example.ca").await;
        let (_, grace_id) = signed_up(&state, "grace@example.ca").await;
        ready(&db, ada_id, "citizen_pr").await;
        ready(&db, grace_id, "citizen_pr").await;
        sqlx::query(
            "INSERT INTO match_runs (user_id, profile_version, jobs_key) VALUES ($1, 1, 'k')",
        )
        .bind(ada_id)
        .execute(&db.admin)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO feature_flag_users (flag_id, user_id, enabled)
             SELECT id, $1, true FROM feature_flags WHERE key = 'tailoring'",
        )
        .bind(ada_id)
        .execute(&db.admin)
        .await
        .unwrap();

        let response = export(&state, &ada).await;
        assert_eq!(response.status(), 200);
        assert!(
            response.headers()[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .contains("oria-data.json")
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let data = body_json(response).await;
        assert_eq!(data["account"]["email"], "ada@example.ca");
        assert_eq!(data["profile"]["target_companies"], json!(["Faire"]));
        assert_eq!(data["documents"].as_array().unwrap().len(), 1);
        assert_eq!(
            data["documents"][0]["evidence"]["skills"],
            json!(["Python", "SQL"])
        );
        // When they signed in (never the token), when matching ran, and a feature switched
        // on for them alone.
        assert_eq!(data["sessions"].as_array().unwrap().len(), 1);
        assert!(data["sessions"][0]["expires_at"].is_string());
        assert_eq!(data["match_runs"][0]["profile_version"], 1);
        assert_eq!(
            data["feature_flags"],
            json!([{ "key": "tailoring", "enabled": true, "created_at": data["feature_flags"][0]["created_at"] }])
        );
        let text = data.to_string();
        assert!(
            !text.contains("grace@example.ca")
                && !text.contains("argon2")
                && !text.contains("password")
                && !text.contains("token")
        );
        assert_eq!(export(&state, "__Host-session=nope").await.status(), 401);
        db.drop_schema().await;
    }

    /// Every table that holds something about a person is named in `docs/DATA_MAP.md` and
    /// read by the export, found by its link to the person: a column `user_id`, or any other
    /// column that refers to `users` (a posting's `created_by`). A migration that adds one
    /// fails here until both are done.
    #[tokio::test]
    async fn every_table_about_a_person_is_in_the_data_map_and_in_the_export() {
        const MAP: &str = include_str!("../../../docs/DATA_MAP.md");
        let db = TestDb::migrated().await;
        let mut tables: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT table_name::text FROM information_schema.columns
             WHERE table_schema = current_schema() AND column_name = 'user_id' ORDER BY 1",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap();
        tables.push("users".to_owned());
        assert!(tables.len() >= 13, "{tables:?}");
        let links: Vec<(String, String)> = sqlx::query_as(
            "SELECT c.conrelid::regclass::text, a.attname::text
             FROM pg_constraint c
             JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
             WHERE c.contype = 'f' AND c.confrelid = 'users'::regclass AND a.attname <> 'user_id'
             ORDER BY 1, 2",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap();
        assert!(
            !links.is_empty(),
            "the query found no other link to a person"
        );
        for (table, column) in &links {
            // The table may sit under a schema name; the export and the map use the bare one.
            let table = table.rsplit('.').next().unwrap_or(table);
            assert!(
                MAP.contains(&format!("`{table}`")) && MAP.contains(&format!("`{column}`")),
                "docs/DATA_MAP.md does not name `{table}` and `{column}`"
            );
            assert!(
                EXPORT.contains(&format!("FROM {table} "))
                    && EXPORT.contains(&format!(".{column} = $1")),
                "the export does not read `{table}` by `{column}`"
            );
        }
        for table in &tables {
            assert!(
                MAP.contains(&format!("`{table}`")),
                "docs/DATA_MAP.md does not name `{table}`"
            );
            assert!(
                EXPORT.contains(&format!("FROM {table} ")),
                "the export does not read `{table}`"
            );
        }
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn deleting_an_account_leaves_nothing_that_names_the_person() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, ada_id) = signed_up(&state, "ada@example.ca").await;
        let (_, grace_id) = signed_up(&state, "grace@example.ca").await;
        ready(&db, ada_id, "citizen_pr").await;
        ready(&db, grace_id, "citizen_pr").await;
        sqlx::query(
            "INSERT INTO sign_in_failures (email) VALUES ('ada@example.ca'), ('grace@example.ca')",
        )
        .execute(&db.admin)
        .await
        .unwrap();
        sqlx::query(
            "WITH f AS (INSERT INTO feature_flags (key) VALUES ('beta') RETURNING id)
             INSERT INTO feature_flag_users (flag_id, user_id, enabled) SELECT id, $1, true FROM f
             UNION ALL SELECT id, $2, true FROM f",
        )
        .bind(ada_id)
        .bind(grace_id)
        .execute(&db.admin)
        .await
        .unwrap();

        assert_eq!(delete(&state, &ada, "ada@example.ca").await.status(), 204);
        let left: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM sign_in_failures), (SELECT count(*) FROM feature_flag_users),
                    (SELECT count(*) FROM documents)",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(left, (1, 1, 1), "only Grace's rows stay");
        assert_eq!(export(&state, &ada).await.status(), 401);
        db.drop_schema().await;
    }
}
