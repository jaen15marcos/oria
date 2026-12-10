//! The PostgreSQL pool, the migrations and the readiness check (spec 6.4 and 7.3).

use std::time::Duration;

use secrecy::{ExposeSecret, SecretString};

// The migrations are the files in `crates/http/migrations`, compiled into the binary by
// `sqlx::migrate!()` where they are used. The migrator's type is not named: it can also read
// SQL from a directory at run time, and scripts/sql-lint.sh refuses the path for that reason.

/// How long `/readyz` waits for the database.
pub const READY_LIMIT: Duration = Duration::from_secs(2);

/// A pool for the database at `url`. No connection is opened here: a database that is down
/// shows in `/readyz`, not as a server that will not start.
pub fn pool(url: &SecretString) -> Result<sqlx::PgPool, String> {
    // The parser's own error is not passed on: this message must never quote the value.
    let options = url.expose_secret().parse().map_err(|_: sqlx::Error| {
        "database_url: not a PostgreSQL URL (postgres://user:password@host:port/database)"
    })?;
    Ok(sqlx::postgres::PgPoolOptions::new().connect_lazy_with(options))
}

/// Applies the migrations that are not applied yet and says how many that was. `web` never
/// calls this: migrations run once, before a deploy, so two instances cannot race (spec 7.3).
pub async fn migrate(pool: &sqlx::PgPool) -> Result<i64, String> {
    // Before the first run the runner's table does not exist: nothing is applied.
    let before = applied(pool).await.unwrap_or(0);
    sqlx::migrate!()
        .run(pool)
        .await
        .map_err(|error| format!("the migrations did not run: {error}"))?;
    let after = applied(pool)
        .await
        .map_err(|error| format!("the migrations ran but cannot be counted: {error}"))?;
    Ok(after - before)
}

async fn applied(pool: &sqlx::PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
        .fetch_one(pool)
        .await
}

/// The version of every migration compiled into this binary.
fn known_versions() -> Vec<i64> {
    sqlx::migrate!()
        .iter()
        .filter(|migration| migration.migration_type.is_up_migration())
        .map(|migration| migration.version)
        .collect()
}

