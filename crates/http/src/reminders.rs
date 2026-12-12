//! Emails to candidates, all written to the outbox as `held`, all under one switch
//! (`profiles.reminders`).
//!
//! Reminders (objective 12, LOG #73): one after 3 days away, one after 7, then none until the
//! person comes back (a visit sets `users.reminders_sent` back to 0). Each shows the roles
//! found while they were away.
//!
//! The summary (LOG #83): every two weeks, for a person who is using the app (seen in the last
//! 3 days, so the reminders have not started), the roles found since the last summary. Two
//! weeks with nothing new send nothing.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use notify::{MatchLine, Reminder};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::db;
use crate::error::ApiError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    reminders: bool,
}

/// `PUT /api/v1/me/email`: turns the reminders on or off.
pub async fn choice(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(choice): Json<Choice>,
) -> Result<StatusCode, ApiError> {
    let mut transaction = db::as_user(&state.pool, user.id).await.map_err(database)?;
    sqlx::query(
        "INSERT INTO profiles (user_id, reminders) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET reminders = $2",
    )
    .bind(user.id)
    .bind(choice.reminders)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Who gets a reminder now, and which: away 3 to 7 days with none sent (the first), or away
/// 7 days or more with fewer than two sent (the last; a missed first is not sent late).
pub async fn due(pool: &sqlx::PgPool) -> Result<Vec<(Uuid, Reminder)>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let rows: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT u.id, u.last_seen_at <= now() - interval '7 days'
         FROM users u JOIN profiles p ON p.user_id = u.id
         WHERE p.completed_at IS NOT NULL AND p.reminders AND u.last_seen_at IS NOT NULL
           AND ((u.reminders_sent = 0 AND u.last_seen_at <= now() - interval '3 days'
                 AND u.last_seen_at > now() - interval '7 days')
             OR (u.reminders_sent < 2 AND u.last_seen_at <= now() - interval '7 days'))
         ORDER BY u.id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(rows
        .into_iter()
        .map(|(id, week)| {
            (
                id,
                if week {
                    Reminder::Last
                } else {
                    Reminder::First
                },
            )
        })
        .collect())
}

/// The person's address and their open matches made after `since`, best first.
async fn found_since(
    transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    user: Uuid,
    since: Since,
) -> Result<(String, Vec<MatchLine>), sqlx::Error> {
    let to: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(&mut **transaction)
        .await?;
    let found: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT j.title, j.employer, m.reason FROM matches m
         JOIN jobs j ON j.id = m.job_id JOIN users u ON u.id = m.user_id
         WHERE m.user_id = $1 AND m.current AND m.reason IS NOT NULL AND j.closed_at IS NULL
           AND m.dismissed_at IS NULL
           AND m.created_at > CASE WHEN $2 THEN u.last_seen_at
                                   ELSE coalesce(u.summary_sent_at, u.created_at) END
         ORDER BY m.rank",
    )
    .bind(user)
    .bind(since == Since::LastVisit)
    .fetch_all(&mut **transaction)
    .await?;
    let lines = found
        .into_iter()
        .map(|(title, employer, reason)| MatchLine {
            title,
            employer,
            reason,
        })
        .collect();
    Ok((to, lines))
}

/// From when an email counts what was found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Since {
    LastVisit,
    LastSummary,
}

/// A new message's stop token and the link that carries it: random, from the database's
/// strong source, and stored with the message by `put_in_outbox`.
async fn stop_link(
    transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    app_url: &str,
) -> Result<(Uuid, String), sqlx::Error> {
    let token: Uuid = sqlx::query_scalar("SELECT gen_random_uuid()")
        .fetch_one(&mut **transaction)
        .await?;
    Ok((token, format!("{app_url}/stop/{token}")))
}

async fn put_in_outbox(
    transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    user: Uuid,
    kind: &str,
    email: &notify::Email,
    stop_token: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO emails (user_id, to_address, kind, subject, body, stop_token)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user)
    .bind(&email.to)
    .bind(kind)
    .bind(&email.subject)
    .bind(&email.text)
    .bind(stop_token)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

