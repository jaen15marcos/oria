//! Accounts and sessions (M1-01, spec 3.1 and 11): sign-up, sign-in, sign-out, sign-out
//! everywhere, and `GET /api/v1/me`.
//!
//! A session is a random token in a `__Host-` cookie (`HttpOnly`, `Secure`, `SameSite=Lax`,
//! path `/`); the database keeps only its SHA-256 (`auth::new_session_token`). The rules for
//! addresses, passwords and tokens are in the `auth` crate; the tables are in migration 0002.
//! Nothing here logs an address, a password or a token.

use axum::Json;
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::db;
use crate::error::ApiError;

/// The cookie that carries the session token. The `__Host-` prefix makes the browser refuse
/// it unless it is `Secure`, has path `/` and names no domain, so no other host can set it.
pub const COOKIE: &str = "__Host-session";
/// How long a session lasts, in seconds (30 days).
pub const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
/// Failed sign-ins for one address within [`LOCKOUT_MINUTES`] that lock it.
pub const LOCKOUT_FAILURES: i64 = 5;
/// The lockout window, in minutes.
pub const LOCKOUT_MINUTES: i32 = 15;

/// What a client may send to sign up or sign in. Any other field is refused (spec 7.2).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    email: String,
    password: String,
}

/// What a client sends to sign up: the credentials and the age confirmation of spec 3.1.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignUp {
    email: String,
    password: String,
    /// "I am 16 or older": the owner set 16 (LOG #72), so students can look for part-time
    /// work.
    #[serde(default)]
    age_confirmed: bool,
    /// The tag of the link the person arrived by (spec 13). Kept only when it is a short tag;
    /// anything else is dropped, never refused.
    #[serde(default)]
    channel: Option<String>,
    /// Their answer to "where did you hear about oria?", one of [`HEARD_FROM`]; optional.
    #[serde(default)]
    heard_from: Option<String>,
}

/// The answers to "where did you hear about oria?" (spec 13). The same list is in the check
/// of migration 0033.
pub const HEARD_FROM: [&str; 7] = [
    "search", "friend", "linkedin", "social", "school", "news", "other",
];

/// A link's tag as it is kept: lower case, 1 to 40 letters, digits, `-` or `_`; `None` for
/// anything else, so a tag never stops a sign-up.
fn channel_tag(tag: Option<&str>) -> Option<String> {
    let tag = tag?.trim().to_ascii_lowercase();
    (!tag.is_empty()
        && tag.len() <= 40
        && tag
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'))
    .then_some(tag)
}

/// The signed-in user, from the session cookie. A handler that takes it answers 401 to anyone
/// without a live session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub role: String,
}

impl CurrentUser {
    fn json(&self) -> Value {
        json!({ "id": self.id, "email": self.email, "role": self.role })
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Some(token) = session_cookie(&parts.headers) else {
            return Err(unauthenticated());
        };
        // One call (migration 0027): it reads the session as the system, since no user is
        // known until it is found, writes the visit at most hourly (active means seen in the
        // last 7 days, spec 3.4), and puts the scope back as it found it.
        let row: Option<(Uuid, String, String)> = sqlx::query_as(
            "SELECT session_user_id, session_email, session_role FROM app_session($1)",
        )
        .bind(&auth::session_token_hash(&token)[..])
        .fetch_optional(&state.pool)
        .await
        .map_err(database)?;
        let (id, email, role) = row.ok_or_else(unauthenticated)?;
        Ok(Self { id, email, role })
    }
}

/// `POST /api/v1/auth/sign-up`: 201 with the user and a session cookie; 422 when the address
/// or password is refused; 409 when the address already has an account.
pub async fn sign_up(
    State(state): State<AppState>,
    Json(credentials): Json<SignUp>,
) -> Result<Response, ApiError> {
    let email = valid_email(&credentials.email)?;
    if let Some(problem) = auth::password_problem(&credentials.password) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "weak_password",
            problem,
        ));
    }
    if !credentials.age_confirmed {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "confirm_age",
            "Confirm that you are 16 or older to create an account.",
        ));
    }
    let channel = channel_tag(credentials.channel.as_deref());
    let heard_from = credentials
        .heard_from
        .as_deref()
        .filter(|answer| HEARD_FROM.contains(answer))
        .map(str::to_owned);
    let hash = blocking(move || auth::hash_password(&credentials.password)).await?;
    // The account and its first session are made together, or neither is.
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let created: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO users (email, password_hash, age_confirmed_at, channel, heard_from)
         VALUES ($1, $2, now(), $3, $4)
         ON CONFLICT (email) DO NOTHING RETURNING id, role",
    )
    .bind(&email)
    .bind(&hash)
    .bind(&channel)
    .bind(&heard_from)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(database)?;
    let Some((id, role)) = created else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "email_taken",
            "An account with this email already exists. Sign in instead.",
        ));
    };
    let user = CurrentUser { id, email, role };
    signed_in(
        transaction,
        StatusCode::CREATED,
        &user,
        features(&state, user.id),
    )
    .await
}

