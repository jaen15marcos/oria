//! The PostgreSQL pool, the migrations and the readiness check (spec 6.4 and 7.3).

use std::time::Duration;

use secrecy::{ExposeSecret, SecretString};

// The migrations are the files in `crates/http/migrations`, compiled into the binary by
// `sqlx::migrate!()` where they are used.

/// A transaction that sees only `user`'s rows in the tables with row-level security
/// (migration 0003). Use it for everything done on behalf of a signed-in user.
pub async fn as_user(
    pool: &sqlx::PgPool,
    user: uuid::Uuid,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user.to_string())
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// Work that one transaction at a time may do for a person. Two at once (a double tap, two
/// tabs, the worker and a visit) would write the same rows in different orders: the database
/// kills one as a deadlock, or both leave their rows behind.
#[derive(Debug, Clone, Copy)]
pub enum OneAtATime {
    /// Writing the person's matches.
    Matches = 1,
    /// Replacing the person's evidence lines.
    Evidence = 2,
    /// Asking to act for a company: the person's limit is counted under it.
    Companies = 3,
    /// Adding a posting to a company (keyed by the company): its limit is counted under it.
    Postings = 4,
    /// Reporting a posting: the person's limit for the day is counted under it.
    Reports = 5,
    /// Making a link to invite a colleague (keyed by the company): its open links are counted under it.
    Invites = 6,
}

/// Waits until no other transaction is doing `work` for `owner` (a person, or a company for
/// [`OneAtATime::Postings`]), then holds that place until this transaction ends (an advisory
/// lock: it locks no row, only this pair of keys). A limit counted under it holds however
/// many requests arrive at once.
pub async fn one_at_a_time(
    transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    work: OneAtATime,
    owner: uuid::Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2::text))")
        .bind(work as i32)
        .bind(owner)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// A transaction that sees every row. Only for work no single user owns: sign-up, sign-in,
/// reading a session, loading flags, and workers. Everything else uses [`as_user`].
pub async fn as_system(
    pool: &sqlx::PgPool,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT set_config('app.scope', 'system', true)")
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// How long `/readyz` waits for the database.
pub const READY_LIMIT: Duration = Duration::from_secs(2);

/// How many connections one process keeps to the database, and how long a request waits
/// for one before it is told the server is busy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSize {
    pub connections: u32,
    pub wait: Duration,
}

impl Default for PoolSize {
    /// Twenty connections: two web instances, the worker and an operator stay well inside
    /// PostgreSQL's default of 100. A request waits at most five seconds for one; past that
    /// it is answered 503 at once instead of joining a queue that only grows.
    fn default() -> Self {
        Self {
            connections: 20,
            wait: Duration::from_secs(5),
        }
    }
}

/// A pool for the database at `url`, of the default size. No connection is opened here: a
/// database that is down shows in `/readyz`, not as a server that will not start.
pub fn pool(url: &SecretString) -> Result<sqlx::PgPool, String> {
    sized_pool(url, PoolSize::default())
}

