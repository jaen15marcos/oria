//! Colleagues invited by link (step 47 of `docs/ROADMAP.md`: "recruiters invited by an
//! admin"). A verified admin of a verified company makes a link for a recruiter or an admin;
//! whoever opens it signed in joins that company, verified, as that role. The admin vouches for
//! them, so the operator does not check each one. A link works once, for seven days, and only
//! its SHA-256 is kept. Nothing is emailed: the admin sends the link themselves.
//!
//! Every handler checks the person's membership and then works in the system's scope, as the
//! other employer handlers do.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::employers::{MAX_COMPANIES, Tx, everything, member};
use crate::error::ApiError;

/// How long a link works.
const DAYS: i32 = 7;

/// Open links one company may have at once: enough for a hiring team, not for a script.
const OPEN: i64 = 20;

fn refused(status: StatusCode, code: &'static str, message: &'static str) -> ApiError {
    ApiError::new(status, code, message)
}

/// The company, if the person is a verified admin of it and it is verified; 404 for anyone who
/// cannot see its people at all, 403 for a member who may see but not invite.
async fn admin_of(transaction: &mut Tx, company: Uuid, user: Uuid) -> Result<(), ApiError> {
    let (role, status) = member(transaction, company, user).await?;
    let verified: bool =
        sqlx::query_scalar("SELECT verified_at IS NOT NULL FROM companies WHERE id = $1")
            .bind(company)
            .fetch_one(&mut **transaction)
            .await
            .map_err(database)?;
    if status != "verified" || !verified {
        return Err(refused(
            StatusCode::FORBIDDEN,
            "not_verified",
            "Colleagues can be invited once oria has verified you and your company.",
        ));
    }
    if role != "admin" {
        return Err(refused(
            StatusCode::FORBIDDEN,
            "not_admin",
            "Only an admin of the company can invite colleagues.",
        ));
    }
    Ok(())
}

/// The company's people as a verified member sees them; open links only for an admin.
async fn people_of(transaction: &mut Tx, company: Uuid, admin: bool) -> Result<Value, ApiError> {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
           'members', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'email', u.email, 'role', m.role, 'status', m.status) ORDER BY m.created_at, u.email), '[]')
              FROM company_members m JOIN users u ON u.id = m.user_id
              -- Colleagues only: a claim oria has not checked shows no one's address.
              WHERE m.company_id = $1 AND m.status = 'verified'),
           'invites', CASE WHEN $2 THEN (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'role', i.role,
                'expires_on', to_char(i.expires_at AT TIME ZONE 'America/Toronto', 'YYYY-MM-DD'))
                ORDER BY i.created_at DESC), '[]')
              FROM company_invites i
              WHERE i.company_id = $1 AND i.used_at IS NULL AND i.expires_at > now())
             ELSE '[]'::jsonb END)",
    )
    .bind(company)
    .bind(admin)
    .fetch_one(&mut **transaction)
    .await
    .map_err(database)
}

/// `GET /api/v1/employer/companies/{id}/people`: who acts for the company, for its verified
/// members; an admin also sees the open links. 404 for anyone else.
pub async fn people(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(company): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (role, status) = member(&mut transaction, company, user.id).await?;
    if status != "verified" {
        return Err(ApiError::not_found());
    }
    let body = people_of(&mut transaction, company, role == "admin").await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "people": body })))
}

