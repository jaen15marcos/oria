//! Feature flags (spec 7.7): on or off, per user, or for a percentage of users. Every flag
//! is read through `Flags::is_enabled`.

use std::collections::HashMap;

use sha2::{Digest, Sha256};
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
}
