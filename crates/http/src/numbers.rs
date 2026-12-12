//! The owner's funnel (spec 13): how many visits, sign-ups, questions finished, applications
//! sent and interviews there were, and the one number above the rest, interviews per
//! application sent. Counted by day in `funnel_days`, with no person and no address in it:
//! the database counts each change where it happens (migration 0034), and the first page
//! counts a visit here. The operator reads them with `app numbers`.

use axum::extract::State;
use axum::http::StatusCode;

use crate::AppState;
use crate::accounts::database;
use crate::config::Config;
use crate::db;
use crate::error::ApiError;

/// The steps, in the order a person takes them, with the words the operator reads.
pub const STEPS: [(&str, &str); 6] = [
    ("visit", "visits to the first page"),
    ("sign_up", "sign-ups"),
    ("questions_finished", "questions finished"),
    (
        "first_application_sent",
        "people who sent a first application",
    ),
    ("application_sent", "applications sent"),
    ("interview", "applications that led to an interview"),
];

/// `POST /api/v1/visit`: counts one visit to the first page. No body, no cookie, nothing kept
/// about who visited; at most `limits::VISITS` an hour from one address. 204.
pub async fn visit(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    sqlx::query("SELECT app_count('visit')")
        .execute(&mut *transaction)
        .await
        .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The funnel over the last `days` days, one line a step, then the share of applications sent
/// that led to an interview, then sign-ups by where they came from.
pub async fn listed(pool: &sqlx::PgPool, days: i32) -> Result<Vec<String>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let counts: Vec<(String, i64)> = sqlx::query_as(
        "SELECT event, sum(count)::bigint FROM funnel_days
         WHERE day > (now() AT TIME ZONE 'UTC')::date - $1 GROUP BY event",
    )
    .bind(days)
    .fetch_all(&mut *transaction)
    .await?;
    let sources: Vec<(String, i64)> = sqlx::query_as(
        "SELECT coalesce(channel, '(no tag)') || ' / ' || coalesce(heard_from, '(no answer)'), count(*)
         FROM users WHERE created_at > now() - make_interval(days => $1)
         GROUP BY 1 ORDER BY 2 DESC, 1",
    )
    .bind(days)
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let of = |event: &str| {
        counts
            .iter()
            .find(|(found, _)| found == event)
            .map_or(0, |(_, count)| *count)
    };
    let mut lines = vec![format!("The last {days} days:")];
    lines.extend(
        STEPS
            .iter()
            .map(|(event, words)| format!("  {:>7}  {words}", of(event))),
    );
    let (interviews, sent) = (of("interview"), of("application_sent"));
    lines.push(if sent == 0 {
        "Interviews per application sent: none sent yet".to_owned()
    } else {
        format!(
            "Interviews per application sent: {interviews} of {sent} ({:.0}%)",
            interviews as f64 * 100.0 / sent as f64
        )
    });
    if !sources.is_empty() {
        lines.push("Sign-ups by link tag / answer:".to_owned());
        lines.extend(
            sources
                .iter()
                .map(|(source, count)| format!("  {count:>7}  {source}")),
        );
    }
    Ok(lines)
}

