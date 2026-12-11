//! `/healthz` (alive) and `/readyz` (ready for traffic), spec 6.4.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::AppState;
use crate::db;
use crate::error::ApiError;

/// `GET /healthz`: the process is up. Says nothing about the database (`readyz` does).
pub async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// Ready when the database answers and holds this binary's migrations. The queue will live in
/// the same database, so until it exists this is the queue check too. Why it is not ready is
/// in the log, never in the response.
pub async fn readyz(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    if db::ready(&state.pool, db::READY_LIMIT).await {
        Ok(Json(json!({ "status": "ready" })))
    } else {
        Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "not_ready",
            "The service is not ready yet.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::AppState;
    use crate::db::tests::TestDb;
    use crate::logging::tests::capture;
    use crate::test_support::{body_json, get, no_database};
    use axum::http::StatusCode;
    use serde_json::json;

    fn app(state: AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state))
    }

    #[tokio::test]
    async fn readyz_answers_200_when_the_database_holds_the_migrations() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        for (path, status) in [("/healthz", "ok"), ("/readyz", "ready")] {
            let response = get(app(state.clone()), path).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(body_json(response).await, json!({ "status": status }));
        }
        db.drop_schema().await;
    }

    /// 503 in the error shape, with nothing of the database in the response or the log.
    async fn assert_not_ready(state: AppState, never: &[&str]) {
        let (log, _guard) = capture();
        let response = get(app(state.clone()), "/readyz").await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let request_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = body_json(response).await;
        assert_eq!(
            body,
            json!({ "error": {
                "code": "not_ready",
                "message": "The service is not ready yet.",
                "request_id": request_id,
            }})
        );
        let text = log.text();
        assert!(text.contains("not ready"), "{text}");
        for part in never {
            assert!(!text.contains(part), "the log has '{part}': {text}");
            assert!(!body.to_string().contains(part), "the body has '{part}'");
        }

        let response = get(app(state), "/healthz").await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn readyz_answers_503_when_the_database_cannot_be_used() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        db.drop_schema().await;
        assert_not_ready(state, &["postgres", "pool", "127.0.0.1"]).await;
    }

    #[tokio::test]
    async fn readyz_answers_503_when_the_database_does_not_answer_in_time() {
        assert_not_ready(
            no_database(),
            &["postgres", "seeded-pass", "nobody", "127.0.0.1"],
        )
        .await;
    }

    #[tokio::test]
    async fn readyz_answers_503_when_a_migration_is_missing() {
        let db = TestDb::empty().await;
        let state = AppState::new(db.pool.clone());
        assert_not_ready(state, &["postgres", "_sqlx_migrations", "relation"]).await;
        db.drop_schema().await;
    }
}
