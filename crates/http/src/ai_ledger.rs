//! The gateway's call log and spending (spec 6.5), in `model_calls`. The gateway itself is
//! the `ai` crate; this is where it writes.

use std::sync::Arc;

use ai::{BoxFuture, CallRecord, Ceilings, Gateway, Ledger, ModelProvider, Spent};
use secrecy::SecretString;
use uuid::Uuid;

use crate::db;

pub struct DbLedger {
    pool: sqlx::PgPool,
}

impl DbLedger {
    pub fn new(pool: sqlx::PgPool) -> Arc<Self> {
        Arc::new(Self { pool })
    }

    async fn insert(&self, call: &CallRecord) -> Result<(), sqlx::Error> {
        let mut transaction = db::as_system(&self.pool).await?;
        // A person can delete their account while a call for them is in flight: the money is
        // spent all the same, so the call is recorded without them rather than not at all.
        sqlx::query(
            "INSERT INTO model_calls
               (user_id, task, model, route, input_tokens, output_tokens, cost_usd, latency_ms, outcome)
             VALUES ((SELECT id FROM users WHERE id = $1), $2, $3, $4, $5, $6,
                     $7::float8::numeric(12, 6), $8, $9)",
        )
        .bind(call.user)
        .bind(call.task.name())
        .bind(call.model.id())
        .bind(&call.route)
        .bind(i32::try_from(call.input_tokens).unwrap_or(i32::MAX))
        .bind(i32::try_from(call.output_tokens).unwrap_or(i32::MAX))
        .bind(call.cost_usd)
        .bind(i32::try_from(call.latency_ms).unwrap_or(i32::MAX))
        .bind(call.outcome)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await
    }