/// `POST /api/v1/employer/companies/{id}/invites` with `{"role": "recruiter" | "admin"}`: a
/// new link. 201 with `{"invite": {"id", "role", "expires_on", "token"}}`; the token is shown
/// this once and never again.
pub async fn invite(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(company): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let role = body["role"]
        .as_str()
        .filter(|role| ["recruiter", "admin"].contains(role))
        .ok_or_else(|| {
            refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_role",
                "Choose recruiter or admin.",
            )
        })?;
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    admin_of(&mut transaction, company, user.id).await?;
    // Counted under the company's lock: admins inviting at once cannot pass the limit together.
    db::one_at_a_time(&mut transaction, db::OneAtATime::Invites, company)
        .await
        .map_err(database)?;
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM company_invites
         WHERE company_id = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(company)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if open >= OPEN {
        return Err(refused(
            StatusCode::CONFLICT,
            "too_many_invites",
            "This company has 20 open invitations. Withdraw some before making more.",
        ));
    }
    let (token, hash) = auth::new_session_token();
    let (id, expires_on): (Uuid, String) = sqlx::query_as(
        "INSERT INTO company_invites (company_id, created_by, role, token_hash, expires_at)
         VALUES ($1, $2, $3, $4, now() + make_interval(days => $5))
         RETURNING id, to_char(expires_at AT TIME ZONE 'America/Toronto', 'YYYY-MM-DD')",
    )
    .bind(company)
    .bind(user.id)
    .bind(role)
    .bind(hash.as_slice())
    .bind(DAYS)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok((
        StatusCode::CREATED,
        Json(
            json!({ "invite": { "id": id, "role": role, "expires_on": expires_on, "token": token } }),
        ),
    ))
}

/// `DELETE /api/v1/employer/invites/{id}`: an admin withdraws an open link. 204; 404 for a
/// link that is not open or not theirs to withdraw.
pub async fn withdraw(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let company: Uuid = sqlx::query_scalar(
        "SELECT company_id FROM company_invites WHERE id = $1 AND used_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?
    .ok_or_else(ApiError::not_found)?;
    admin_of(&mut transaction, company, user.id)
        .await
        .map_err(|_| ApiError::not_found())?;
    sqlx::query("DELETE FROM company_invites WHERE id = $1")
        .bind(id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The open link with this token, locked: `(id, company, company name, role)`.
async fn open_link(
    transaction: &mut Tx,
    token: &str,
) -> Result<(Uuid, Uuid, String, String), ApiError> {
    if !auth::is_session_token(token) {
        return Err(ApiError::not_found());
    }
    sqlx::query_as(
        "SELECT i.id, i.company_id, c.name, i.role FROM company_invites i
         JOIN companies c ON c.id = i.company_id
         WHERE i.token_hash = $1 AND i.used_at IS NULL AND i.expires_at > now()
           AND c.verified_at IS NOT NULL
         FOR UPDATE OF i",
    )
    .bind(auth::session_token_hash(token).as_slice())
    .fetch_optional(&mut **transaction)
    .await
    .map_err(database)?
    .ok_or_else(ApiError::not_found)
}

/// `GET /api/v1/employer/join/{token}`: which company and role a link is for, so the person
/// can say yes. 404 for a link that is used, withdrawn, out of date or not one.
pub async fn joining(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path(token): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (_, _, name, role) = open_link(&mut transaction, &token).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "invite": { "company": name, "role": role } })))
}