/// A pool for the database at `url` of the given size.
pub fn sized_pool(url: &SecretString, size: PoolSize) -> Result<sqlx::PgPool, String> {
    // The parser's own error is not passed on: this message must never quote the value.
    let options = url.expose_secret().parse().map_err(|_: sqlx::Error| {
        "database_url: not a PostgreSQL URL (postgres://user:password@host:port/database)"
    })?;
    Ok(sqlx::postgres::PgPoolOptions::new()
        .max_connections(size.connections)
        .acquire_timeout(size.wait)
        .connect_lazy_with(options))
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

    /// The role the test pools run as: not a superuser and without `BYPASSRLS`, so row-level
    /// security applies to every test as it will to the server (spec 7.3).
    const TEST_ROLE: &str = "oria_app_test";

    /// A schema of its own in the test database, and a pool whose connections see nothing
    /// else and run as [`TEST_ROLE`]. `admin` is the same schema as the database's own user,
    /// which row-level security does not stop: for a test's fixtures only. Call
    /// `drop_schema` at the end: a test that fails leaves its schema behind
    /// (`docker compose down --volumes` empties the server).
    pub(crate) struct TestDb {
        pub pool: sqlx::PgPool,
        pub admin: sqlx::PgPool,
        schema: String,
    }

    /// Runs a piece of the test database's own work (making a schema, migrating it, dropping
    /// it) with nothing listening to what it logs.
    ///
    /// Tests run at the same time, and sqlx lets one migration run at a time in a database.
    /// On a slow or busy machine a test waits for its turn, or for its schema, longer than
    /// sqlx's one-second slow-statement threshold, and sqlx warns. That warning is about the
    /// test run, not about the code a test checks, so it must not land in a log the test
    /// captured, whenever the capture began.
    async fn quietly<T>(work: impl Future<Output = T>) -> T {
        use tracing::instrument::WithSubscriber;
        work.with_subscriber(tracing::Dispatch::none()).await
    }

    impl TestDb {
        /// An empty schema: no migration is applied.
        pub async fn empty() -> Self {
            let base = test_url();
            let schema = format!("test_{}", Uuid::now_v7().simple());
            let admin = pool(&SecretString::from(base.clone())).expect(HOW_TO);
            quietly(async {
                let mut connection = tokio::time::timeout(Duration::from_secs(10), admin.acquire())
                    .await
                    .expect(HOW_TO)
                    .expect(HOW_TO);
                // Tests run at the same time: a role another test just made is not an error.
                sqlx::query(
                    "DO $$ BEGIN CREATE ROLE oria_app_test NOLOGIN NOSUPERUSER NOBYPASSRLS;
                     EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$",
                )
                .execute(&mut *connection)
                .await
                .unwrap();
                // A schema cannot take its name as a bound value, and SQL is a literal at the
                // call (sqlx accepts only a &'static str): the name travels as a setting of this connection.
                sqlx::query("SELECT set_config('test.schema', $1, false)")
                    .bind(&schema)
                    .execute(&mut *connection)
                    .await
                    .unwrap();
                sqlx::query(
                    "DO $$ BEGIN EXECUTE format('CREATE SCHEMA %I AUTHORIZATION oria_app_test',
                     current_setting('test.schema')); END $$",
                )
                .execute(&mut *connection)
                .await
                .unwrap();
                drop(connection);
                admin.close().await;
            })
            .await;

            // The schema and the role are tied to the connection at start-up, so no query can
            // forget them.
            let separator = if base.contains('?') { '&' } else { '?' };
            let admin_url = format!("{base}{separator}options=-csearch_path%3D{schema}");
            let url = format!("{admin_url}%20-crole%3D{TEST_ROLE}");
            let pool = pool(&SecretString::from(url)).unwrap();
            let admin = super::pool(&SecretString::from(admin_url)).unwrap();
            Self {
                pool,
                admin,
                schema,
            }
        }

        /// A schema with every migration applied.
        pub async fn migrated() -> Self {
            let db = Self::empty().await;
            quietly(migrate(&db.pool)).await.unwrap();
            db
        }

        pub async fn drop_schema(self) {
            quietly(async {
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
                self.admin.close().await;
            })
            .await;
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

    /// The tables that hold no user's data and so need no row-level security. A new table
    /// goes here only with a decision row saying why (spec 7.3).
    const WITHOUT_ROW_SECURITY: [&str; 6] = [
        "_sqlx_migrations",
        "companies",
        "feature_flags",
        // Counts by day, nothing about a person (LOG #129).
        "funnel_days",
        "job_boards",
        "jobs",
    ];

    #[tokio::test]
    async fn every_table_but_the_listed_ones_forces_row_level_security() {
        let db = TestDb::migrated().await;
        let open: Vec<String> = sqlx::query_scalar(
            "SELECT relname::text FROM pg_class
             WHERE relnamespace = current_schema()::regnamespace AND relkind = 'r'
               AND NOT (relrowsecurity AND relforcerowsecurity)
               AND relname <> ALL($1)
             ORDER BY 1",
        )
        .bind(&WITHOUT_ROW_SECURITY[..])
        .fetch_all(&db.pool)
        .await
        .unwrap();
        assert!(
            open.is_empty(),
            "tables without forced row-level security: {open:?}"
        );
        // The test role is what the server must be: row-level security applies to it.
        let bypasses: bool = sqlx::query_scalar(
            "SELECT rolsuper OR rolbypassrls FROM pg_roles WHERE rolname = current_user",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert!(!bypasses);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn row_level_security_shows_a_user_only_their_rows() {
        let db = TestDb::migrated().await;
        let (ada, grace) = (Uuid::now_v7(), Uuid::now_v7());
        for (id, email) in [(ada, "ada@example.ca"), (grace, "grace@example.ca")] {
            sqlx::query("INSERT INTO users (id, email, password_hash) VALUES ($1, $2, '')")
                .bind(id)
                .bind(email)
                .execute(&db.admin)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO sessions (user_id, token_hash, expires_at)
                 VALUES ($1, sha256($1::text::bytea), now() + interval '1 day')",
            )
            .bind(id)
            .execute(&db.admin)
            .await
            .unwrap();
        }
        sqlx::query("INSERT INTO feature_flags (key) VALUES ('beta')")
            .execute(&db.admin)
            .await
            .unwrap();
        sqlx::query(
            // Only the flag made here: migrations add flags of their own.
            "INSERT INTO feature_flag_users (flag_id, user_id, enabled)
             SELECT id, $1, true FROM feature_flags WHERE key = 'beta'",
        )
        .bind(ada)
        .execute(&db.admin)
        .await
        .unwrap();
        sqlx::query("INSERT INTO sign_in_failures (email) VALUES ('ada@example.ca')")
            .execute(&db.admin)
            .await
            .unwrap();

        const COUNTS: &str = "SELECT (SELECT count(*) FROM users), (SELECT count(*) FROM sessions),
                (SELECT count(*) FROM feature_flag_users), (SELECT count(*) FROM sign_in_failures)";
        // Without a scope a query forgets nothing: it sees nothing.
        let none: (i64, i64, i64, i64) = sqlx::query_as(COUNTS).fetch_one(&db.pool).await.unwrap();
        assert_eq!(none, (0, 0, 0, 0));

        let mut as_ada = as_user(&db.pool, ada).await.unwrap();
        let own: (i64, i64, i64, i64) = sqlx::query_as(COUNTS)
            .fetch_one(&mut *as_ada)
            .await
            .unwrap();
        assert_eq!(own, (1, 1, 1, 0));
        let ids: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM sessions")
            .fetch_all(&mut *as_ada)
            .await
            .unwrap();
        assert_eq!(ids, [ada]);
        // Another user's rows can be neither changed nor made.
        let changed = sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(grace)
            .execute(&mut *as_ada)
            .await
            .unwrap();
        assert_eq!(changed.rows_affected(), 0);
        let forged = sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, expires_at)
             VALUES ($1, sha256('x'::bytea), now() + interval '1 day')",
        )
        .bind(grace)
        .execute(&mut *as_ada)
        .await
        .unwrap_err();
        assert_eq!(
            forged.as_database_error().and_then(|e| e.code()).as_deref(),
            Some("42501"),
            "{forged}"
        );
        drop(as_ada);

        // The scope ends with its transaction.
        let after: (i64, i64, i64, i64) = sqlx::query_as(COUNTS).fetch_one(&db.pool).await.unwrap();
        assert_eq!(after, (0, 0, 0, 0));

        let mut system = as_system(&db.pool).await.unwrap();
        let all: (i64, i64, i64, i64) = sqlx::query_as(COUNTS)
            .fetch_one(&mut *system)
            .await
            .unwrap();
        assert_eq!(all, (2, 2, 1, 1));
        system.commit().await.unwrap();
        db.drop_schema().await;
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

    /// A foreign key with no index on its columns makes every delete of the row it points at
    /// read the whole child table (deleting an account reads every email ever sent), and a
    /// lookup by that column does the same. Each must have an index that starts with it.
    #[tokio::test]
    async fn every_foreign_key_has_an_index_that_starts_with_its_columns() {
        let db = TestDb::migrated().await;
        let missing: Vec<String> = sqlx::query_scalar(
            "SELECT c.conrelid::regclass::text || ' (' ||
                    (SELECT string_agg(a.attname, ', ' ORDER BY k.n) FROM unnest(c.conkey) WITH ORDINALITY k(attnum, n)
                     JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum) || ')'
             FROM pg_constraint c
             WHERE c.contype = 'f' AND c.connamespace = current_schema()::regnamespace
               AND NOT EXISTS (
                 SELECT 1 FROM pg_index i
                 WHERE i.indrelid = c.conrelid
                   AND (i.indkey::int2[])[0:cardinality(c.conkey) - 1] = c.conkey)
             ORDER BY 1",
        )
        .fetch_all(&db.admin)
        .await
        .unwrap();
        assert_eq!(missing, Vec::<String>::new());
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn the_test_databases_own_work_never_reaches_a_captured_log() {
        // What a queue of other tests' migrations does on a slow machine: sqlx lets one
        // migration run at a time in a database, behind an advisory lock numbered from the
        // database's name (1026731422, which sqlx writes 0x3d32ad9e, times its CRC-32). Hold
        // that lock on a connection of our own for longer than sqlx's one-second
        // slow-statement threshold.
        let base = pool(&SecretString::from(test_url())).expect(HOW_TO);
        let mut holder = quietly(base.acquire()).await.expect(HOW_TO);
        quietly(
            sqlx::query(
                "SELECT pg_advisory_lock(1026731422 * crc32(convert_to(current_database(), 'UTF8')))",
            )
            .execute(&mut *holder),
        )
        .await
        .unwrap();
        let release = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            quietly(
                sqlx::query(
                    "SELECT pg_advisory_unlock(1026731422 * crc32(convert_to(current_database(), 'UTF8')))",
                )
                .execute(&mut *holder),
            )
            .await
            .unwrap();
        });

        // A test that begins its capture before its database exists sees none of the wait.
        let (log, _guard) = capture();
        let started = std::time::Instant::now();
        let db = TestDb::migrated().await;
        assert!(
            started.elapsed() >= Duration::from_secs(1),
            "the migrations did not wait for the lock: has sqlx changed how it numbers it?"
        );
        db.drop_schema().await;
        assert_eq!(log.text(), "");
        release.await.unwrap();
        base.close().await;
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