    async fn read(&self, user: Option<Uuid>) -> Result<Spent, sqlx::Error> {
        let mut transaction = db::as_system(&self.pool).await?;
        let (user_today, product_month): (f64, f64) = sqlx::query_as(
            "SELECT
               coalesce(sum(cost_usd) FILTER (
                 WHERE user_id = $1 AND created_at >= date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'), 0)::float8,
               coalesce(sum(cost_usd) FILTER (
                 WHERE created_at >= date_trunc('month', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'), 0)::float8
             FROM model_calls
             WHERE created_at >= date_trunc('month', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'",
        )
        .bind(user)
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Spent {
            user_today,
            product_month,
        })
    }
}

impl Ledger for DbLedger {
    fn record(&self, call: CallRecord) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if self.insert(&call).await.is_err() {
                tracing::error!(
                    alert = true,
                    task = call.task.name(),
                    "a model call could not be logged"
                );
            }
        })
    }

    /// When spending cannot be read, every call is refused: a ceiling that cannot be checked
    /// is not open.
    fn spent(&self, user: Option<Uuid>) -> BoxFuture<'_, Spent> {
        Box::pin(async move {
            self.read(user).await.unwrap_or_else(|_| {
                tracing::error!(alert = true, "model spending could not be read");
                Spent {
                    user_today: f64::INFINITY,
                    product_month: f64::INFINITY,
                }
            })
        })
    }
}

/// The routes in their order: Anthropic when its key is set, then the OpenAI-compatible
/// second route when its address and key are set (spec 6.4, OWNER SET).
pub struct Routes {
    pub anthropic_base_url: String,
    pub anthropic_api_key: Option<SecretString>,
    pub route2_url: Option<String>,
    pub route2_key: Option<SecretString>,
    pub route2_model_prefix: String,
}

pub fn gateway(pool: sqlx::PgPool, routes: Routes, ceilings: Ceilings) -> Gateway {
    let mut providers: Vec<Arc<dyn ModelProvider>> = Vec::new();
    if let Some(key) = routes.anthropic_api_key {
        providers.push(Arc::new(ai::Anthropic::new(
            &routes.anthropic_base_url,
            key,
        )));
    }
    if let (Some(url), Some(key)) = (routes.route2_url, routes.route2_key) {
        providers.push(Arc::new(ai::OpenAiCompatible::new(
            &url,
            key,
            &routes.route2_model_prefix,
        )));
    }
    Gateway::new(providers, DbLedger::new(pool), ceilings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::TestDb;
    use ai::{Model, Task};

    fn call(user: Option<Uuid>, cost_usd: f64) -> CallRecord {
        CallRecord {
            task: Task::ParseCv,
            model: Model::Sonnet,
            route: "anthropic".into(),
            user,
            input_tokens: 1_000,
            output_tokens: 100,
            cost_usd,
            latency_ms: 1_200,
            outcome: "ok",
        }
    }

    #[tokio::test]
    async fn calls_are_logged_and_spending_is_summed_per_user_today_and_per_month() {
        let db = TestDb::migrated().await;
        let ada = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO users (id, email, password_hash) VALUES ($1, 'ada@example.ca', '')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        let ledger = DbLedger::new(db.pool.clone());
        ledger.record(call(Some(ada), 0.25)).await;
        ledger.record(call(Some(ada), 0.125)).await;
        ledger.record(call(None, 1.0)).await;
        // A call from an earlier month counts for neither.
        sqlx::query(
            "INSERT INTO model_calls (user_id, task, model, route, input_tokens, output_tokens, cost_usd,
               latency_ms, outcome, created_at)
             VALUES ($1, 'parse_cv', 'm', 'r', 0, 0, 2, 0, 'ok', now() - interval '40 days')",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();

        // A call for someone who deleted their account while it ran: the money is spent, so
        // it is recorded for the product, without them.
        ledger.record(call(Some(Uuid::now_v7()), 0.5)).await;
        let unowned: i64 =
            sqlx::query_scalar("SELECT count(*) FROM model_calls WHERE user_id IS NULL")
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(unowned, 2);

        let spent = ledger.spent(Some(ada)).await;
        assert!((spent.user_today - 0.375).abs() < 1e-9, "{spent:?}");
        assert!((spent.product_month - 1.875).abs() < 1e-9, "{spent:?}");
        assert_eq!(ledger.spent(None).await.user_today, 0.0);
        let (route, cost, latency): (String, f64, i32) =
            sqlx::query_as("SELECT route, cost_usd::float8, latency_ms FROM model_calls WHERE user_id = $1 ORDER BY id LIMIT 1")
                .bind(ada)
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!((route.as_str(), cost, latency), ("anthropic", 0.25, 1_200));

        // A deleted user's calls stay, without the user.
        sqlx::query("DELETE FROM users")
            .execute(&db.admin)
            .await
            .unwrap();
        let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM model_calls")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(kept, 5);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn a_ledger_that_cannot_read_refuses_spending() {
        let db = TestDb::empty().await;
        let ledger = DbLedger::new(db.pool.clone());
        // No migrations: the table does not exist.
        ledger.record(call(None, 1.0)).await;
        let spent = ledger.spent(None).await;
        assert!(spent.product_month.is_infinite() && spent.user_today.is_infinite());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn routes_are_built_from_what_is_configured() {
        let db = TestDb::empty().await;
        let ceilings = Ceilings {
            user_daily_usd: 0.5,
            product_monthly_usd: 50.0,
        };
        let none = Routes {
            anthropic_base_url: "https://api.anthropic.com".into(),
            anthropic_api_key: None,
            route2_url: Some("https://example.invalid".into()),
            route2_key: None,
            route2_model_prefix: String::new(),
        };
        assert!(!gateway(db.pool.clone(), none, ceilings).is_configured());
        let both = Routes {
            anthropic_base_url: "https://api.anthropic.com".into(),
            anthropic_api_key: Some(SecretString::from("k".to_owned())),
            route2_url: Some("https://example.invalid".into()),
            route2_key: Some(SecretString::from("k2".to_owned())),
            route2_model_prefix: "anthropic/".into(),
        };
        assert!(gateway(db.pool.clone(), both, ceilings).is_configured());
        db.drop_schema().await;
    }
}
