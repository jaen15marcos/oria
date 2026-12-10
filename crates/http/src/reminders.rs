//! Reminders (objective 12, LOG #73): one email after 3 days away, one after 7, then none
//! until the person comes back (a visit sets `users.reminders_sent` back to 0). Each shows
//! the roles found while they were away. Written to the outbox as `held`.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use notify::{MatchLine, Reminder};
use serde::Deserialize;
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

/// Writes one reminder to the outbox and counts it.
pub async fn send(
    state: &AppState,
    user: Uuid,
    which: Reminder,
    app_url: &str,
) -> Result<(), sqlx::Error> {
    let mut transaction = db::as_user(&state.pool, user).await?;
    let to: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
    let found: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT j.title, j.employer, m.reason FROM matches m
         JOIN jobs j ON j.id = m.job_id JOIN users u ON u.id = m.user_id
         WHERE m.user_id = $1 AND m.current AND m.reason IS NOT NULL AND j.closed_at IS NULL
           AND m.created_at > u.last_seen_at
         ORDER BY m.rank",
    )
    .bind(user)
    .fetch_all(&mut *transaction)
    .await?;
    let lines: Vec<MatchLine> = found
        .into_iter()
        .map(|(title, employer, reason)| MatchLine {
            title,
            employer,
            reason,
        })
        .collect();
    let email = notify::reminder(&to, which, &lines, app_url, &format!("{app_url}/settings"));
    sqlx::query(
        "INSERT INTO emails (user_id, to_address, kind, subject, body) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user)
    .bind(&email.to)
    .bind(which.kind())
    .bind(&email.subject)
    .bind(&email.text)
    .execute(&mut *transaction)
    .await?;
    sqlx::query("UPDATE users SET reminders_sent = $2 WHERE id = $1")
        .bind(user)
        .bind(match which {
            Reminder::First => 1_i16,
            Reminder::Last => 2_i16,
        })
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await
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
