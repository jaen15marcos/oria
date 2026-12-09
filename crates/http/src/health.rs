//! `/healthz` (alive) and `/readyz` (ready for traffic), spec 6.4.

use axum::Json;
use serde_json::{Value, json};

pub async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// Nothing to check yet: the database and queue checks arrive with the database (M0-07).
pub async fn readyz() -> Json<Value> {
    Json(json!({ "status": "ready" }))
}

#[cfg(test)]
mod tests {
    use crate::test_support::{body_json, get};
    use axum::http::StatusCode;
    use serde_json::json;

    #[tokio::test]
    async fn health_endpoints_answer_200_with_their_status() {
        for (path, status) in [("/healthz", "ok"), ("/readyz", "ready")] {
            let response = get(crate::with_middleware(crate::routes()), path).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(body_json(response).await, json!({ "status": status }));
        }
    }
}