/// `POST /api/v1/auth/sign-in`: 200 with the user and a session cookie; 401 for a wrong
/// address or password (the same answer for both, in about the same time); 429 after
/// [`LOCKOUT_FAILURES`] failures for the address within [`LOCKOUT_MINUTES`].
pub async fn sign_in(
    State(state): State<AppState>,
    Json(credentials): Json<Credentials>,
) -> Result<Response, ApiError> {
    let Some(email) = auth::normalize_email(&credentials.email) else {
        return Err(wrong_credentials());
    };
    // Before the password is checked nobody is signed in: these steps read as the system.
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let failures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sign_in_failures
         WHERE email = $1 AND created_at > now() - make_interval(mins => $2)",
    )
    .bind(&email)
    .bind(LOCKOUT_MINUTES)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if failures >= LOCKOUT_FAILURES {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            "Too many attempts. Wait 15 minutes, then try again.",
        ));
    }

    let found: Option<(Uuid, String, String)> =
        sqlx::query_as("SELECT id, password_hash, role FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(database)?;
    // The password check takes tens of milliseconds: no transaction is held open for it.
    transaction.commit().await.map_err(database)?;
    let password = credentials.password;
    let user = match found {
        Some((id, hash, role)) => {
            let matches = blocking(move || auth::verify_password(&password, &hash)).await?;
            matches.then(|| CurrentUser {
                id,
                email: email.clone(),
                role,
            })
        }
        None => {
            blocking(move || auth::verify_against_nothing(&password)).await?;
            None
        }
    };
    let Some(user) = user else {
        record_failure(&state, &email).await?;
        return Err(wrong_credentials());
    };
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    sqlx::query("DELETE FROM sign_in_failures WHERE email = $1")
        .bind(&email)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    signed_in(
        transaction,
        StatusCode::OK,
        &user,
        features(&state, user.id),
    )
    .await
}

/// `POST /api/v1/auth/sign-out`: ends this session, if there is one, and clears the cookie.
/// Always 204: signing out twice is not an error.
pub async fn sign_out(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(token) = session_cookie(&headers) {
        let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(&auth::session_token_hash(&token)[..])
            .execute(&mut *transaction)
            .await
            .map_err(database)?;
        transaction.commit().await.map_err(database)?;
    }
    Ok(signed_out())
}

/// `POST /api/v1/auth/sign-out-everywhere`: ends every session of the signed-in user (spec 11,
/// session theft) and clears the cookie.
pub async fn sign_out_everywhere(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response, ApiError> {
    // On behalf of the user: row-level security keeps every other user's sessions out of reach.
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(signed_out())
}

/// What a client sends to delete the account: its email address, typed by the person, so
/// that a slip of the finger deletes nothing (the owner's choice, LOG #83; no password).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteAccount {
    email: String,
}

/// `DELETE /api/v1/me`: deletes the account and everything that belongs to it (spec 3.1,
/// "account deletion from day one"); the rows go by `ON DELETE CASCADE`. Clears the cookie.
pub async fn delete_account(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(typed): Json<DeleteAccount>,
) -> Result<Response, ApiError> {
    if auth::normalize_email(&typed.email).as_deref() != Some(user.email.as_str()) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "confirm_email",
            "Type the email address of this account to delete it.",
        ));
    }
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    // Flag assignments have no foreign key (flags are kept apart from accounts): by hand.
    sqlx::query("DELETE FROM feature_flag_users WHERE user_id = $1")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    // Failed sign-ins name the address, not the account (objective 30).
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    sqlx::query("DELETE FROM sign_in_failures WHERE email = $1")
        .bind(&user.email)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    tracing::info!("an account was deleted");
    Ok(signed_out())
}

/// The switches a screen needs to know about: a feature that is off is not offered.
const CLIENT_FEATURES: [&str; 2] = [crate::applications::FLAG, crate::tailoring::FLAG];

fn features(state: &AppState, user: Uuid) -> Vec<&'static str> {
    let flags = state.flags.current();
    CLIENT_FEATURES
        .into_iter()
        .filter(|key| flags.is_enabled(key, Some(user)))
        .collect()
}

/// `GET /api/v1/me`: the signed-in user and the features switched on for them, or 401.
pub async fn me(State(state): State<AppState>, user: CurrentUser) -> Json<Value> {
    Json(json!({ "user": user.json(), "features": features(&state, user.id) }))
}

