//! "Report this posting" (spec 4 and 12; the switch is on by default): a person tells oria
//! that a role looks wrong. The report is kept for the operator, who reads them with
//! `app reports`; nothing is shown to the employer and nothing is taken down by itself.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::accounts::{CurrentUser, database};
use crate::config::Config;
use crate::db;
use crate::error::ApiError;

/// Why a posting is reported, in the words the screen offers.
pub const REASONS: [&str; 5] = ["scam", "discriminates", "not_open", "misleading", "other"];

/// How many postings one person may report in a day. A person with a real reason reports a
/// few; more than this is a script.
const PER_DAY: i64 = 20;

/// The most a person may write about what is wrong.
const DETAILS: usize = 1_000;

/// The words with every control character (line breaks, escape sequences) made a space.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `POST /api/v1/jobs/{id}/report` with `{"reason": .., "details": ..}`. `id` is the role's
/// id (`jobs.id`) or, for a role an employer posted here, the posting's own id, as the role
/// page uses. A person reports a role once; reporting it again changes their report.
pub async fn report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let reason = body["reason"].as_str().unwrap_or("");
    if !REASONS.contains(&reason) {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_reason",
            "Choose what is wrong with the posting.",
        ));
    }
    let details: String = match &body["details"] {
        Value::Null => String::new(),
        // Control characters are dropped: the words are printed in the operator's terminal,
        // where an escape sequence could rewrite or hide the lines above (`app reports`).
        Value::String(text) => clean(text.trim()),
        _ => {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_details",
                "Say what is wrong in words.",
            ));
        }
    };
    if details.chars().count() > DETAILS {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_details",
            "Keep it under 1,000 characters.",
        ));
    }
    let mut transaction = db::as_system(&state.pool).await.map_err(database)?;
    // A role reported is a role in the index: a posting still in draft has none and is not
    // found, like every other way of asking for it.
    let job: Option<Uuid> = sqlx::query_scalar(
        "SELECT coalesce(
           (SELECT job_id FROM employer_postings WHERE id = $1 AND job_id IS NOT NULL),
           (SELECT id FROM jobs WHERE id = $1))",
    )
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    let Some(job) = job else {
        return Err(ApiError::not_found());
    };
    // Counted under the person's own lock, so twenty requests at once cannot all pass.
    db::one_at_a_time(&mut transaction, db::OneAtATime::Reports, user.id)
        .await
        .map_err(database)?;
    let today: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM posting_reports
         WHERE user_id = $1 AND updated_at > now() - interval '1 day' AND job_id <> $2",
    )
    .bind(user.id)
    .bind(job)
    .fetch_one(&mut *transaction)
    .await
    .map_err(database)?;
    if today >= PER_DAY {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_reports",
            "You have reported many postings today. Try again tomorrow.",
        ));
    }
    sqlx::query(
        "INSERT INTO posting_reports (user_id, job_id, reason, details) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, job_id) DO UPDATE SET reason = EXCLUDED.reason, details = EXCLUDED.details",
    )
    .bind(user.id)
    .bind(job)
    .bind(reason)
    .bind(&details)
    .execute(&mut *transaction)
    .await
    .map_err(database)?;
    transaction.commit().await.map_err(database)?;
    Ok((StatusCode::CREATED, Json(json!({ "reported": true }))))
}

