//! Reference data for the questions (M1-04): the role taxonomy and the city list, from the
//! `profile` crate. Public: nothing here is about a person.

use axum::Json;
use serde_json::{Value, json};

/// `GET /api/v1/reference/roles`: the families and the roles a person can choose.
pub async fn roles() -> Json<Value> {
    let roles: Vec<Value> = profile::taxonomy::roles()
        .iter()
        .map(|role| json!({ "id": role.id, "label": role.label, "family": role.family }))
        .collect();
    Json(json!({ "families": profile::taxonomy::families(), "roles": roles }))
}

/// `GET /api/v1/reference/cities`: the cities of question 5, labelled as the picker shows them.
pub async fn cities() -> Json<Value> {
    let cities: Vec<Value> = profile::taxonomy::cities()
        .iter()
        .map(|city| json!({ "id": city.id, "label": city.label() }))
        .collect();
    Json(json!({ "cities": cities }))
}

#[cfg(test)]
mod tests {
    use crate::test_support::{body_json, get, no_database};

    #[tokio::test]
    async fn reference_lists_roles_with_families_and_labelled_cities() {
        let app = crate::with_middleware(crate::routes(no_database()));
        let roles = body_json(get(app.clone(), "/api/v1/reference/roles").await).await;
        assert_eq!(roles["families"][1]["label"], "Finance and Accounting");
        let first = &roles["roles"][0];
        assert_eq!(first["id"], "software-engineer");
        assert_eq!(first["family"], "tech");
        assert!(first.get("titles").is_none() && first.get("noc").is_none());

        let response = get(app, "/api/v1/reference/cities").await;
        assert_eq!(response.status(), 200);
        let cities = body_json(response).await;
        assert_eq!(
            cities["cities"][0],
            serde_json::json!({"id": "toronto-on", "label": "Toronto, ON"})
        );
    }
}