/// Adds a session for `user` to `transaction`, commits it, and answers with the cookie.
async fn signed_in(
    mut transaction: sqlx::Transaction<'static, sqlx::Postgres>,
    status: StatusCode,
    user: &CurrentUser,
    features: Vec<&'static str>,
) -> Result<Response, ApiError> {
    let (token, hash) = auth::new_session_token();
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, expires_at)
         VALUES ($1, $2, now() + make_interval(secs => $3))",
    )
    .bind(user.id)
    .bind(&hash[..])
    .bind(SESSION_SECONDS as f64)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    // A sign-in makes the user active again: the daily runs resume (spec 3.4).
    sqlx::query("UPDATE users SET last_seen_at = now(), reminders_sent = 0 WHERE id = $1")
        .bind(user.id)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let cookie = format!(
        "{COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={SESSION_SECONDS}"
    );
    let body = json!({ "user": user.json(), "features": features });
    let mut response = (status, Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, header_value(&cookie)?);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn signed_out() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let clear = format!("{COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0");
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&clear).expect("a fixed cookie is a valid header"),
    );
    response
}

/// Records a failed sign-in and forgets failures older than the lockout window.
async fn record_failure(state: &AppState, email: &str) -> Result<(), ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    sqlx::query(
        "DELETE FROM sign_in_failures
         WHERE email = $1 AND created_at <= now() - make_interval(mins => $2)",
    )
    .bind(email)
    .bind(LOCKOUT_MINUTES)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    sqlx::query("INSERT INTO sign_in_failures (email) VALUES ($1)")
        .bind(email)
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(())
}

/// The session token from the `Cookie` headers, if one has the shape of a token. A cookie
/// named the same twice, or a value of another shape, counts as no session.
fn session_cookie(headers: &HeaderMap) -> Option<String> {
    let mut found = None;
    for value in headers.get_all(header::COOKIE) {
        let Ok(text) = value.to_str() else { continue };
        for pair in text.split(';') {
            if let Some((name, value)) = pair.trim().split_once('=')
                && name == COOKIE
            {
                if found.is_some() {
                    return None;
                }
                found = Some(value.to_owned());
            }
        }
    }
    found.filter(|value| auth::is_session_token(value))
}

fn valid_email(input: &str) -> Result<String, ApiError> {
    auth::normalize_email(input).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_email",
            "Enter an email address like name@example.ca.",
        )
    })
}

fn wrong_credentials() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "wrong_credentials",
        "That email and password do not match an account.",
    )
}

fn unauthenticated() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "Sign in to continue.",
    )
}

/// A database failure: the error's text can name tables and users, so only its kind is
/// logged, and the client sees a plain 500.
pub(crate) fn database(error: sqlx::Error) -> ApiError {
    if matches!(error, sqlx::Error::PoolTimedOut) {
        // Every connection was in use for the whole wait: more requests than the database
        // can serve. Said as busy, so the client tries again instead of seeing a fault.
        tracing::warn!(
            kind = "pool",
            "no database connection came free: answered busy"
        );
        return ApiError::busy();
    }
    if passing(&error) {
        // The database restarted, failed over or ran out of connections while this request
        // was using it: the same request a few seconds later works. Logged by its code only.
        tracing::warn!(
            kind = database_error_kind(&error),
            code = sqlstate(&error),
            "the database was out of reach for a moment: answered busy"
        );
        return ApiError::busy();
    }
    // PostgreSQL holds no zero byte in text (22021) or in JSON (22P05): what was sent cannot be
    // kept, which is the sender's mistake and not a fault of ours.
    if matches!(sqlstate(&error), Some("22021" | "22P05")) {
        return ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_text",
            "The text has a character that cannot be kept. Remove it and try again.",
        );
    }
    tracing::error!(
        kind = database_error_kind(&error),
        "a database query failed"
    );
    ApiError::from_status(StatusCode::INTERNAL_SERVER_ERROR)
}

/// A fault in reaching the database rather than in the query: a broken connection (class
/// 08), the server shutting down or starting up (57P01 to 57P03), or no connection slot
/// left (53300). Anything else (a constraint, a bad query) stays a fault.
fn passing(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::PoolClosed | sqlx::Error::Io(_) => true,
        sqlx::Error::Database(_) => sqlstate(error).is_some_and(|code| {
            code.starts_with("08") || ["57P01", "57P02", "57P03", "53300"].contains(&code)
        }),
        _ => false,
    }
}

fn sqlstate(error: &sqlx::Error) -> Option<&str> {
    match error {
        sqlx::Error::Database(error) => error.code().map(|code| match code {
            std::borrow::Cow::Borrowed(code) => code,
            std::borrow::Cow::Owned(_) => "other",
        }),
        _ => None,
    }
}

