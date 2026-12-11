//! The `worker` mode (spec 7.1): reads the job boards every few hours, retries CVs that
//! waited for a model, and runs matching once a day for each active candidate, then puts
//! the reminders of people who have been away and the two-week summaries in the outbox. One
//! tick a minute; every step is safe to run twice.
//!
//! **One worker works at a time.** A worker leads while it holds a lock in the database
//! ([`try_lead`]) on a connection of its own; any other worker started beside it waits as a
//! standby and takes over within a minute of the leader stopping, since the database lets
//! the lock go when the leader's connection ends. Two workers therefore never read the same
//! boards, ask the model twice for the same person, or send one reminder twice.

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

/// The key of the lock the leading worker holds (`pg_advisory_lock`): "oriawork" in ASCII.
const LEADER: i64 = 0x6f72_6961_776f_726b;

/// How many people's matching runs at once in a tick. Each run waits on the model for most
/// of its time, so several at once finish a day's runs many times sooner; the limit keeps
/// the model's rate and the database's connections in hand.
pub const MATCHING_AT_ONCE: usize = 8;

/// Takes the lead if no other worker holds it, on a connection of its own that it keeps:
/// the lead lasts as long as that connection. `None` when another worker leads.
pub async fn try_lead(pool: &sqlx::PgPool) -> Result<Option<sqlx::PgConnection>, sqlx::Error> {
    use sqlx::Connection;
    let mut connection = sqlx::PgConnection::connect_with(&pool.connect_options()).await?;
    let led: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(LEADER)
        .fetch_one(&mut connection)
        .await?;
    if led {
        Ok(Some(connection))
    } else {
        connection.close().await?;
        Ok(None)
    }
}

/// Whether the lead's connection still answers: when it does not, the lock went with it.
async fn still_leads(connection: &mut sqlx::PgConnection) -> bool {
    sqlx::query("SELECT 1").execute(connection).await.is_ok()
}

/// What one tick did, for the log and the tests.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub boards_read: bool,
    pub cvs_retried: usize,
    /// Tailored CVs taken from the queue and worked on (step 35).
    pub tailored: usize,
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
    // Nothing will ask it to stop.
    let (_, never) = tokio::sync::watch::channel(false);
    tick_until(state, reader, boards_due, public_url, aggregator, &never).await
}

