//! Feature flags (spec 7.7): on or off, per user, or for a percentage of users. Every flag
//! is read through `Flags::is_enabled`.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::task::JoinHandle;
use uuid::Uuid;

/// One flag as stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flag {
    /// The switch. While it is off the flag is off for everyone, whatever else is set.
    pub enabled: bool,
    /// Share of users who get an enabled flag, 0 to 100. Above 100 means 100.
    pub rollout_percent: u8,
    /// Per-user answers for an enabled flag. They come before the percentage.
    pub users: HashMap<Uuid, bool>,
}

#[derive(Debug, Clone, Default)]
pub struct Flags {
    flags: HashMap<String, Flag>,
}

impl Flags {
    /// A fixed set of flags, as read from the table at one moment.
    pub fn new(flags: HashMap<String, Flag>) -> Self {
        Self { flags }
    }

    /// Whether `key` is on for `user` (`None`: nobody is signed in, or the question is about
    /// the product as a whole). An unknown flag is off.
    pub fn is_enabled(&self, key: &str, user: Option<Uuid>) -> bool {
        let Some(flag) = self.flags.get(key) else {
            return false;
        };
        if !flag.enabled {
            return false;
        }
        if let Some(answer) = user.and_then(|id| flag.users.get(&id)) {
            return *answer;
        }
        if flag.rollout_percent >= 100 {
            return true;
        }
        match user {
            Some(id) => bucket(key, id) < flag.rollout_percent,
            None => false,
        }
    }
}

/// A stable number from 0 to 99 for this user and this flag. The key is part of the hash, so
/// two flags at the same percentage do not pick the same users.
fn bucket(key: &str, user: Uuid) -> u8 {
    let digest = Sha256::new()
        .chain_update(key.as_bytes())
        .chain_update([0])
        .chain_update(user.as_bytes())
        .finalize();
    let mut first = [0; 8];
    first.copy_from_slice(&digest[..8]);
    (u64::from_be_bytes(first) % 100) as u8
}

/// A flag with one of its per-user answers, or with none.
type FlagRow = (String, bool, i16, Option<Uuid>, Option<bool>);