fn database_error_kind(error: &sqlx::Error) -> &'static str {
    match error {
        sqlx::Error::Database(_) => "database",
        sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => "pool",
        sqlx::Error::Io(_) | sqlx::Error::Tls(_) => "connection",
        _ => "other",
    }
}

fn header_value(text: &str) -> Result<HeaderValue, ApiError> {
    HeaderValue::from_str(text)
        .map_err(|_| ApiError::from_status(StatusCode::INTERNAL_SERVER_ERROR))
}

/// How many passwords are hashed or checked at once. Each argon2 hash takes about 19 MiB and
/// tens of milliseconds of one core, so more at once than there are cores only adds memory:
/// 200 sign-ups at the same moment took the server to 2.9 GB and 202 threads before this
/// limit (LOG #105). The others wait their turn without holding memory.
fn hashing() -> &'static tokio::sync::Semaphore {
    static PERMITS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    PERMITS.get_or_init(|| tokio::sync::Semaphore::new(hashing_limit()))
}

/// One hash at a time per core, at most eight.
fn hashing_limit() -> usize {
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZeroUsize::get)
        .clamp(1, 8)
}

/// The longest a sign-up or sign-in waits for its turn before it is told the server is busy.
const HASHING_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs password hashing off the async threads (argon2 takes tens of milliseconds on
/// purpose), at most [`hashing`] at a time.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    bounded(hashing(), work, HASHING_WAIT).await
}

