//! The quality rules that decide whether a role may be prepared at all (spec 3.6, rules 2
//! to 4). Rules 5 and 6 (an unknown answer goes to the candidate; a bot check pauses the run)
//! belong to submission, and rule 7 (the weekly variance check) to the worker.

/// What is known about one role for one candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct Role<'a> {
    pub employer: &'a str,
    /// The match score, 0 to 1; never shown to the candidate (spec 3.4).
    pub score: f32,
    pub closed: bool,
    pub posted_days_ago: Option<u32>,
    pub already_applied: bool,
}

/// The candidate's settings and the configured floor.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings<'a> {
    pub match_floor: f32,
    /// OWNER CONFIRM (spec 3.6 rule 4): 14 days unless the candidate changes it.
    pub max_posting_age_days: u32,
    pub current_employer: Option<&'a str>,
    pub blocked_employers: &'a [String],
}

/// Why a role is not prepared, in the order the rules are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    AlreadyApplied,
    Blocked,
    Closed,
    TooOld,
    BelowFloor,
}

impl Refusal {
    /// Words for the candidate's dashboard.
    pub fn reason(self) -> &'static str {
        match self {
            Refusal::AlreadyApplied => "You have already applied to this role.",
            Refusal::Blocked => "This employer is on your block list.",
            Refusal::Closed => "This role has closed.",
            Refusal::TooOld => "This role was posted longer ago than you allow.",
            Refusal::BelowFloor => "This role is not a close enough fit to prepare.",
        }
    }
}

/// Employer names compared without case, spacing or legal suffixes.
fn same_employer(a: &str, b: &str) -> bool {
    let plain = |name: &str| {
        name.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| {
                !word.is_empty()
                    && !matches!(
                        *word,
                        "inc" | "ltd" | "llc" | "corp" | "corporation" | "limited" | "ltée"
                    )
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && a == b
}

/// `Ok` when the role may be prepared; otherwise the first rule it breaks.
pub fn may_prepare(role: &Role<'_>, settings: &Settings<'_>) -> Result<(), Refusal> {
    if role.already_applied {
        return Err(Refusal::AlreadyApplied);
    }
    let blocked = settings
        .current_employer
        .is_some_and(|current| same_employer(current, role.employer))
        || settings
            .blocked_employers
            .iter()
            .any(|name| same_employer(name, role.employer));
    if blocked {
        return Err(Refusal::Blocked);
    }
    if role.closed {
        return Err(Refusal::Closed);
    }
    if role
        .posted_days_ago
        .is_some_and(|days| days > settings.max_posting_age_days)
    {
        return Err(Refusal::TooOld);
    }
    if role.score < settings.match_floor {
        return Err(Refusal::BelowFloor);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rule_refuses_in_order_and_a_good_role_passes() {
        let blocked = vec!["Loblaw Companies Ltd.".to_owned()];
        let settings = Settings {
            match_floor: 0.6,
            max_posting_age_days: 14,
            current_employer: Some("Shopify Inc."),
            blocked_employers: &blocked,
        };
        let good = Role {
            employer: "Wealthsimple",
            score: 0.8,
            closed: false,
            posted_days_ago: Some(3),
            already_applied: false,
        };
        assert_eq!(may_prepare(&good, &settings), Ok(()));
        assert_eq!(
            may_prepare(
                &Role {
                    posted_days_ago: None,
                    ..good.clone()
                },
                &settings
            ),
            Ok(())
        );
        let cases = [
            (
                Role {
                    already_applied: true,
                    employer: "Shopify",
                    ..good.clone()
                },
                Refusal::AlreadyApplied,
            ),
            (
                Role {
                    employer: "shopify",
                    ..good.clone()
                },
                Refusal::Blocked,
            ),
            (
                Role {
                    employer: "Loblaw Companies",
                    ..good.clone()
                },
                Refusal::Blocked,
            ),
            (
                Role {
                    closed: true,
                    ..good.clone()
                },
                Refusal::Closed,
            ),
            (
                Role {
                    posted_days_ago: Some(15),
                    ..good.clone()
                },
                Refusal::TooOld,
            ),
            (
                Role {
                    score: 0.59,
                    ..good.clone()
                },
                Refusal::BelowFloor,
            ),
        ];
        for (role, refusal) in cases {
            assert_eq!(may_prepare(&role, &settings), Err(refusal));
            assert!(refusal.reason().ends_with('.'));
        }
        assert!(!same_employer("Inc.", "Ltd"));
    }
}