/// The person a stop link belongs to and whether their emails are on; `None` for a token no
/// email carries.
async fn stopped_for(
    transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    token: Uuid,
) -> Result<Option<(Uuid, bool)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT e.user_id, coalesce(p.reminders, true) FROM emails e
         LEFT JOIN profiles p ON p.user_id = e.user_id
         WHERE e.stop_token = $1 AND e.user_id IS NOT NULL",
    )
    .bind(token)
    .fetch_optional(&mut **transaction)
    .await
}

/// `GET /api/v1/emails/stop/{token}`: whether the emails a stop link belongs to are still on
/// (`{"on": bool}`), so the page can ask before stopping them. Changes nothing: a mail
/// scanner that follows links stops nothing. 404 for a link no email carries.
pub async fn stop_state(
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let found = stopped_for(&mut transaction, token)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    let (_, on) = found.ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "on": on })))
}

/// `POST /api/v1/emails/stop/{token}`: stops every email to the person the link belongs to,
/// without signing in (spec 12). Also the one-click address a sending provider can give mail
/// programs (RFC 8058), so it takes no body. Saying it twice is the same as once; they turn
/// emails back on in their settings.
pub async fn stop(
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    let (user, _) = stopped_for(&mut transaction, token)
        .await
        .map_err(database)?
        .ok_or_else(ApiError::not_found)?;
    sqlx::query(
        "INSERT INTO profiles (user_id, reminders) VALUES ($1, false)
         ON CONFLICT (user_id) DO UPDATE SET reminders = false",
    )
    .bind(user)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(Json(json!({ "on": false })))
}

/// Writes one reminder to the outbox and counts it.
pub async fn send(
    state: &AppState,
    user: Uuid,
    which: Reminder,
    app_url: &str,
) -> Result<bool, sqlx::Error> {
    let number: i16 = match which {
        Reminder::First => 1,
        Reminder::Last => 2,
    };
    let mut transaction = db::as_user(&state.pool, user).await?;
    // Claimed before it is written: a second sender at the same moment waits for this one
    // and then finds the reminder already sent, so a person never gets it twice.
    let claimed: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM users WHERE id = $1 AND reminders_sent < $2 FOR UPDATE")
            .bind(user)
            .bind(number)
            .fetch_optional(&mut *transaction)
            .await?;
    if claimed.is_none() {
        transaction.commit().await?;
        return Ok(false);
    }
    let (to, lines) = found_since(&mut transaction, user, Since::LastVisit).await?;
    let (token, stop_url) = stop_link(&mut transaction, app_url).await?;
    let email = notify::reminder(&to, which, &lines, app_url, &stop_url);
    put_in_outbox(&mut transaction, user, which.kind(), &email, token).await?;
    sqlx::query("UPDATE users SET reminders_sent = $2 WHERE id = $1")
        .bind(user)
        .bind(number)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(true)
}

/// The `emails.kind` of the summary.
pub const SUMMARY_KIND: &str = "summary_2_weeks";

/// Who is due a summary: using the app (seen in the last 3 days), emails on, and two weeks
/// since the last summary (or since signing up).
pub async fn summaries_due(pool: &sqlx::PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let users: Vec<Uuid> = sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN profiles p ON p.user_id = u.id
         WHERE p.completed_at IS NOT NULL AND p.reminders
           AND u.last_seen_at > now() - interval '3 days'
           AND coalesce(u.summary_sent_at, u.created_at) <= now() - interval '14 days'
         ORDER BY u.id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(users)
}