async fn bounded<T: Send + 'static>(
    turns: &tokio::sync::Semaphore,
    work: impl FnOnce() -> T + Send + 'static,
    wait: std::time::Duration,
) -> Result<T, ApiError> {
    let _turn = tokio::time::timeout(wait, turns.acquire())
        .await
        .map_err(|_| ApiError::busy())?
        .map_err(|_| ApiError::from_status(StatusCode::INTERNAL_SERVER_ERROR))?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::from_status(StatusCode::INTERNAL_SERVER_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::TestDb;
    use crate::logging::tests::capture;
    use crate::test_support::{body_json, send};
    use axum::body::Body;
    use axum::http::Request;

    fn app(state: AppState) -> axum::Router {
        crate::with_middleware(crate::routes(state))
    }

    fn post(path: &str, body: Value, cookie: Option<&str>) -> Request<Body> {
        let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        request.body(Body::from(body.to_string())).unwrap()
    }

    fn get_me(cookie: Option<&str>) -> Request<Body> {
        let mut request = Request::get("/api/v1/me");
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        request.body(Body::empty()).unwrap()
    }

    /// The `name=value` part of the response's session cookie.
    fn cookie_of(response: &Response) -> String {
        let set = response.headers()[header::SET_COOKIE].to_str().unwrap();
        set.split(';').next().unwrap().to_owned()
    }

    fn credentials(email: &str, password: &str) -> Value {
        json!({ "email": email, "password": password })
    }

    fn sign_up_body(email: &str, password: &str) -> Value {
        json!({ "email": email, "password": password, "age_confirmed": true })
    }

    const PASSWORD: &str = "a long enough password";

    async fn sign_up_ok(state: &AppState, email: &str) -> String {
        let response = send(
            app(state.clone()),
            post("/api/v1/auth/sign-up", sign_up_body(email, PASSWORD), None),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        cookie_of(&response)
    }

    #[tokio::test]
    async fn the_session_check_is_one_call_and_leaves_the_scope_as_it_found_it() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada_cookie, ada) = crate::matching::tests::signed_up(&state, "ada@example.ca").await;
        let (_, grace) = crate::matching::tests::signed_up(&state, "grace@example.ca").await;
        let token = ada_cookie.split_once('=').unwrap().1.to_owned();
        let hash = auth::session_token_hash(&token);
        // Called inside Grace's own transaction: it finds Ada's session, and afterwards the
        // transaction is still Grace's and nobody else's.
        let mut transaction = db::as_user(&db.pool, grace).await.unwrap();
        let found: (Uuid, String, String) = sqlx::query_as(
            "SELECT session_user_id, session_email, session_role FROM app_session($1)",
        )
        .bind(&hash[..])
        .fetch_one(&mut *transaction)
        .await
        .unwrap();
        assert_eq!(
            found,
            (ada, "ada@example.ca".to_owned(), "candidate".to_owned())
        );
        let system: bool = sqlx::query_scalar("SELECT app_is_system()")
            .fetch_one(&mut *transaction)
            .await
            .unwrap();
        assert!(!system);
        let visible: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users")
            .fetch_all(&mut *transaction)
            .await
            .unwrap();
        assert_eq!(visible, [grace]);
        transaction.rollback().await.unwrap();
        // A token nobody holds, or one past its time: nobody.
        let nobody: Option<Uuid> =
            sqlx::query_scalar("SELECT session_user_id FROM app_session($1)")
                .bind(&[7_u8; 32][..])
                .fetch_optional(&db.pool)
                .await
                .unwrap();
        assert_eq!(nobody, None);
        sqlx::query(
            "UPDATE sessions SET expires_at = now() - interval '1 second' WHERE user_id = $1",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        let expired: Option<Uuid> =
            sqlx::query_scalar("SELECT session_user_id FROM app_session($1)")
                .bind(&hash[..])
                .fetch_optional(&db.pool)
                .await
                .unwrap();
        assert_eq!(expired, None);
        db.drop_schema().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn passwords_are_hashed_a_few_at_a_time_and_a_long_wait_is_answered_busy() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        assert!((1..=8).contains(&hashing_limit()));
        // A set of turns of its own: other tests sign people up at the same time.
        let limit = 3;
        let turns = Arc::new(tokio::sync::Semaphore::new(limit));
        let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let mut all = tokio::task::JoinSet::new();
        for _ in 0..(limit * 6) {
            let (running, most, turns) = (running.clone(), most.clone(), turns.clone());
            all.spawn(async move {
                bounded(
                    &turns,
                    move || {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        running.fetch_sub(1, Ordering::SeqCst);
                    },
                    HASHING_WAIT,
                )
                .await
            });
        }
        while let Some(done) = all.join_next().await {
            assert!(done.unwrap().is_ok());
        }
        // However many arrive at once, no more than the limit run together.
        assert_eq!(most.load(Ordering::SeqCst), limit);

        // Every turn taken: a request that cannot get one in time is told to come back.
        let held = turns.acquire_many(3).await.unwrap();
        let short = std::time::Duration::from_millis(50);
        assert_eq!(
            bounded(&turns, || (), short).await.unwrap_err(),
            ApiError::busy()
        );
        drop(held);
        assert!(bounded(&turns, || (), short).await.is_ok());
    }

    #[tokio::test]
    async fn a_request_that_gets_no_database_connection_in_time_is_answered_busy() {
        let db = TestDb::migrated().await;
        let (cookie, _) =
            crate::matching::tests::signed_up(&AppState::new(db.pool.clone()), "ada@example.ca")
                .await;
        // One connection, held: nothing else can get one. The pool's wait also covers opening
        // that first connection, and on a busy machine opening one can take longer than a
        // short wait: so the wait is a second, and the connection is asked for until it is
        // open, or the test fails in its own setup before it has tested anything.
        let options = (*db.pool.connect_options()).clone();
        let small = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(1))
            .connect_lazy_with(options);
        let mut held = None;
        for _ in 0..10 {
            if let Ok(connection) = small.acquire().await {
                held = Some(connection);
                break;
            }
        }
        let held = held.expect("the test database opened no connection in ten seconds");
        let (log, _guard) = capture();
        let request = axum::http::Request::get("/api/v1/matches")
            .header(header::COOKIE, cookie.clone())
            .body(Body::empty())
            .unwrap();
        let started = std::time::Instant::now();
        let response = send(
            crate::with_middleware(crate::routes(AppState::new(small.clone()))),
            request,
        )
        .await;
        // Told after the pool's wait, not left hanging.
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(response.status(), 503);
        assert_eq!(response.headers()[header::RETRY_AFTER], "5");
        let body = body_json(response).await;
        assert_eq!(body["error"]["code"], "busy");
        assert!(
            log.text().contains("no database connection came free"),
            "{}",
            log.text()
        );
        // A connection free again: the same request is answered as usual.
        drop(held);
        let request = axum::http::Request::get("/api/v1/matches")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        let response = send(
            crate::with_middleware(crate::routes(AppState::new(small.clone()))),
            request,
        )
        .await;
        assert_eq!(response.status(), 200);
        small.close().await;
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_query_cut_off_by_a_database_restart_is_answered_busy_and_a_bad_query_is_not() {
        let db = TestDb::migrated().await;
        // What a restart does to a connection in use: the server ends it.
        let mut cut = db.pool.acquire().await.unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *cut)
            .await
            .unwrap();
        sqlx::query("SELECT pg_terminate_backend($1)")
            .bind(pid)
            .execute(&db.admin)
            .await
            .unwrap();
        let error = sqlx::query("SELECT 1")
            .execute(&mut *cut)
            .await
            .unwrap_err();
        assert!(passing(&error), "{error:?}");
        let (log, _guard) = capture();
        let answer = database(error).into_response();
        assert_eq!(answer.status(), 503);
        assert_eq!(answer.headers()[header::RETRY_AFTER], "5");
        assert!(log.text().contains("answered busy"), "{}", log.text());
        assert!(!log.text().contains("a database query failed"));
        drop(cut);
        // A fault in the query itself is still a fault.
        let error = sqlx::query("SELECT 1 / 0")
            .execute(&db.pool)
            .await
            .unwrap_err();
        assert!(!passing(&error));
        assert_eq!(database(error).into_response().status(), 500);
        assert!(log.text().contains("a database query failed"));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn sign_up_creates_an_account_and_a_session() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let response = send(
            app(state.clone()),
            post(
                "/api/v1/auth/sign-up",
                sign_up_body(" Ada@Example.CA ", PASSWORD),
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let set = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_owned();
        for part in [
            "__Host-session=",
            "Path=/",
            "HttpOnly",
            "Secure",
            "SameSite=Lax",
            "Max-Age=2592000",
        ] {
            assert!(set.contains(part), "{set} lacks {part}");
        }
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = body_json(response).await;
        assert_eq!(body["user"]["email"], "ada@example.ca");
        assert_eq!(body["user"]["role"], "candidate");

        // The password is stored as an argon2id hash, the token only as its SHA-256.
        let (stored,): (String,) = sqlx::query_as("SELECT password_hash FROM users")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert!(stored.starts_with("$argon2id$") && !stored.contains(PASSWORD));
        let token = set
            .split(';')
            .next()
            .unwrap()
            .trim_start_matches("__Host-session=");
        let (kept,): (Vec<u8>,) = sqlx::query_as("SELECT token_hash FROM sessions")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(kept, auth::session_token_hash(token).to_vec());
        assert_ne!(kept, token.as_bytes());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn sign_up_keeps_where_the_person_came_from_and_never_refuses_for_it() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        for (email, channel, heard) in [
            ("a@example.ca", json!("Newsletter-Dec"), json!("friend")),
            // Not a tag, or not an answer on the list: dropped, and the account is made.
            ("b@example.ca", json!("<script>"), json!("a billboard")),
            ("c@example.ca", json!("x".repeat(41)), json!(7)),
            ("d@example.ca", json!(null), json!(null)),
        ] {
            let mut body = sign_up_body(email, PASSWORD);
            body["channel"] = channel;
            if heard.is_string() || heard.is_null() {
                body["heard_from"] = heard;
            }
            let response = send(app(state.clone()), post("/api/v1/auth/sign-up", body, None)).await;
            assert_eq!(response.status(), StatusCode::CREATED, "{email}");
        }
        // A wrongly shaped answer is a malformed body, as any wrong type is.
        let mut body = sign_up_body("e@example.ca", PASSWORD);
        body["heard_from"] = json!(7);
        let response = send(app(state.clone()), post("/api/v1/auth/sign-up", body, None)).await;
        assert!(response.status().is_client_error());
        let kept: Vec<(String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT email, channel, heard_from FROM users ORDER BY email")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            kept,
            [
                (
                    "a@example.ca".into(),
                    Some("newsletter-dec".into()),
                    Some("friend".into())
                ),
                ("b@example.ca".into(), None, None),
                ("c@example.ca".into(), None, None),
                ("d@example.ca".into(), None, None),
            ]
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn sign_up_refuses_bad_input_and_a_second_account_for_an_address() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let cases = [
            (
                sign_up_body("not an address", PASSWORD),
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_email",
            ),
            (
                sign_up_body("ada@example.ca", "short"),
                StatusCode::UNPROCESSABLE_ENTITY,
                "weak_password",
            ),
            (
                credentials("ada@example.ca", PASSWORD),
                StatusCode::UNPROCESSABLE_ENTITY,
                "confirm_age",
            ),
            (
                json!({ "email": "ada@example.ca", "password": PASSWORD, "age_confirmed": false }),
                StatusCode::UNPROCESSABLE_ENTITY,
                "confirm_age",
            ),
        ];
        for (body, status, code) in cases {
            let response = send(app(state.clone()), post("/api/v1/auth/sign-up", body, None)).await;
            assert_eq!(response.status(), status);
            assert_eq!(body_json(response).await["error"]["code"], code);
        }
        // A field the client may not set (spec 7.2, role escalation) is refused outright.
        let response = send(
            app(state.clone()),
            post(
                "/api/v1/auth/sign-up",
                json!({ "email": "ada@example.ca", "password": PASSWORD, "role": "admin" }),
                None,
            ),
        )
        .await;
        assert!(response.status().is_client_error(), "{}", response.status());
        let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(users, 0);

        sign_up_ok(&state, "ada@example.ca").await;
        let again = send(
            app(state.clone()),
            post(
                "/api/v1/auth/sign-up",
                sign_up_body("ADA@example.ca", PASSWORD),
                None,
            ),
        )
        .await;
        assert_eq!(again.status(), StatusCode::CONFLICT);
        assert_eq!(body_json(again).await["error"]["code"], "email_taken");
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn me_answers_the_signed_in_user_and_401_otherwise() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let cookie = sign_up_ok(&state, "ada@example.ca").await;

        let response = send(app(state.clone()), get_me(Some(&cookie))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_json(response).await["user"]["email"], "ada@example.ca");

        let forged = format!("{COOKIE}={}", "a".repeat(64));
        let doubled = format!("{cookie}; {cookie}");
        for cookie in [
            None,
            Some(forged.as_str()),
            Some("__Host-session=short"),
            Some(doubled.as_str()),
        ] {
            let response = send(app(state.clone()), get_me(cookie)).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{cookie:?}");
            assert_eq!(
                body_json(response).await["error"]["code"],
                "unauthenticated"
            );
        }

        // An expired session is no session.
        sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
            .execute(&db.admin)
            .await
            .unwrap();
        let response = send(app(state.clone()), get_me(Some(&cookie))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn sign_in_gives_a_new_session_and_wrong_credentials_get_one_answer() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        sign_up_ok(&state, "ada@example.ca").await;

        let ok = send(
            app(state.clone()),
            post(
                "/api/v1/auth/sign-in",
                credentials("ADA@example.ca", PASSWORD),
                None,
            ),
        )
        .await;
        assert_eq!(ok.status(), StatusCode::OK);
        let cookie = cookie_of(&ok);
        let me = send(app(state.clone()), get_me(Some(&cookie))).await;
        assert_eq!(me.status(), StatusCode::OK);

        let mut answers = Vec::new();
        for body in [
            credentials("ada@example.ca", "a wrong password"),
            credentials("nobody@example.ca", PASSWORD),
            credentials("not an address", PASSWORD),
        ] {
            let response = send(app(state.clone()), post("/api/v1/auth/sign-in", body, None)).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert!(!response.headers().contains_key(header::SET_COOKIE));
            answers.push(body_json(response).await["error"].clone());
        }
        for answer in &answers {
            assert_eq!(answer["code"], "wrong_credentials");
            assert_eq!(answer["message"], answers[0]["message"]);
        }
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn an_address_is_locked_after_five_failures_and_a_success_clears_the_count() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        sign_up_ok(&state, "ada@example.ca").await;
        let wrong = || {
            post(
                "/api/v1/auth/sign-in",
                credentials("ada@example.ca", "a wrong password"),
                None,
            )
        };
        let right = || {
            post(
                "/api/v1/auth/sign-in",
                credentials("ada@example.ca", PASSWORD),
                None,
            )
        };

        // Four failures, then the right password still works and clears them.
        for _ in 0..4 {
            assert_eq!(
                send(app(state.clone()), wrong()).await.status(),
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            send(app(state.clone()), right()).await.status(),
            StatusCode::OK
        );
        for _ in 0..LOCKOUT_FAILURES {
            assert_eq!(
                send(app(state.clone()), wrong()).await.status(),
                StatusCode::UNAUTHORIZED
            );
        }
        // Now even the right password is refused until the window passes.
        let locked = send(app(state.clone()), right()).await;
        assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body_json(locked).await["error"]["code"],
            "too_many_attempts"
        );
        // Another address is not affected.
        sign_up_ok(&state, "grace@example.ca").await;
        let other = post(
            "/api/v1/auth/sign-in",
            credentials("grace@example.ca", PASSWORD),
            None,
        );
        assert_eq!(
            send(app(state.clone()), other).await.status(),
            StatusCode::OK
        );

        sqlx::query("UPDATE sign_in_failures SET created_at = now() - interval '16 minutes'")
            .execute(&db.admin)
            .await
            .unwrap();
        assert_eq!(
            send(app(state.clone()), right()).await.status(),
            StatusCode::OK
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn sign_out_ends_one_session_and_sign_out_everywhere_ends_all() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let first = sign_up_ok(&state, "ada@example.ca").await;
        let sign_in = || {
            post(
                "/api/v1/auth/sign-in",
                credentials("ada@example.ca", PASSWORD),
                None,
            )
        };
        let second = cookie_of(&send(app(state.clone()), sign_in()).await);
        let third = cookie_of(&send(app(state.clone()), sign_in()).await);

        let out = send(
            app(state.clone()),
            post("/api/v1/auth/sign-out", json!({}), Some(&first)),
        )
        .await;
        assert_eq!(out.status(), StatusCode::NO_CONTENT);
        let cleared = out.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cleared.starts_with("__Host-session=;") && cleared.contains("Max-Age=0"),
            "{cleared}"
        );
        assert_eq!(
            send(app(state.clone()), get_me(Some(&first)))
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(app(state.clone()), get_me(Some(&second)))
                .await
                .status(),
            StatusCode::OK
        );
        // Signing out again, or without a session, is not an error.
        let again = send(
            app(state.clone()),
            post("/api/v1/auth/sign-out", json!({}), Some(&first)),
        )
        .await;
        assert_eq!(again.status(), StatusCode::NO_CONTENT);

        let everywhere = send(
            app(state.clone()),
            post("/api/v1/auth/sign-out-everywhere", json!({}), Some(&second)),
        )
        .await;
        assert_eq!(everywhere.status(), StatusCode::NO_CONTENT);
        for cookie in [&second, &third] {
            assert_eq!(
                send(app(state.clone()), get_me(Some(cookie)))
                    .await
                    .status(),
                StatusCode::UNAUTHORIZED
            );
        }
        let anonymous = send(
            app(state.clone()),
            post("/api/v1/auth/sign-out-everywhere", json!({}), None),
        )
        .await;
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn another_site_cannot_sign_in() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        sign_up_ok(&state, "ada@example.ca").await;
        let mut request = post(
            "/api/v1/auth/sign-in",
            credentials("ada@example.ca", PASSWORD),
            None,
        );
        request
            .headers_mut()
            .insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        let response = send(app(state.clone()), request).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn no_address_password_or_token_reaches_the_log() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (log, _guard) = capture();
        let cookie = sign_up_ok(&state, "secret.person@example.ca").await;
        let wrong = credentials("secret.person@example.ca", "a wrong password");
        send(
            app(state.clone()),
            post("/api/v1/auth/sign-in", wrong, None),
        )
        .await;
        send(app(state.clone()), get_me(Some(&cookie))).await;
        let logs = log.text();
        let token = cookie.trim_start_matches("__Host-session=");
        for secret in ["secret.person", PASSWORD, "a wrong password", token] {
            assert!(!logs.contains(secret), "the log holds {secret}: {logs}");
        }
        assert!(logs.contains("/api/v1/auth/sign-up"), "{logs}");
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn deleting_the_account_removes_it_and_everything_it_owns() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let ada = sign_up_ok(&state, "ada@example.ca").await;
        let grace = sign_up_ok(&state, "grace@example.ca").await;
        let (confirmed,): (bool,) =
            sqlx::query_as("SELECT bool_and(age_confirmed_at IS NOT NULL) FROM users")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert!(confirmed);
        sqlx::query("INSERT INTO profiles (user_id, search_stage) SELECT id, 'now' FROM users")
            .execute(&db.admin)
            .await
            .unwrap();

        let delete = |cookie: Option<String>, typed: &str| {
            let mut request =
                Request::delete("/api/v1/me").header(header::CONTENT_TYPE, "application/json");
            if let Some(cookie) = cookie {
                request = request.header(header::COOKIE, cookie);
            }
            request
                .body(Body::from(json!({ "email": typed }).to_string()))
                .unwrap()
        };
        assert_eq!(
            send(app(state.clone()), delete(None, "ada@example.ca"))
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        // Another address, or none, deletes nothing: the person types their own.
        for typed in ["grace@example.ca", "", "ada"] {
            let response = send(app(state.clone()), delete(Some(ada.clone()), typed)).await;
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(body_json(response).await["error"]["code"], "confirm_email");
        }
        // Typed as people type: capitals and spaces around it are fine.
        let response = send(
            app(state.clone()),
            delete(Some(ada.clone()), " Ada@Example.ca "),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert!(
            response.headers()[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        assert_eq!(
            send(app(state.clone()), get_me(Some(&ada))).await.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(app(state.clone()), get_me(Some(&grace)))
                .await
                .status(),
            StatusCode::OK
        );
        let left: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM users), (SELECT count(*) FROM sessions),
                    (SELECT count(*) FROM profiles)",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(left, (1, 1, 1));
        // The address can be used again.
        sign_up_ok(&state, "ada@example.ca").await;
        db.drop_schema().await;
    }

    #[test]
    fn session_cookie_is_read_among_other_cookies_only_in_its_shape() {
        let token = "b".repeat(64);
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("theme=dark; {COOKIE}={token}; x=1")).unwrap(),
        );
        assert_eq!(session_cookie(&headers), Some(token.clone()));
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("session=bbbb; x=1"),
        );
        assert_eq!(session_cookie(&headers), None);
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("{COOKIE}={}", "B".repeat(64))).unwrap(),
        );
        assert_eq!(session_cookie(&headers), None);
    }
}
