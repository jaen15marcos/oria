//! The `worker` mode (spec 7.1): reads the job boards every few hours, retries CVs that
//! waited for a model, and runs matching once a day for each active candidate, then puts
//! the reminders of people who have been away and the two-week summaries in the outbox. One
//! tick a minute; every step is safe to run twice.

use std::time::{Duration, Instant};

use crate::AppState;
use crate::config::{Models, WorkerConfig};
use crate::{ai_ledger, cv, db, jobs_index, matching, reminders};

/// Builds the gateway from the model settings.
pub fn gateway(pool: sqlx::PgPool, models: &Models) -> ai::Gateway {
    let routes = ai_ledger::Routes {
        anthropic_base_url: models.anthropic_base_url.clone(),
        anthropic_api_key: models.anthropic_api_key.clone(),
        route2_url: models.model_route2_url.clone(),
        route2_key: models.model_route2_key.clone(),
        route2_model_prefix: models.model_route2_prefix.clone(),
    };
    let ceilings = ai::Ceilings {
        user_daily_usd: models.ai_user_daily_usd,
        product_monthly_usd: models.ai_product_monthly_usd,
    };
    ai_ledger::gateway(pool, routes, ceilings)
}

/// What one tick did, for the log and the tests.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub boards_read: bool,
    pub cvs_retried: usize,
    pub runs: usize,
    pub emails: usize,
}

/// One pass of the worker. `boards_due` says whether the boards are read this time.
pub async fn tick(
    state: &AppState,
    reader: &jobs::Reader,
    boards_due: bool,
    public_url: &str,
    aggregator: Option<&jobs::adzuna::Keys>,
) -> Result<Tick, sqlx::Error> {
    let mut done = Tick::default();
    if boards_due {
        jobs_index::seed(&state.pool, jobs::companies()).await?;
        jobs_index::refresh(&state.pool, reader).await?;
        if let Some(keys) = aggregator {
            jobs_index::refresh_aggregator(&state.pool, reader, keys).await?;
        }
        done.boards_read = true;
    }
    // A role an employer posted comes off the board the day after its last day to apply.
    crate::employers::close_expired(&state.pool).await?;
    for (user, document) in cv::queued(&state.pool, 20).await? {
        cv::read(state, user, document).await;
        done.cvs_retried += 1;
    }
    for user in matching::due(&state.pool).await? {
        match matching::run_for(state, user).await {
            Ok(_) => {
                done.runs += 1;
            }
            Err(_) => tracing::error!(alert = true, user = %user, "a matching run failed"),
        }
    }
    for (user, which) in reminders::due(&state.pool).await? {
        reminders::send(state, user, which, public_url).await?;
        done.emails += 1;
    }
    for user in reminders::summaries_due(&state.pool).await? {
        if reminders::send_summary(state, user, public_url).await? {
            done.emails += 1;
        }
    }
    Ok(done)
}

/// Runs until SIGTERM or SIGINT.
pub async fn work(config: &WorkerConfig) -> Result<(), String> {
    let pool = db::pool(&config.database_url)?;
    let state = AppState::with_gateway(pool.clone(), gateway(pool, &config.models));
    let reader = std::sync::Arc::new(jobs::Reader::default());
    let mut stop = Box::pin(
        crate::stop_signal().map_err(|error| format!("cannot wait for a stop signal: {error}"))?,
    );
    crate::logging::init();
    tracing::info!("worker started");
    let every = Duration::from_secs(config.boards_every_hours.get() * 3_600);
    let mut boards_read: Option<Instant> = None;
    loop {
        let due = boards_read.is_none_or(|at| at.elapsed() >= every);
        // A tick runs in its own task: a panic in one (a posting no parser foresaw) is
        // logged, and the worker goes on.
        let (task_state, task_reader, url, keys) = (
            state.clone(),
            reader.clone(),
            config.public_url.clone(),
            config.adzuna(),
        );
        let outcome =
            tokio::spawn(
                async move { tick(&task_state, &task_reader, due, &url, keys.as_ref()).await },
            )
            .await;
        if due && outcome.is_err() {
            // Do not read the boards again at once: wait for the next turn.
            boards_read = Some(Instant::now());
        }
        match outcome.unwrap_or_else(|_| {
            tracing::error!(alert = true, "a worker tick panicked");
            Ok(Tick::default())
        }) {
            Ok(done) => {
                if done.boards_read {
                    boards_read = Some(Instant::now());
                }
                tracing::info!(
                    cvs = done.cvs_retried,
                    runs = done.runs,
                    emails = done.emails,
                    "worker tick"
                );
            }
            Err(_) => tracing::error!(alert = true, "a worker tick failed: database"),
        }
        tokio::select! {
            () = &mut stop => break,
            () = tokio::time::sleep(Duration::from_secs(60)) => {}
        }
    }
    tracing::info!("worker stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::db::tests::TestDb;
    use crate::matching::tests::{posting, ready, signed_up};

    #[tokio::test]
    async fn a_tick_reads_boards_retries_cvs_and_runs_matching() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        let (_, ada) = signed_up(&state, "ada@example.ca").await;
        ready(&db, ada, "citizen_pr").await;
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        sqlx::query(
            "INSERT INTO documents (user_id, kind, source, size_bytes, sha256, text, status)
             VALUES ($1, 'cv', 'pasted', 1, sha256('y'), 'y', 'queued')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        let nowhere = jobs::reader::Bases::all("http://127.0.0.1:9");
        let reader = jobs::Reader::new(nowhere, Duration::ZERO);
        let done = tick(&state, &reader, true, "https://app.example", None)
            .await
            .unwrap();
        assert_eq!(
            done,
            Tick {
                boards_read: true,
                cvs_retried: 1,
                runs: 1,
                emails: 0
            }
        );
        let boards: i64 =
            sqlx::query_scalar("SELECT count(*) FROM job_boards WHERE last_problem IS NOT NULL")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        let listed: usize = jobs::companies().iter().map(|c| c.boards.len()).sum();
        assert_eq!(boards as usize, listed + 1);
        // The next tick has nothing to do.
        assert_eq!(
            tick(&state, &reader, false, "https://app.example", None)
                .await
                .unwrap()
                .runs,
            0
        );
        let models = Models {
            anthropic_api_key: None,
            anthropic_base_url: "https://api.anthropic.com".into(),
            model_route2_url: None,
            model_route2_key: None,
            model_route2_prefix: String::new(),
            ai_user_daily_usd: 0.5,
            ai_product_monthly_usd: 50.0,
        };
        assert!(!gateway(db.pool.clone(), &models).is_configured());
        db.drop_schema().await;
    }
}