/// Writes the summary to the outbox when the two weeks found something, and starts the next
/// two weeks either way. Answers whether an email was written.
pub async fn send_summary(
    state: &AppState,
    user: Uuid,
    app_url: &str,
) -> Result<bool, sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    // Claimed first, as a reminder is: two senders at once write one summary.
    let claimed: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM users WHERE id = $1
           AND coalesce(summary_sent_at, created_at) <= now() - interval '14 days' FOR UPDATE",
    )
    .bind(user)
    .fetch_optional(&mut *transaction)
    .await?;
    if claimed.is_none() {
        transaction.commit().await?;
        return Ok(false);
    }
    let (to, lines) = found_since(&mut transaction, user, Since::LastSummary).await?;
    if !lines.is_empty() {
        let (token, stop_url) = stop_link(&mut transaction, app_url).await?;
        let email = notify::summary(&to, &lines, app_url, &stop_url);
        put_in_outbox(&mut transaction, user, SUMMARY_KIND, &email, token).await?;
    }
    sqlx::query("UPDATE users SET summary_sent_at = now() WHERE id = $1")
        .bind(user)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(!lines.is_empty())
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, header};
    use serde_json::json;

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, ready, signed_up};
    use crate::test_support::send as request;

    async fn away(db: &TestDb, user: Uuid, days: i32) {
        sqlx::query(
            "UPDATE users SET last_seen_at = now() - make_interval(days => $2) WHERE id = $1",
        )
        .bind(user)
        .bind(days)
        .execute(&db.admin)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn reminders_come_after_three_days_and_seven_then_never() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        assert!(due(&db.pool).await.unwrap().is_empty(), "just signed up");

        // Found while away: a match made after the last visit.
        away(&db, ada, 4).await;
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        crate::matching::run_for(&state, ada).await.unwrap();
        assert_eq!(due(&db.pool).await.unwrap(), [(ada, Reminder::First)]);
        send(&state, ada, Reminder::First, "https://app.example")
            .await
            .unwrap();
        assert!(due(&db.pool).await.unwrap().is_empty(), "one per stage");

        away(&db, ada, 8).await;
        assert_eq!(due(&db.pool).await.unwrap(), [(ada, Reminder::Last)]);
        send(&state, ada, Reminder::Last, "https://app.example")
            .await
            .unwrap();
        away(&db, ada, 30).await;
        assert!(due(&db.pool).await.unwrap().is_empty(), "then never");

        let sent: Vec<(String, String, String)> =
            sqlx::query_as("SELECT kind, subject, status FROM emails ORDER BY created_at")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            sent[0],
            (
                "reminder_3_days".into(),
                "1 role fits you, and it's waiting".into(),
                "held".into()
            )
        );
        assert_eq!(sent[1].0, "reminder_7_days");

        // Coming back starts the count again; turning reminders off stops them.
        let me = Request::get("/api/v1/me")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap();
        request(crate::with_middleware(crate::routes(state.clone())), me).await;
        let (count,): (i16,) = sqlx::query_as("SELECT reminders_sent FROM users")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(count, 0);
        let off = Request::put("/api/v1/me/email")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{\"reminders\": false}"))
            .unwrap();
        let response = request(crate::with_middleware(crate::routes(state.clone())), off).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        away(&db, ada, 4).await;
        assert!(due(&db.pool).await.unwrap().is_empty(), "turned off");
        db.drop_schema().await;
    }

    async fn stop_of(db: &TestDb, person: Uuid) -> (String, Uuid) {
        sqlx::query_as("SELECT body, stop_token FROM emails WHERE user_id = $1")
            .bind(person)
            .fetch_one(&db.admin)
            .await
            .unwrap()
    }

    async fn emails_on(db: &TestDb, person: Uuid) -> bool {
        sqlx::query_scalar("SELECT reminders FROM profiles WHERE user_id = $1")
            .bind(person)
            .fetch_one(&db.admin)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn every_email_carries_its_own_stop_link_which_works_without_signing_in() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        let (_, bob) = signed_up(&state, "bob@example.ca").await;
        for person in [ada, bob] {
            ready(&db, person, "citizen_pr").await;
            away(&db, person, 4).await;
        }
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        for person in [ada, bob] {
            crate::matching::run_for(&state, person).await.unwrap();
            assert!(
                send(&state, person, Reminder::First, "https://app.example")
                    .await
                    .unwrap()
            );
        }
        let (body, token) = stop_of(&db, ada).await;
        // The link is in the text, ends the message's footer, and is the message's own.
        assert!(
            body.ends_with(&format!(
                "To stop these emails: https://app.example/stop/{token}\n"
            )),
            "{body}"
        );
        let (_, other) = stop_of(&db, bob).await;
        assert_ne!(token, other);

        let ask = |method: &'static str, token: String| {
            let state = state.clone();
            async move {
                let response = request(
                    crate::with_middleware(crate::routes(state)),
                    Request::builder()
                        .method(method)
                        .uri(format!("/api/v1/emails/stop/{token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
                let status = response.status().as_u16();
                (status, crate::test_support::body_json(response).await)
            }
        };
        // Looking at the link, as a mail scanner does, stops nothing; no cookie is needed.
        assert_eq!(
            ask("GET", token.to_string()).await,
            (200, json!({ "on": true }))
        );
        assert!(emails_on(&db, ada).await);
        // Stopping: Ada's emails only, and saying it twice is the same as once.
        assert_eq!(
            ask("POST", token.to_string()).await,
            (200, json!({ "on": false }))
        );
        assert_eq!(
            ask("POST", token.to_string()).await,
            (200, json!({ "on": false }))
        );
        assert!(!emails_on(&db, ada).await);
        assert!(emails_on(&db, bob).await);
        assert_eq!(
            ask("GET", token.to_string()).await,
            (200, json!({ "on": false }))
        );
        // No reminder is due for her any more.
        away(&db, ada, 8).await;
        assert!(
            !due(&db.pool)
                .await
                .unwrap()
                .iter()
                .any(|(person, _)| *person == ada)
        );
        // A link no email carries, or one that is not a token, is not found.
        assert_eq!(ask("POST", Uuid::now_v7().to_string()).await.0, 404);
        assert_eq!(ask("GET", "not-a-token".to_owned()).await.0, 400);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_summary_comes_every_two_weeks_to_people_using_the_app() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        let signed_up_days_ago = |days: i32| {
            sqlx::query("UPDATE users SET created_at = now() - make_interval(days => $1)")
                .bind(days)
                .execute(&db.admin)
        };
        assert!(summaries_due(&db.pool).await.unwrap().is_empty(), "new");
        signed_up_days_ago(13).await.unwrap();
        assert!(summaries_due(&db.pool).await.unwrap().is_empty(), "13 days");
        signed_up_days_ago(15).await.unwrap();
        assert_eq!(summaries_due(&db.pool).await.unwrap(), [ada]);

        // Two weeks that found nothing: no email, and the next two weeks start.
        assert!(
            !send_summary(&state, ada, "https://app.example")
                .await
                .unwrap()
        );
        assert!(summaries_due(&db.pool).await.unwrap().is_empty());
        let emails: i64 = sqlx::query_scalar("SELECT count(*) FROM emails")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(emails, 0);

        // Two weeks later, with a role found since: one summary.
        sqlx::query("UPDATE users SET summary_sent_at = now() - interval '14 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        crate::matching::run_for(&state, ada).await.unwrap();
        assert_eq!(summaries_due(&db.pool).await.unwrap(), [ada]);
        assert!(
            send_summary(&state, ada, "https://app.example")
                .await
                .unwrap()
        );
        let sent: (String, String, String) =
            sqlx::query_as("SELECT kind, subject, status FROM emails")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            sent,
            (
                SUMMARY_KIND.into(),
                "Your two weeks: 1 new role fits you".into(),
                "held".into()
            )
        );
        assert!(summaries_due(&db.pool).await.unwrap().is_empty(), "sent");

        // Away for 4 days: the reminders take over, and no summary is due.
        sqlx::query("UPDATE users SET summary_sent_at = now() - interval '20 days'")
            .execute(&db.admin)
            .await
            .unwrap();
        away(&db, ada, 4).await;
        assert!(summaries_due(&db.pool).await.unwrap().is_empty(), "away");
        assert_eq!(due(&db.pool).await.unwrap(), [(ada, Reminder::First)]);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_week_away_with_no_first_reminder_gets_only_the_last() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        away(&db, ada, 9).await;
        assert_eq!(due(&db.pool).await.unwrap(), [(ada, Reminder::Last)]);
        send(&state, ada, Reminder::Last, "https://app.example")
            .await
            .unwrap();
        let subject: String = sqlx::query_scalar("SELECT subject FROM emails")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(subject, "One last check-in from your agent");
        db.drop_schema().await;
    }
}