/// Whether the database answers within `limit` and holds every migration this binary knows.
/// A database that holds more is ready: during a deploy the other instance may be newer, and
/// migrations expand before they contract (spec 7.3).
pub async fn ready(pool: &sqlx::PgPool, limit: Duration) -> bool {
    let known = known_versions();
    let applied = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM _sqlx_migrations WHERE success AND version = ANY($1)",
    )
    .bind(&known)
    .fetch_one(pool);
    // The database's own error text can name hosts, users and tables: only the kind is logged.
    let reason = match tokio::time::timeout(limit, applied).await {
        Ok(Ok(count)) if usize::try_from(count) == Ok(known.len()) => return true,
        Ok(Ok(_)) => "a migration this binary knows is not applied",
        Ok(Err(_)) => "the database refused the check",
        Err(_) => "the database did not answer in time",
    };
    tracing::warn!(reason, "not ready");
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::logging::tests::capture;
    use uuid::Uuid;

    const HOW_TO: &str = "the database tests need a PostgreSQL: set APP_TEST_DATABASE_URL, or run \
         scripts/dev-env.sh and then: docker compose up --detach --wait";

    /// `APP_TEST_DATABASE_URL` from the environment or, when it is not set, from the
    /// git-ignored `.env` that `scripts/dev-env.sh` writes.
    fn test_url() -> String {
        if let Ok(url) = std::env::var("APP_TEST_DATABASE_URL") {
            return url;
        }
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.env");
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("APP_TEST_DATABASE_URL="))
                    .map(str::to_owned)
            })
            .expect(HOW_TO)
    }

    /// A schema of its own in the test database, and a pool whose connections see nothing
    /// else. Call `drop_schema` at the end: a test that fails leaves its schema behind
    /// (`docker compose down --volumes` empties the server).
    pub(crate) struct TestDb {
        pub pool: sqlx::PgPool,
        schema: String,
    }

    impl TestDb {
        /// An empty schema: no migration is applied.
        pub async fn empty() -> Self {
            let base = test_url();
            let schema = format!("test_{}", Uuid::now_v7().simple());
            let admin = pool(&SecretString::from(base.clone())).expect(HOW_TO);
            let mut connection = tokio::time::timeout(Duration::from_secs(10), admin.acquire())
                .await
                .expect(HOW_TO)
                .expect(HOW_TO);
            // A schema cannot take its name as a bound value, and SQL is a literal at the
            // call (scripts/sql-lint.sh): the name travels as a setting of this connection.
            sqlx::query("SELECT set_config('test.schema', $1, false)")
                .bind(&schema)
                .execute(&mut *connection)
                .await
                .unwrap();
            sqlx::query(
                "DO $$ BEGIN EXECUTE format('CREATE SCHEMA %I', current_setting('test.schema')); END $$",
            )
            .execute(&mut *connection)
            .await
            .unwrap();
            drop(connection);
            admin.close().await;

            // The schema is tied to the connection at start-up, so no query can forget it.
            let separator = if base.contains('?') { '&' } else { '?' };
            let url =
                SecretString::from(format!("{base}{separator}options=-csearch_path%3D{schema}"));
            let pool = pool(&url).unwrap();
            Self { pool, schema }
        }

        /// A schema with every migration applied.
        pub async fn migrated() -> Self {
            let db = Self::empty().await;
            migrate(&db.pool).await.unwrap();
            db
        }

        pub async fn drop_schema(self) {
            let mut connection = self.pool.acquire().await.unwrap();
            sqlx::query("SELECT set_config('test.schema', $1, false)")
                .bind(&self.schema)
                .execute(&mut *connection)
                .await
                .unwrap();
            sqlx::query(
                "DO $$ BEGIN EXECUTE format('DROP SCHEMA %I CASCADE', current_setting('test.schema')); END $$",
            )
            .execute(&mut *connection)
            .await
            .unwrap();
            drop(connection);
            self.pool.close().await;
        }

        /// Runs every down migration, the newest first.
        async fn revert_all(&self) {
            sqlx::migrate!().undo(&self.pool, 0).await.unwrap();
        }

        /// What the schema holds, the migration runner's own table aside.
        async fn catalogue(&self) -> Vec<String> {
            sqlx::query_scalar(
                "SELECT 'relation ' || relname FROM pg_class
                 WHERE relnamespace = current_schema()::regnamespace AND relname NOT LIKE '%sqlx_migrations%'
                 UNION ALL
                 SELECT 'function ' || proname FROM pg_proc
                 WHERE pronamespace = current_schema()::regnamespace
                 UNION ALL
                 SELECT 'type ' || typname FROM pg_type
                 WHERE typnamespace = current_schema()::regnamespace AND typname NOT LIKE '%sqlx_migrations%'
                 ORDER BY 1",
            )
            .fetch_all(&self.pool)
            .await
            .unwrap()
        }
    }

    /// The file names in `names` that break the rule: every migration is the pair
    /// `<number>_<name>.up.sql` and `<number>_<name>.down.sql`.
    fn unpaired(names: &[String]) -> Vec<String> {
        let stem = |name: &str| {
            let stem = name
                .strip_suffix(".up.sql")
                .or_else(|| name.strip_suffix(".down.sql"))?;
            let (number, rest) = stem.split_once('_')?;
            let numbered = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
            (numbered && !rest.is_empty()).then(|| stem.to_owned())
        };
        names
            .iter()
            .filter(|name| match stem(name) {
                Some(stem) => ["up", "down"]
                    .iter()
                    .any(|side| !names.contains(&format!("{stem}.{side}.sql"))),
                None => true,
            })
            .cloned()
            .collect()
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn migrations_without_a_matching_up_or_down_file_are_found() {
        let paired = names(&[
            "0001_a.up.sql",
            "0001_a.down.sql",
            "0002_b_c.down.sql",
            "0002_b_c.up.sql",
        ]);
        assert_eq!(unpaired(&paired), [""; 0]);

        assert_eq!(unpaired(&names(&["0001_a.up.sql"])), ["0001_a.up.sql"]);
        assert_eq!(unpaired(&names(&["0001_a.down.sql"])), ["0001_a.down.sql"]);
        // A pair is the same number and the same name.
        let mixed = names(&["0001_a.up.sql", "0001_b.down.sql", "0002_a.down.sql"]);
        assert_eq!(unpaired(&mixed), mixed);
        // A file the runner would apply with no way back, or not read at all.
        for name in [
            "0001_a.sql",
            "a.up.sql",
            "_a.up.sql",
            "0001_.up.sql",
            "x1_a.up.sql",
            "README.md",
        ] {
            let with_stray = names(&["0003_c.up.sql", "0003_c.down.sql", name]);
            assert_eq!(unpaired(&with_stray), [name]);
        }
    }

    #[test]
    fn migrations_directory_holds_only_up_and_down_pairs() {
        let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
        let files: Vec<String> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(unpaired(&files), [""; 0]);
        // The compiled migrator read the same files: an up and a down for each pair.
        assert_eq!(known_versions().len() * 2, files.len());
        assert!(!files.is_empty());
    }

    #[tokio::test]
    async fn migrations_apply_revert_and_apply_again() {
        let db = TestDb::empty().await;
        assert_eq!(db.catalogue().await, [""; 0]);

        assert!(migrate(&db.pool).await.unwrap() > 0);
        let applied = db.catalogue().await;
        assert!(
            applied.contains(&"relation feature_flags".to_owned()),
            "{applied:?}"
        );
        // A second run changes nothing.
        assert_eq!(migrate(&db.pool).await, Ok(0));
        assert_eq!(db.catalogue().await, applied);

        db.revert_all().await;
        assert_eq!(db.catalogue().await, [""; 0]);

        assert!(migrate(&db.pool).await.unwrap() > 0);
        assert_eq!(db.catalogue().await, applied);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn migrations_that_cannot_run_are_an_error() {
        // A closed pool refuses at once, and no schema is made for it.
        let closed = pool(&SecretString::from("postgres://nobody@127.0.0.1:1/none")).unwrap();
        closed.close().await;
        let error = migrate(&closed).await.unwrap_err();
        assert!(error.starts_with("the migrations did not run"), "{error}");
    }

    #[test]
    fn pool_refuses_a_value_that_is_not_a_url_without_quoting_it() {
        let error = pool(&SecretString::from("seeded-value")).unwrap_err();
        assert!(error.contains("not a PostgreSQL URL"), "{error}");
        assert!(!error.contains("seeded-value"), "{error}");
    }

    #[tokio::test]
    async fn readyz_check_passes_on_a_migrated_database_and_one_that_is_ahead() {
        let db = TestDb::migrated().await;
        // Captured after the migrations: under a parallel run their advisory lock can wait past
        // sqlx's one-second slow-statement threshold, and that warning is not the check's.
        let (log, _guard) = capture();
        assert!(ready(&db.pool, READY_LIMIT).await);
        // The other instance is newer and has applied a migration this binary does not know.
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (9999, 'from a newer binary', true, '', 0)",
        )
        .execute(&db.pool)
        .await
        .unwrap();
        assert!(ready(&db.pool, READY_LIMIT).await);
        assert_eq!(log.text(), "");
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn readyz_check_fails_without_the_migrations_and_says_why_in_the_log() {
        let (log, _guard) = capture();
        let db = TestDb::empty().await;
        assert!(!ready(&db.pool, READY_LIMIT).await);
        assert!(log.text().contains("the database refused the check"));

        migrate(&db.pool).await.unwrap();
        assert!(ready(&db.pool, READY_LIMIT).await);
        db.revert_all().await;
        assert!(!ready(&db.pool, READY_LIMIT).await);
        assert!(
            log.text()
                .contains("a migration this binary knows is not applied")
        );
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn readyz_check_fails_when_the_database_does_not_answer_in_time() {
        let (log, _guard) = capture();
        // Port 1 on this machine: nobody listens, and the pool keeps trying until its own limit.
        let nowhere = pool(&SecretString::from(
            "postgres://nobody:seeded-pass@127.0.0.1:1/none",
        ))
        .unwrap();
        assert!(!ready(&nowhere, Duration::from_millis(200)).await);
        let text = log.text();
        assert!(
            text.contains("the database did not answer in time"),
            "{text}"
        );
        for part in ["seeded-pass", "nobody", "127.0.0.1"] {
            assert!(!text.contains(part), "{text}");
        }
    }
}