/// `POST /api/v1/employer/join/{token}`: joins the company as the link's role, verified, and
/// uses the link up. A pending claim of the same company becomes verified; a member already
/// verified is told so (409) and the link stays open for someone else. Answers what the person
/// manages, as `GET /api/v1/employer` does.
pub async fn join(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(token): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    // The person's own lock first, as asking to act for a company takes it: two links opened
    // at once cannot pass the limit of companies together.
    db::one_at_a_time(&mut transaction, db::OneAtATime::Companies, user.id)
        .await
        .map_err(database)?;
    let (id, company, _, role) = open_link(&mut transaction, &token).await?;
    let was: Option<String> = sqlx::query_scalar(
        "SELECT status FROM company_members WHERE company_id = $1 AND user_id = $2",
    )
    .bind(company)
    .bind(user.id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    match was.as_deref() {
        Some("verified") => {
            return Err(refused(
                StatusCode::CONFLICT,
                "already_member",
                "You already act for this company.",
            ));
        }
        // The operator turned this person's claim down: a colleague's link does not overrule it.
        Some("refused") => return Err(ApiError::not_found()),
        Some(_) => {}
        None => {
            let held: i64 =
                sqlx::query_scalar("SELECT count(*) FROM company_members WHERE user_id = $1")
                    .bind(user.id)
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(database)?;
            if held >= MAX_COMPANIES {
                return Err(refused(
                    StatusCode::CONFLICT,
                    "too_many_companies",
                    "You already act for three companies. Write to us if you need more.",
                ));
            }
        }
    }
    sqlx::query(
        "INSERT INTO company_members (company_id, user_id, role, status) VALUES ($1, $2, $3, 'verified')
         ON CONFLICT (company_id, user_id) DO UPDATE SET role = EXCLUDED.role, status = 'verified'",
    )
    .bind(company)
    .bind(user.id)
    .bind(&role)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    sqlx::query("UPDATE company_invites SET used_by = $2, used_at = now() WHERE id = $1")
        .bind(id)
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    let body = everything(&mut transaction, user.id).await?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::TestDb;
    use crate::employers::decide;
    use crate::matching::tests::signed_up;
    use crate::test_support::call;

    /// Ada asks to act for Northwind and oria verifies her: a verified admin of a verified
    /// company. Answers her cookie and the company's id.
    async fn verified_admin(db: &TestDb, state: &AppState) -> (String, String) {
        let (ada, _) = signed_up(state, "ada@northwind.example").await;
        let (_, made) = call(
            state,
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
        (ada, company)
    }

    async fn status(
        state: &AppState,
        cookie: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        call(state, cookie, method, path, body).await
    }

    #[tokio::test]
    async fn an_admin_invites_a_colleague_by_a_link_that_works_once_for_that_company_only() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, company) = verified_admin(&db, &state).await;
        let invites = format!("/api/v1/employer/companies/{company}/invites");
        let people = format!("/api/v1/employer/companies/{company}/people");

        let (code, body) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "owner" })),
        )
        .await;
        assert_eq!(
            (code, body["error"]["code"].as_str()),
            (422, Some("invalid_role"))
        );
        let (code, made) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "recruiter" })),
        )
        .await;
        assert_eq!(code, 201, "{made}");
        let token = made["invite"]["token"].as_str().unwrap().to_owned();
        // Only the token's hash is kept.
        let kept: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM company_invites")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(kept, auth::session_token_hash(&token).to_vec());
        let (_, seen) = status(&state, &ada, "GET", &people, None).await;
        assert_eq!(seen["people"]["invites"][0]["role"], "recruiter");
        assert_eq!(seen["people"]["invites"][0].get("token"), None);

        // Bob opens it signed in: he is told what he is joining, then joins, verified.
        let (bob, _) = signed_up(&state, "bob@northwind.example").await;
        let join = format!("/api/v1/employer/join/{token}");
        let (code, info) = status(&state, &bob, "GET", &join, None).await;
        assert_eq!(
            (code, &info["invite"]),
            (
                200,
                &json!({ "company": "Northwind Traders", "role": "recruiter" })
            )
        );
        let (code, joined) = status(&state, &bob, "POST", &join, None).await;
        assert_eq!(code, 200, "{joined}");
        assert_eq!(joined["companies"][0]["role"], "recruiter");
        assert_eq!(joined["companies"][0]["verified"], true);
        // Once: nobody else joins by it, Bob included, and it is no longer open.
        let (cat, _) = signed_up(&state, "cat@example.ca").await;
        assert_eq!(status(&state, &cat, "POST", &join, None).await.0, 404);
        assert_eq!(status(&state, &cat, "GET", &join, None).await.0, 404);
        let (_, seen) = status(&state, &ada, "GET", &people, None).await;
        assert_eq!(seen["people"]["invites"], json!([]));
        let emails: Vec<&str> = seen["people"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| member["email"].as_str().unwrap())
            .collect();
        assert_eq!(emails, ["ada@northwind.example", "bob@northwind.example"]);

        // A recruiter sees the people but invites nobody and sees no open links.
        let (code, body) = status(
            &state,
            &bob,
            "POST",
            &invites,
            Some(json!({ "role": "admin" })),
        )
        .await;
        assert_eq!(
            (code, body["error"]["code"].as_str()),
            (403, Some("not_admin"))
        );
        let (_, open) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "admin" })),
        )
        .await;
        let (_, bob_sees) = status(&state, &bob, "GET", &people, None).await;
        assert_eq!(bob_sees["people"]["invites"], json!([]));
        let withdraw = format!(
            "/api/v1/employer/invites/{}",
            open["invite"]["id"].as_str().unwrap()
        );
        assert_eq!(call(&state, &bob, "DELETE", &withdraw, None).await.0, 404);
        // A stranger sees nothing of the company's people, and cannot invite.
        assert_eq!(status(&state, &cat, "GET", &people, None).await.0, 404);
        assert_eq!(
            status(
                &state,
                &cat,
                "POST",
                &invites,
                Some(json!({ "role": "admin" }))
            )
            .await
            .0,
            404
        );
        // The admin withdraws the link: it no longer works.
        assert_eq!(call(&state, &ada, "DELETE", &withdraw, None).await.0, 204);
        let other = format!(
            "/api/v1/employer/join/{}",
            open["invite"]["token"].as_str().unwrap()
        );
        assert_eq!(status(&state, &cat, "POST", &other, None).await.0, 404);
        // Not a token at all, or none signed in.
        assert_eq!(
            status(&state, &cat, "GET", "/api/v1/employer/join/nothing", None)
                .await
                .0,
            404
        );
        assert_eq!(status(&state, "", "GET", &join, None).await.0, 401);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn nobody_invites_before_oria_has_verified_them_and_a_link_runs_out() {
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
        let invites = format!("/api/v1/employer/companies/{company}/invites");
        // Pending: no link, and the people of the company are not shown.
        let (code, body) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "recruiter" })),
        )
        .await;
        assert_eq!(
            (code, body["error"]["code"].as_str()),
            (403, Some("not_verified"))
        );
        assert_eq!(
            status(
                &state,
                &ada,
                "GET",
                &format!("/api/v1/employer/companies/{company}/people"),
                None
            )
            .await
            .0,
            404
        );

        assert!(
            decide(&db.pool, "northwind-traders", "ada@northwind.example", true)
                .await
                .unwrap()
        );
        let (_, made) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "admin" })),
        )
        .await;
        let join = format!(
            "/api/v1/employer/join/{}",
            made["invite"]["token"].as_str().unwrap()
        );
        // Ada is already a member: told so, and the link stays open for someone else.
        let (code, body) = status(&state, &ada, "POST", &join, None).await;
        assert_eq!(
            (code, body["error"]["code"].as_str()),
            (409, Some("already_member"))
        );
        // Out of date: it no longer works.
        sqlx::query("UPDATE company_invites SET expires_at = now() - interval '1 second'")
            .execute(&db.admin)
            .await
            .unwrap();
        let (bob, _) = signed_up(&state, "bob@example.ca").await;
        assert_eq!(status(&state, &bob, "POST", &join, None).await.0, 404);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn every_kind_of_person_on_every_route_and_the_limit_of_three_companies() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, company) = verified_admin(&db, &state).await;
        let invites = format!("/api/v1/employer/companies/{company}/invites");
        let people = format!("/api/v1/employer/companies/{company}/people");
        let (_, made) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "recruiter" })),
        )
        .await;
        let token = made["invite"]["token"].as_str().unwrap().to_owned();
        let withdraw = format!(
            "/api/v1/employer/invites/{}",
            made["invite"]["id"].as_str().unwrap()
        );
        let join = format!("/api/v1/employer/join/{token}");

        // Pam claims the company and is still pending; Rex claimed it and oria refused him.
        let (pam, _) = signed_up(&state, "pam@example.ca").await;
        let (rex, _) = signed_up(&state, "rex@example.ca").await;
        for cookie in [&pam, &rex] {
            let (code, _) = status(
                &state,
                cookie,
                "POST",
                "/api/v1/employer/companies",
                Some(json!({ "name": "Northwind Traders" })),
            )
            .await;
            assert_eq!(code, 201);
        }
        assert!(
            decide(&db.pool, "northwind-traders", "rex@example.ca", false)
                .await
                .unwrap()
        );
        // Neither sees the people, invites or withdraws; Pam's address is not shown to Ada.
        for cookie in [&pam, &rex] {
            assert_eq!(status(&state, cookie, "GET", &people, None).await.0, 404);
            assert_ne!(
                status(
                    &state,
                    cookie,
                    "POST",
                    &invites,
                    Some(json!({ "role": "admin" }))
                )
                .await
                .0,
                201
            );
            assert_eq!(
                status(&state, cookie, "DELETE", &withdraw, None).await.0,
                404
            );
        }
        let (_, seen) = status(&state, &ada, "GET", &people, None).await;
        assert_eq!(
            seen["people"]["members"].as_array().unwrap().len(),
            1,
            "{seen}"
        );
        // A refused claim stays refused: a colleague's link does not overrule oria.
        assert_eq!(status(&state, &rex, "POST", &join, None).await.0, 404);
        // Signed out: nothing on any route.
        for (method, path) in [
            ("GET", &people),
            ("POST", &invites),
            ("DELETE", &withdraw),
            ("POST", &join),
        ] {
            assert_eq!(
                status(&state, "", method, path, None).await.0,
                401,
                "{method} {path}"
            );
        }
        // The link still works, once, for a pending claimant: Pam becomes a verified recruiter.
        let (code, joined) = status(&state, &pam, "POST", &join, None).await;
        assert_eq!(code, 200, "{joined}");
        let row: (String, String) = sqlx::query_as(
            "SELECT m.role, m.status FROM company_members m JOIN users u ON u.id = m.user_id WHERE u.email = 'pam@example.ca'",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(row, ("recruiter".to_owned(), "verified".to_owned()));

        // Someone who already acts for three companies cannot join a fourth by a link.
        let (kim, _) = signed_up(&state, "kim@example.ca").await;
        for name in ["One Co", "Two Co", "Three Co"] {
            assert_eq!(
                status(
                    &state,
                    &kim,
                    "POST",
                    "/api/v1/employer/companies",
                    Some(json!({ "name": name }))
                )
                .await
                .0,
                201
            );
        }
        let (_, another) = status(
            &state,
            &ada,
            "POST",
            &invites,
            Some(json!({ "role": "recruiter" })),
        )
        .await;
        let fourth = format!(
            "/api/v1/employer/join/{}",
            another["invite"]["token"].as_str().unwrap()
        );
        let (code, body) = status(&state, &kim, "POST", &fourth, None).await;
        assert_eq!(
            (code, body["error"]["code"].as_str()),
            (409, Some("too_many_companies"))
        );
        // And the link was not used up by the refusal.
        assert_eq!(status(&state, &kim, "GET", &fourth, None).await.0, 200);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn twenty_open_links_a_company_and_a_link_opened_twice_at_once_makes_one_member() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, company) = verified_admin(&db, &state).await;
        let invites = format!("/api/v1/employer/companies/{company}/invites");
        let mut all = tokio::task::JoinSet::new();
        for _ in 0..(OPEN + 3) {
            let (state, ada, invites) = (state.clone(), ada.clone(), invites.clone());
            all.spawn(async move {
                call(
                    &state,
                    &ada,
                    "POST",
                    &invites,
                    Some(json!({ "role": "recruiter" })),
                )
                .await
            });
        }
        let mut tokens = Vec::new();
        let mut refused = 0;
        while let Some(done) = all.join_next().await {
            let (code, body) = done.unwrap();
            match code {
                201 => tokens.push(body["invite"]["token"].as_str().unwrap().to_owned()),
                409 => refused += 1,
                other => panic!("{other} {body}"),
            }
        }
        assert_eq!((tokens.len() as i64, refused), (OPEN, 3));
        // Two people opening the same link at once: one joins.
        let (bob, _) = signed_up(&state, "bob@example.ca").await;
        let (cat, _) = signed_up(&state, "cat@example.ca").await;
        let join = format!("/api/v1/employer/join/{}", tokens[0]);
        let (one, two) = tokio::join!(
            call(&state, &bob, "POST", &join, None),
            call(&state, &cat, "POST", &join, None)
        );
        let mut codes = [one.0, two.0];
        codes.sort();
        assert_eq!(codes, [200, 404]);
        let members: i64 = sqlx::query_scalar("SELECT count(*) FROM company_members")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(members, 2);
        db.drop_schema().await;
    }
}