/// `app numbers [days]`: prints the funnel for the operator (28 days unless said).
pub async fn cli(args: &[String]) -> Result<(), String> {
    let days = match args {
        [] => 28,
        [days] => days
            .parse::<i32>()
            .ok()
            .filter(|days| (1..=3660).contains(days))
            .ok_or("usage: app numbers [days, 1 to 3660]")?,
        _ => return Err("usage: app numbers [days, 1 to 3660]".to_owned()),
    };
    let url = Config::database_url_from_env().map_err(|error| error.to_string())?;
    let lines = listed(&db::pool(&url)?, days)
        .await
        .map_err(|error| format!("the database refused: {error}"))?;
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, ready, signed_up};
    use crate::test_support::call;

    async fn counted(db: &TestDb) -> Vec<(String, i64)> {
        sqlx::query_as("SELECT event, count FROM funnel_days ORDER BY event")
            .fetch_all(&db.admin)
            .await
            .unwrap()
    }

    async fn matched(db: &TestDb, user: Uuid, title: &str) -> Uuid {
        let job = posting(db, title, "Northwind", json!({})).await;
        sqlx::query(
            "INSERT INTO matches (user_id, job_id, profile_version, rank, reason) VALUES ($1, $2, 1, 0, 'Fits.')",
        )
        .bind(user)
        .bind(job)
        .execute(&db.admin)
        .await
        .unwrap();
        job
    }

    #[tokio::test]
    async fn each_step_of_the_funnel_is_counted_once_where_it_happens_and_names_nobody() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        // A visit: no cookie needed, nothing kept but the count.
        let response = crate::test_support::send(
            crate::with_middleware(crate::routes(state.clone())),
            axum::http::Request::post("/api/v1/visit")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), 204);
        let (cookie, ada) = signed_up(&state, "ada@example.ca").await;
        let (_, bob) = signed_up(&state, "bob@example.ca").await;
        // Finishing the questions counts once, however often the answers change after.
        ready(&db, ada, "citizen_pr").await;
        sqlx::query("UPDATE profiles SET completed_at = now() WHERE user_id = $1")
            .bind(ada)
            .execute(&db.admin)
            .await
            .unwrap();
        // Applications are on for everyone (migration 0022): the flags are read once.
        state.flags.refresh(&db.admin).await;
        let first = matched(&db, ada, "Analyst").await;
        let second = matched(&db, ada, "Scientist").await;
        let stage = |job: Uuid, stage: &'static str| {
            let (state, cookie) = (state.clone(), cookie.clone());
            async move {
                let (status, _) = call(
                    &state,
                    &cookie,
                    "PUT",
                    &format!("/api/v1/applications/{job}"),
                    Some(json!({ "stage": stage })),
                )
                .await;
                assert_eq!(status, 200);
            }
        };
        // Prepared is not sent; sent, then moved back and on again, is one application sent.
        stage(first, "prepared").await;
        stage(first, "sent").await;
        stage(first, "prepared").await;
        stage(first, "interview").await;
        stage(first, "offer").await;
        // Straight to an interview: sent and an interview, but not a first application.
        stage(second, "interview").await;
        let _ = bob;
        let finished: i64 =
            sqlx::query_scalar("SELECT count(*) FROM profiles WHERE completed_at IS NOT NULL")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            counted(&db).await,
            [
                ("application_sent".to_owned(), 2),
                ("first_application_sent".to_owned(), 1),
                ("interview".to_owned(), 2),
                ("questions_finished".to_owned(), finished),
                ("sign_up".to_owned(), 2),
                ("visit".to_owned(), 1),
            ]
        );
        // The table holds days, steps and counts: nothing that could name a person.
        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns
             WHERE table_schema = current_schema() AND table_name = 'funnel_days' ORDER BY 1",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap();
        assert_eq!(columns, ["count", "day", "event"]);

        let lines = listed(&db.pool, 28).await.unwrap();
        assert!(
            lines.contains(&"Interviews per application sent: 2 of 2 (100%)".to_owned()),
            "{lines:?}"
        );
        assert!(
            lines.contains(&format!("  {:>7}  sign-ups", 2)),
            "{lines:?}"
        );
        assert!(
            lines.contains(&format!("  {:>7}  (no tag) / (no answer)", 2)),
            "{lines:?}"
        );
        assert!(!lines.join("\n").contains('@'));
        db.drop_schema().await;
    }

    #[test]
    fn the_command_takes_a_number_of_days_or_none() {
        let refused = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(cli(&args))
                .unwrap_err()
        };
        for args in [&["0"][..], &["many"], &["7", "8"], &["99999"]] {
            assert!(refused(args).starts_with("usage: app numbers"), "{args:?}");
        }
    }
}