/// Reads every flag from the `feature_flags` table and its per-user answers, in one query so
/// the set is one moment of the table. The answers belong to every user, so this reads as the
/// system (`db::as_system`).
pub async fn load(pool: &sqlx::PgPool) -> Result<Flags, sqlx::Error> {
    let mut transaction = crate::db::as_system(pool).await?;
    let rows: Vec<FlagRow> = sqlx::query_as(
        "SELECT f.key, f.enabled, f.rollout_percent, u.user_id, u.enabled
         FROM feature_flags f
         LEFT JOIN feature_flag_users u ON u.flag_id = f.id",
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let mut flags: HashMap<String, Flag> = HashMap::new();
    for (key, enabled, rollout_percent, user, answer) in rows {
        let flag = flags.entry(key).or_default();
        flag.enabled = enabled;
        // The table holds 0 to 100. Anything else is read as nobody, the safe side.
        flag.rollout_percent = u8::try_from(rollout_percent).unwrap_or(0);
        if let (Some(user), Some(answer)) = (user, answer) {
            flag.users.insert(user, answer);
        }
    }
    Ok(Flags::new(flags))
}

/// The flags the server is using now, shared by every request. Until the first load
/// succeeds it is empty, so every flag is off.
#[derive(Debug, Clone, Default)]
pub struct LiveFlags(Arc<RwLock<Arc<Flags>>>);

impl LiveFlags {
    /// The flags as last read. Cheap: a request takes them once and decides from that.
    pub fn current(&self) -> Arc<Flags> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Loads the table and puts the result in use. When the load fails the last good set
    /// stays in use.
    pub async fn refresh(&self, pool: &sqlx::PgPool) -> bool {
        match load(pool).await {
            Ok(flags) => {
                *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(flags);
                true
            }
            // The database's own error text is not logged: `/readyz` says what is wrong.
            Err(_) => {
                tracing::error!("feature flags could not be read: the last good set stays in use");
                false
            }
        }
    }

    /// Refreshes now and then every `every`, until the task is stopped: a flag changed in the
    /// table is in use within that time, with no deploy (spec 7.7).
    pub fn refresh_every(self, pool: sqlx::PgPool, every: Duration) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(every);
            loop {
                ticks.tick().await;
                self.refresh(&pool).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "billing.candidates.enabled";

    fn user(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn flags(key: &str, enabled: bool, rollout_percent: u8, users: &[(Uuid, bool)]) -> Flags {
        let flag = Flag {
            enabled,
            rollout_percent,
            users: users.iter().copied().collect(),
        };
        Flags::new(HashMap::from([(key.to_owned(), flag)]))
    }

    #[test]
    fn flags_unknown_flag_is_off() {
        assert!(!Flags::default().is_enabled(KEY, None));
        assert!(!Flags::default().is_enabled(KEY, Some(user(1))));
        assert!(!flags("other", true, 100, &[]).is_enabled(KEY, Some(user(1))));
    }

    #[test]
    fn flags_switched_off_is_off_for_everyone() {
        let off = flags(KEY, false, 100, &[(user(1), true)]);
        assert!(!off.is_enabled(KEY, None));
        assert!(!off.is_enabled(KEY, Some(user(1))));
        assert!(!off.is_enabled(KEY, Some(user(2))));
    }

    #[test]
    fn flags_user_override_comes_before_the_percentage() {
        let none_but_one = flags(KEY, true, 0, &[(user(1), true)]);
        assert!(none_but_one.is_enabled(KEY, Some(user(1))));
        assert!(!none_but_one.is_enabled(KEY, Some(user(2))));

        let all_but_one = flags(KEY, true, 100, &[(user(1), false)]);
        assert!(!all_but_one.is_enabled(KEY, Some(user(1))));
        assert!(all_but_one.is_enabled(KEY, Some(user(2))));
    }

    #[test]
    fn flags_zero_is_nobody_and_a_hundred_is_everybody() {
        let nobody = flags(KEY, true, 0, &[]);
        let everybody = flags(KEY, true, 100, &[]);
        assert!(!nobody.is_enabled(KEY, None));
        assert!(everybody.is_enabled(KEY, None));
        for n in 0..1000 {
            assert!(!nobody.is_enabled(KEY, Some(user(n))));
            assert!(everybody.is_enabled(KEY, Some(user(n))));
        }
    }

    #[test]
    fn flags_without_a_user_are_off_below_a_hundred() {
        for percent in 0..100 {
            assert!(!flags(KEY, true, percent, &[]).is_enabled(KEY, None));
        }
    }

    #[test]
    fn flags_above_a_hundred_behave_as_a_hundred() {
        for percent in [101, 200, u8::MAX] {
            let all = flags(KEY, true, percent, &[]);
            assert!(all.is_enabled(KEY, None));
            assert!((0..1000).all(|n| all.is_enabled(KEY, Some(user(n)))));
        }
    }

    #[test]
    fn flags_answer_is_stable_and_never_turns_off_as_the_percentage_rises() {
        for n in 0..500 {
            let mut was_on = false;
            for percent in 0..=100 {
                let rollout = flags(KEY, true, percent, &[]);
                let on = rollout.is_enabled(KEY, Some(user(n)));
                assert_eq!(on, rollout.is_enabled(KEY, Some(user(n))), "stable");
                assert!(on || !was_on, "user {n} turned off at {percent} percent");
                was_on = on;
            }
            assert!(was_on);
        }
    }

    #[test]
    fn flags_percentage_is_the_share_of_users() {
        let rollout = flags(KEY, true, 30, &[]);
        let on = (0..10_000)
            .filter(|n| rollout.is_enabled(KEY, Some(user(*n))))
            .count();
        assert!(
            (2_700..=3_300).contains(&on),
            "{on} of 10,000 at 30 percent"
        );
    }

    #[test]
    fn flags_do_not_pick_the_same_users() {
        let first = flags("first", true, 50, &[]);
        let second = flags("second", true, 50, &[]);
        let differ = (0..1000)
            .filter(|n| {
                first.is_enabled("first", Some(user(*n)))
                    != second.is_enabled("second", Some(user(*n)))
            })
            .count();
        assert!((350..=650).contains(&differ), "{differ} of 1,000 differ");
    }

    use crate::db::tests::TestDb;
    use crate::logging::tests::capture;

    async fn insert_flag(pool: &sqlx::PgPool, key: &str, enabled: bool, percent: i16) {
        sqlx::query(
            "INSERT INTO feature_flags (key, enabled, rollout_percent) VALUES ($1, $2, $3)",
        )
        .bind(key)
        .bind(enabled)
        .bind(percent)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_answer(pool: &sqlx::PgPool, key: &str, user: Uuid, enabled: bool) {
        // A per-user answer needs its user (the foreign key of migration 0002).
        sqlx::query(
            "INSERT INTO users (id, email, password_hash) VALUES ($1, $1::text || '@example.ca', '')
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO feature_flag_users (flag_id, user_id, enabled)
             SELECT id, $2, $3 FROM feature_flags WHERE key = $1",
        )
        .bind(key)
        .bind(user)
        .bind(enabled)
        .execute(pool)
        .await
        .unwrap();
    }

    /// The SQLSTATE of the constraint the database said was broken.
    fn state(error: &sqlx::Error) -> String {
        let code = error.as_database_error().and_then(|error| error.code());
        code.map(|code| code.into_owned()).unwrap_or_default()
    }
    const UNIQUE: &str = "23505";
    const CHECK: &str = "23514";

    #[tokio::test]
    async fn flags_table_has_uuidv7_keys_and_keeps_updated_at() {
        let db = TestDb::migrated().await;
        insert_flag(&db.admin, KEY, true, 10).await;
        insert_answer(&db.admin, KEY, user(1), true).await;

        let fresh: (i16, bool, i16, bool) = sqlx::query_as(
            "SELECT uuid_extract_version(f.id), f.updated_at = f.created_at,
                    uuid_extract_version(u.id), u.updated_at = u.created_at
             FROM feature_flags f JOIN feature_flag_users u ON u.flag_id = f.id",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(fresh, (7, true, 7, true));

        sqlx::query("UPDATE feature_flags SET rollout_percent = 20")
            .execute(&db.admin)
            .await
            .unwrap();
        sqlx::query("UPDATE feature_flag_users SET enabled = false")
            .execute(&db.admin)
            .await
            .unwrap();
        let changed: (bool, bool, bool, bool) = sqlx::query_as(
            "SELECT f.updated_at > f.created_at, pg_typeof(f.created_at) = 'timestamptz'::regtype,
                    u.updated_at > u.created_at, pg_typeof(u.updated_at) = 'timestamptz'::regtype
             FROM feature_flags f JOIN feature_flag_users u ON u.flag_id = f.id",
        )
        .fetch_one(&db.admin)
        .await
        .unwrap();
        assert_eq!(changed, (true, true, true, true));
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn flags_table_refuses_a_second_key_a_wrong_percentage_and_a_second_answer() {
        let db = TestDb::migrated().await;
        insert_flag(&db.admin, KEY, true, 0).await;
        insert_flag(&db.admin, "other", false, 100).await;
        insert_answer(&db.admin, KEY, user(1), true).await;

        let same_key =
            sqlx::query("INSERT INTO feature_flags (key, rollout_percent) VALUES ($1, $2)")
                .bind(KEY)
                .bind(50_i16)
                .execute(&db.admin)
                .await
                .unwrap_err();
        assert_eq!(state(&same_key), UNIQUE, "{same_key}");

        for (key, percent) in [("below", -1_i16), ("above", 101), ("", 50)] {
            let wrong =
                sqlx::query("INSERT INTO feature_flags (key, rollout_percent) VALUES ($1, $2)")
                    .bind(key)
                    .bind(percent)
                    .execute(&db.admin)
                    .await
                    .unwrap_err();
            assert_eq!(state(&wrong), CHECK, "{key}: {wrong}");
        }

        let second_answer = sqlx::query(
            "INSERT INTO feature_flag_users (flag_id, user_id, enabled)
             SELECT id, $2, false FROM feature_flags WHERE key = $1",
        )
        .bind(KEY)
        .bind(user(1))
        .execute(&db.admin)
        .await
        .unwrap_err();
        assert_eq!(state(&second_answer), UNIQUE, "{second_answer}");

        // The answers of a flag go with the flag.
        sqlx::query("DELETE FROM feature_flags WHERE key = $1")
            .bind(KEY)
            .execute(&db.admin)
            .await
            .unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM feature_flag_users")
            .fetch_one(&db.admin)
            .await
            .unwrap();
        assert_eq!(left, 0);
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn flags_loader_reads_switch_percentage_and_per_user_answers() {
        let db = TestDb::migrated().await;
        assert!(!load(&db.pool).await.unwrap().is_enabled(KEY, None));

        insert_flag(&db.admin, "off", false, 100).await;
        insert_flag(&db.admin, "everybody", true, 100).await;
        insert_flag(&db.admin, "nobody", true, 0).await;
        insert_flag(&db.admin, "some", true, 30).await;
        insert_answer(&db.admin, "off", user(1), true).await;
        insert_answer(&db.admin, "nobody", user(1), true).await;
        insert_answer(&db.admin, "everybody", user(1), false).await;
        insert_answer(&db.admin, "everybody", user(2), true).await;

        let loaded = load(&db.pool).await.unwrap();
        assert!(!loaded.is_enabled("off", Some(user(1))));
        assert!(loaded.is_enabled("everybody", None));
        assert!(!loaded.is_enabled("everybody", Some(user(1))));
        assert!(loaded.is_enabled("everybody", Some(user(2))));
        assert!(loaded.is_enabled("nobody", Some(user(1))));
        assert!(!loaded.is_enabled("nobody", Some(user(2))));
        // The percentage read from the table is the one the rules use.
        let some = flags("some", true, 30, &[]);
        for n in 0..200 {
            assert_eq!(
                loaded.is_enabled("some", Some(user(n))),
                some.is_enabled("some", Some(user(n)))
            );
        }
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn flags_loader_is_off_before_the_first_load_and_keeps_the_last_good_set() {
        let (log, _guard) = capture();
        let db = TestDb::migrated().await;
        insert_flag(&db.admin, KEY, true, 100).await;

        let live = LiveFlags::default();
        assert!(!live.current().is_enabled(KEY, None));
        assert!(live.refresh(&db.pool).await);
        assert!(live.current().is_enabled(KEY, None));
        assert_eq!(log.text(), "");

        // The table cannot be read: the answer stays, and each failed refresh is one error line.
        let gone = TestDb::empty().await;
        assert!(!live.refresh(&gone.pool).await);
        assert!(live.current().is_enabled(KEY, None));
        let lines = log.lines();
        assert_eq!(lines.len(), 1, "{}", log.text());
        assert_eq!(lines[0]["level"], "ERROR");
        assert_eq!(
            lines[0]["fields"]["message"],
            "feature flags could not be read: the last good set stays in use"
        );
        assert!(!log.text().contains("feature_flags"), "{}", log.text());
        gone.drop_schema().await;
        db.drop_schema().await;
    }

    #[tokio::test]
    async fn flags_loader_sees_a_changed_flag_at_the_next_refresh_with_no_restart() {
        let db = TestDb::migrated().await;
        let live = LiveFlags::default();
        let task = live
            .clone()
            .refresh_every(db.pool.clone(), Duration::from_millis(20));

        insert_flag(&db.admin, KEY, true, 100).await;
        let seen = async {
            while !live.current().is_enabled(KEY, None) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), seen)
            .await
            .expect("the flag set in the table is in use");

        sqlx::query("UPDATE feature_flags SET enabled = false")
            .execute(&db.admin)
            .await
            .unwrap();
        let unseen = async {
            while live.current().is_enabled(KEY, None) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), unseen)
            .await
            .expect("the flag switched off in the table is off");

        task.abort();
        let _ = task.await;
        db.drop_schema().await;
    }
}