/// A pass that stops early once `stopping` turns true: what was started finishes (a CV
/// being read, a person's run, an email being written), and nothing new is started. A
/// worker asked to stop in the middle of a long pass is then gone in seconds, not minutes,
/// and leaves nothing half done.
pub async fn tick_until(
    state: &AppState,
    reader: &jobs::Reader,
    boards_due: bool,
    public_url: &str,
    aggregator: Option<&jobs::adzuna::Keys>,
    stopping: &tokio::sync::watch::Receiver<bool>,
) -> Result<Tick, sqlx::Error> {
    let stop = || *stopping.borrow();
    let mut done = Tick::default();
    if boards_due {
        jobs_index::seed(&state.pool, jobs::companies()).await?;
        jobs_index::refresh_until(&state.pool, reader, stop).await?;
        if stop() {
            return Ok(done);
        }
        if let Some(keys) = aggregator {
            jobs_index::refresh_aggregator(&state.pool, reader, keys).await?;
        }
        done.boards_read = true;
    }
    // A role an employer posted comes off the board the day after its last day to apply.
    crate::employers::close_expired(&state.pool).await?;
    for (user, document) in cv::queued(&state.pool, 20).await? {
        if stop() {
            return Ok(done);
        }
        cv::read(state, user, document).await;
        done.cvs_retried += 1;
    }
    for _ in 0..crate::tailoring::PER_PASS {
        if stop() {
            return Ok(done);
        }
        if !crate::tailoring::write_next(state).await? {
            break;
        }
        done.tailored += 1;
    }
    // Several people at once, at most MATCHING_AT_ONCE: each run is mostly waiting for the
    // model, and every write it makes is under that person's own lock.
    let mut running = tokio::task::JoinSet::new();
    let turns = std::sync::Arc::new(tokio::sync::Semaphore::new(MATCHING_AT_ONCE));
    for user in matching::due(&state.pool).await? {
        let (state, turns, stopping) = (state.clone(), turns.clone(), stopping.clone());
        running.spawn(async move {
            let _turn = turns.acquire_owned().await;
            // Waited for a turn while a stop was asked for: not started.
            if *stopping.borrow() {
                return (user, None);
            }
            (user, Some(matching::run_for(&state, user).await.is_ok()))
        });
    }
    while let Some(finished) = running.join_next().await {
        match finished {
            Ok((_, Some(true))) => done.runs += 1,
            Ok((user, Some(false))) => {
                tracing::error!(alert = true, user = %user, "a matching run failed");
            }
            Ok((_, None)) => {}
            Err(_) => tracing::error!(alert = true, "a matching run panicked"),
        }
    }
    for (user, which) in reminders::due(&state.pool).await? {
        if stop() {
            return Ok(done);
        }
        if reminders::send(state, user, which, public_url).await? {
            done.emails += 1;
        }
    }
    for user in reminders::summaries_due(&state.pool).await? {
        if stop() {
            return Ok(done);
        }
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
    let signal =
        crate::stop_signal().map_err(|error| format!("cannot wait for a stop signal: {error}"))?;
    // The signal turns `stopping` true, which a tick in progress checks between units of work.
    let (stopped, stopping) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        signal.await;
        let _ = stopped.send(true);
    });
    let mut stop = stopping.clone();
    crate::logging::init();
    tracing::info!("worker started");
    let every = Duration::from_secs(config.boards_every_hours.get() * 3_600);
    let mut boards_read: Option<Instant> = None;
    let mut lead: Option<sqlx::PgConnection> = None;
    loop {
        if *stopping.borrow() {
            break;
        }
        // Lead, or wait as a standby: only one worker works at a time.
        if let Some(connection) = lead.as_mut()
            && !still_leads(connection).await
        {
            tracing::warn!("the worker lost its lead with its connection: standing by");
            lead = None;
        }
        if lead.is_none() {
            match try_lead(&state.pool).await {
                Ok(Some(connection)) => {
                    tracing::info!("the worker leads");
                    lead = Some(connection);
                }
                Ok(None) => tracing::info!("another worker leads: standing by"),
                Err(_) => tracing::error!(alert = true, "the worker cannot reach the database"),
            }
        }
        if lead.is_none() {
            tokio::select! {
                _ = stop.changed() => break,
                () = tokio::time::sleep(Duration::from_secs(60)) => continue,
            }
        }
        let due = boards_read.is_none_or(|at| at.elapsed() >= every);
        // A tick runs in its own task: a panic in one (a posting no parser foresaw) is
        // logged, and the worker goes on.
        let (task_state, task_reader, url, keys, task_stopping) = (
            state.clone(),
            reader.clone(),
            config.public_url.clone(),
            config.adzuna(),
            stopping.clone(),
        );
        let outcome = tokio::spawn(async move {
            tick_until(
                &task_state,
                &task_reader,
                due,
                &url,
                keys.as_ref(),
                &task_stopping,
            )
            .await
        })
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
                    tailored = done.tailored,
                    runs = done.runs,
                    emails = done.emails,
                    "worker tick"
                );
            }
            Err(_) => tracing::error!(alert = true, "a worker tick failed: database"),
        }
        tokio::select! {
            _ = stop.changed() => break,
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
    async fn one_worker_leads_and_another_takes_over_when_it_stops() {
        let db = TestDb::migrated().await;
        let first = try_lead(&db.pool).await.unwrap();
        assert!(first.is_some(), "nobody led, so the first worker leads");
        // A second worker, started beside it, stands by.
        assert!(try_lead(&db.pool).await.unwrap().is_none());
        let mut first = first.unwrap();
        assert!(still_leads(&mut first).await);
        // The leader stops (its connection ends): the lead is free for the standby.
        sqlx::Connection::close(first).await.unwrap();
        let second = try_lead(&db.pool).await.unwrap();
        assert!(second.is_some());
        sqlx::Connection::close(second.unwrap()).await.unwrap();
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_pass_asked_to_stop_starts_nothing_new_and_the_next_one_does_the_work() {
        let db = TestDb::migrated().await;
        let state = AppState::new(db.pool.clone());
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        for n in 0..4 {
            let (_, id) = signed_up(&state, &format!("person{n}@example.ca")).await;
            ready(&db, id, "citizen_pr").await;
        }
        let nowhere = jobs::reader::Bases::all("http://127.0.0.1:9");
        let reader = jobs::Reader::new(nowhere, Duration::ZERO);
        let (_, stopping) = tokio::sync::watch::channel(true);
        let done = tick_until(
            &state,
            &reader,
            true,
            "https://app.example",
            None,
            &stopping,
        )
        .await
        .unwrap();
        assert!(!done.boards_read);
        assert_eq!(done.runs, 0);
        let boards_tried: i64 =
            sqlx::query_scalar("SELECT count(*) FROM job_boards WHERE last_read_at IS NOT NULL")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(boards_tried, 0);
        let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM match_runs")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(runs, 0);
        // Nothing was lost: the next worker's pass does it all.
        let done = tick(&state, &reader, false, "https://app.example", None)
            .await
            .unwrap();
        assert_eq!(done.runs, 4);
        db.drop_schema().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_tick_runs_many_people_several_at_once_and_each_once() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// A model that takes a moment to answer and counts how many calls it has at once.
        #[derive(Default)]
        struct Overlap {
            now: AtomicUsize,
            most: AtomicUsize,
        }
        impl ai::ModelProvider for Overlap {
            fn name(&self) -> &str {
                "overlap"
            }
            fn complete<'a>(
                &'a self,
                _: ai::Model,
                _: &'a str,
                _: &'a [ai::Part],
                _: u32,
            ) -> ai::BoxFuture<'a, Result<ai::Reply, ai::ProviderError>> {
                Box::pin(async move {
                    let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
                    self.most.fetch_max(now, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    self.now.fetch_sub(1, Ordering::SeqCst);
                    // Not a ranking: each run then writes its reasons from the facts.
                    Ok(ai::Reply {
                        text: "{}".to_owned(),
                        input_tokens: 0,
                        output_tokens: 0,
                    })
                })
            }
        }

        let db = TestDb::migrated().await;
        let model = Arc::new(Overlap::default());
        let gateway = ai::Gateway::new(
            vec![model.clone() as Arc<dyn ai::ModelProvider>],
            crate::ai_ledger::DbLedger::new(db.pool.clone()),
            crate::DEFAULT_CEILINGS,
        );
        let state = AppState::with_gateway(db.pool.clone(), gateway);
        posting(&db, "Data Scientist", "Wealthsimple", json!({})).await;
        let count = MATCHING_AT_ONCE * 3;
        for n in 0..count {
            let (_, id) = signed_up(&state, &format!("person{n}@example.ca")).await;
            ready(&db, id, "citizen_pr").await;
        }
        let nowhere = jobs::reader::Bases::all("http://127.0.0.1:9");
        let reader = jobs::Reader::new(nowhere, Duration::ZERO);
        let done = tick(&state, &reader, false, "https://app.example", None)
            .await
            .unwrap();
        assert_eq!(done.runs, count);
        let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM match_runs")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(runs as usize, count);
        // Several people's runs were in flight at once, and never more than the limit.
        let most = model.most.load(Ordering::SeqCst);
        assert!(
            (2..=MATCHING_AT_ONCE).contains(&most),
            "{most} runs at once"
        );
        // Ran today for everyone: the next tick has nobody to run.
        let again = tick(&state, &reader, false, "https://app.example", None)
            .await
            .unwrap();
        assert_eq!(again.runs, 0);
        db.drop_schema().await;
    }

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
                tailored: 0,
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