/// The reports, one line a role, the roles most reported first: how many people, for which
/// reasons, and the role. What each person wrote follows, without who wrote it.
pub async fn listed(pool: &sqlx::PgPool) -> Result<Vec<String>, sqlx::Error> {
    let mut transaction = db::as_system(pool).await?;
    let rows: Vec<(String, String, String, i64, String, Vec<String>)> = sqlx::query_as(
        "SELECT j.title, j.employer, j.url, count(*), string_agg(DISTINCT r.reason, ', '),
                array_remove(array_agg(r.details ORDER BY r.updated_at DESC), '')
         FROM posting_reports r JOIN jobs j ON j.id = r.job_id
         GROUP BY j.id, j.title, j.employer, j.url
         ORDER BY count(*) DESC, max(r.updated_at) DESC",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let mut lines = Vec::new();
    for (title, employer, url, people, reasons, written) in rows {
        // Every part is cleaned: a role's title, employer and link come from employers and job
        // boards, and an escape sequence in one could rewrite the lines around it.
        lines.push(format!(
            "{people} reported {} at {} ({}): {}",
            clean(&title),
            clean(&employer),
            clean(&reasons),
            clean(&url)
        ));
        lines.extend(
            written
                .iter()
                // Clean at intake; cleaned again here, for a row written another way.
                .map(|text| format!("    {}", clean(text))),
        );
    }
    Ok(lines)
}

/// `app reports`: prints the reports for the operator.
pub async fn cli() -> Result<(), String> {
    let url = Config::database_url_from_env().map_err(|error| error.to_string())?;
    let lines = listed(&db::pool(&url)?)
        .await
        .map_err(|error| format!("the database refused: {error}"))?;
    if lines.is_empty() {
        println!("app: no posting has been reported");
    }
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, signed_up};
    use crate::test_support::call;

    async fn a_role(db: &TestDb, title: &str) -> Uuid {
        posting(db, title, "Northwind", json!({})).await
    }

    #[tokio::test]
    async fn a_posting_is_reported_once_per_person_kept_from_the_employer_and_listed_for_the_operator()
     {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, _) = signed_up(&state, "ada@example.ca").await;
        let (bob, bob_id) = signed_up(&state, "bob@example.ca").await;
        let role = a_role(&db, "Data Analyst").await;
        let path = format!("/api/v1/jobs/{role}/report");

        // What is wrong must be one of the reasons on the screen, and said in words.
        for (body, code) in [
            (json!({}), "invalid_reason"),
            (json!({ "reason": "boring" }), "invalid_reason"),
            (json!({ "reason": "scam", "details": 7 }), "invalid_details"),
            (
                json!({ "reason": "scam", "details": "x".repeat(1_001) }),
                "invalid_details",
            ),
        ] {
            let (status, answer) = call(&state, &ada, "POST", &path, Some(body)).await;
            assert_eq!(
                (status, answer["error"]["code"].as_str()),
                (422, Some(code))
            );
        }
        // A role that does not exist is not found, and a person who is not signed in is refused.
        let (status, _) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/jobs/{}/report", Uuid::now_v7()),
            Some(json!({ "reason": "scam" })),
        )
        .await;
        assert_eq!(status, 404);
        let (status, _) = call(&state, "", "POST", &path, Some(json!({ "reason": "scam" }))).await;
        assert_eq!(status, 401);

        // Reported twice by Ada: one report, the second word kept. Bob's is his own.
        for (cookie, reason, details) in [
            (&ada, "scam", "Asks for a fee to apply."),
            // An escape sequence that would clear the operator's screen is dropped.
            (
                &ada,
                "misleading",
                " The pay is not\u{1b}[2J what the page says.\r ",
            ),
            (&bob, "scam", ""),
        ] {
            let (status, answer) = call(
                &state,
                cookie,
                "POST",
                &path,
                Some(json!({ "reason": reason, "details": details })),
            )
            .await;
            assert_eq!((status, answer), (201, json!({ "reported": true })));
        }
        let kept: Vec<(String, String)> =
            sqlx::query_as("SELECT reason, details FROM posting_reports ORDER BY details DESC")
                .fetch_all(&db.admin)
                .await
                .unwrap();
        assert_eq!(
            kept,
            [
                (
                    "misleading".into(),
                    "The pay is not [2J what the page says.".into()
                ),
                ("scam".into(), String::new())
            ]
        );
        // Each person sees only their own report: row-level security.
        let mut as_bob = db::as_user(&db.pool, bob_id).await.unwrap();
        let seen: i64 = sqlx::query_scalar("SELECT count(*) FROM posting_reports")
            .fetch_one(&mut *as_bob)
            .await
            .unwrap();
        assert_eq!(seen, 1);
        drop(as_bob);

        // The operator's list: the role, how many people, the reasons, the words without names.
        let lines = listed(&db.pool).await.unwrap();
        assert_eq!(
            lines,
            [
                "2 reported Data Analyst at Northwind (misleading, scam): https://example.invalid/job".to_owned(),
                "    The pay is not [2J what the page says.".to_owned(),
            ]
        );
        // A title that would erase its own line in the operator's terminal prints as text.
        sqlx::query("UPDATE jobs SET title = 'Analyst' || chr(27) || '[2K' || chr(13), employer = 'North' || chr(7) || 'wind'")
            .execute(&db.admin)
            .await
            .unwrap();
        let line = listed(&db.pool).await.unwrap().remove(0);
        assert_eq!(
            line,
            "2 reported Analyst [2K  at North wind (misleading, scam): https://example.invalid/job"
        );
        assert!(!line.chars().any(char::is_control));
        // Never who reported it.
        assert!(!lines.join("\n").contains('@'));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn twenty_reports_a_day_and_twenty_at_once_cannot_pass_the_limit() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (ada, _) = signed_up(&state, "ada@example.ca").await;
        let mut roles = Vec::new();
        for n in 0..(PER_DAY + 5) {
            roles.push(a_role(&db, &format!("Role {n}")).await);
        }
        let mut all = tokio::task::JoinSet::new();
        for role in roles.clone() {
            let (state, ada) = (state.clone(), ada.clone());
            all.spawn(async move {
                call(
                    &state,
                    &ada,
                    "POST",
                    &format!("/api/v1/jobs/{role}/report"),
                    Some(json!({ "reason": "scam" })),
                )
                .await
                .0
            });
        }
        let mut answers = Vec::new();
        while let Some(done) = all.join_next().await {
            answers.push(done.unwrap());
        }
        assert_eq!(
            answers.iter().filter(|&&status| status == 201).count() as i64,
            PER_DAY
        );
        assert_eq!(answers.iter().filter(|&&status| status == 429).count(), 5);
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM posting_reports")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(kept, PER_DAY);
        // A role already reported can still be changed on a full day.
        let reported: Uuid = sqlx::query_scalar("SELECT job_id FROM posting_reports LIMIT 1")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        let (status, _) = call(
            &state,
            &ada,
            "POST",
            &format!("/api/v1/jobs/{reported}/report"),
            Some(json!({ "reason": "other" })),
        )
        .await;
        assert_eq!(status, 201);
        db.drop_schema().await;
    }
}
