//! The ten questions of spec 3.2: what each accepts. The front end holds the wording; the
//! server holds these rules, so a client can send only an allowed value (spec 7.2).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::taxonomy;

pub const TOTAL: u8 = 10;
pub const MAX_ROLES: usize = 5;
pub const MAX_COMPANIES: usize = 5;
pub const MAX_COMPANY_CHARS: usize = 80;
pub const MAX_WAITLIST_CHARS: usize = 200;
pub const PAY_MIN: u32 = 20_000;
pub const PAY_MAX: u32 = 1_000_000;

macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The value stored in the database and sent to the client.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// The answer a stored or sent word stands for; `None` for a word that is not one.
            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some($name::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

choice!(
    /// Question 1.
    SearchStage { Now = "now", Selective = "selective", Later = "later" }
);
choice!(
    /// Question 2. Every answer but the first sets `requires_fee_waiver` (spec 12).
    WorkStatus { CitizenPr = "citizen_pr", WorkPermit = "work_permit", NeedsSponsorship = "needs_sponsorship" }
);
choice!(
    /// Question 4.
    Experience { Early = "early", Mid = "mid", Senior = "senior" }
);
choice!(
    /// Question 5.
    LocationMode { City = "city", Remote = "remote", Both = "both" }
);
choice!(
    /// Question 6: three kinds per family of roles.
    EmployerKind {
        Startup = "startup",
        EstablishedTech = "established_tech",
        EnterprisePublic = "enterprise_public",
        BankInsurerPension = "bank_insurer_pension",
        AccountingFirm = "accounting_firm",
        CorporateFinance = "corporate_finance",
    }
);
choice!(
    /// Question 8. "Decide later" works as Co-pilot (spec 3.2).
    AgentMode { Copilot = "copilot", Autopilot = "autopilot", Later = "later" }
);

impl EmployerKind {
    /// The role family (tech or finance) this kind of employer belongs to.
    pub fn family(self) -> &'static str {
        match self {
            Self::Startup | Self::EstablishedTech | Self::EnterprisePublic => "tech",
            Self::BankInsurerPension | Self::AccountingFirm | Self::CorporateFinance => "finance",
        }
    }
}

/// Question 9.
pub const WEEKLY_OPTIONS: [i16; 3] = [5, 15, 25];

/// One valid answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    SearchStage(SearchStage),
    WorkStatus(WorkStatus),
    /// Up to five roles; none only with a waitlist note (a field the beta does not cover).
    Roles {
        roles: Vec<String>,
        waitlist: Option<String>,
    },
    Experience(Experience),
    Location {
        mode: LocationMode,
        city: Option<String>,
    },
    Employer {
        kind: EmployerKind,
        companies: Vec<String>,
    },
    Pay {
        floor: u32,
    },
    AgentMode(AgentMode),
    Weekly(i16),
    /// Question 10 answered with "add later"; an uploaded CV answers it through intake.
    CvLater,
}

/// Why an answer was refused: a code for the client and a sentence for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
}

fn problem(code: &'static str, message: impl Into<String>) -> Problem {
    Problem {
        code,
        message: message.into(),
    }
}

/// What a valid answer to one question may depend on: the roles already chosen.
#[derive(Debug, Default)]
pub struct Context<'a> {
    pub roles: &'a [String],
}

/// Parses the body sent for question `step`. Unknown fields are refused, like the rest of the
/// API.
pub fn parse(step: u8, body: &Value, context: &Context) -> Result<Answer, Problem> {
    let object = body
        .as_object()
        .ok_or_else(|| problem("invalid_answer", "Send the answer as an object."))?;
    let allowed: &[&str] = match step {
        3 => &["roles", "waitlist"],
        5 => &["mode", "city"],
        6 => &["kind", "companies"],
        7 => &["floor"],
        _ => &["value"],
    };
    if let Some(extra) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(problem(
            "invalid_answer",
            format!("Unknown field \"{extra}\"."),
        ));
    }
    let text = |key: &str| object.get(key).and_then(Value::as_str);
    let choose = || problem("invalid_answer", "Choose one of the options.");
    match step {
        1 => text("value")
            .and_then(SearchStage::parse)
            .map(Answer::SearchStage)
            .ok_or_else(choose),
        2 => text("value")
            .and_then(WorkStatus::parse)
            .map(Answer::WorkStatus)
            .ok_or_else(choose),
        3 => roles(object),
        4 => text("value")
            .and_then(Experience::parse)
            .map(Answer::Experience)
            .ok_or_else(choose),
        5 => location(text("mode"), object.get("city")),
        6 => employer(text("kind"), object.get("companies"), context),
        7 => {
            let floor = object.get("floor").and_then(Value::as_u64).unwrap_or(0);
            u32::try_from(floor)
                .ok()
                .filter(|floor| (PAY_MIN..=PAY_MAX).contains(floor))
                .map(|floor| Answer::Pay { floor })
                .ok_or_else(choose)
        }
        8 => text("value")
            .and_then(AgentMode::parse)
            .map(Answer::AgentMode)
            .ok_or_else(choose),
        9 => object
            .get("value")
            .and_then(Value::as_i64)
            .and_then(|n| i16::try_from(n).ok())
            .filter(|n| WEEKLY_OPTIONS.contains(n))
            .map(Answer::Weekly)
            .ok_or_else(choose),
        10 => match text("value") {
            Some("later") => Ok(Answer::CvLater),
            _ => Err(problem(
                "invalid_answer",
                "Upload a CV, paste it, or choose to add it later.",
            )),
        },
        _ => Err(problem("unknown_question", "There are ten questions.")),
    }
}

fn strings(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        Some(_) => None,
    }
}

fn roles(object: &serde_json::Map<String, Value>) -> Result<Answer, Problem> {
    let list = strings(object.get("roles"))
        .ok_or_else(|| problem("invalid_answer", "Send the roles as a list."))?;
    let mut roles: Vec<String> = Vec::new();
    for id in list {
        if taxonomy::role(&id).is_none() {
            return Err(problem("unknown_role", "Choose roles from the list."));
        }
        if !roles.contains(&id) {
            roles.push(id);
        }
    }
    if roles.len() > MAX_ROLES {
        return Err(problem(
            "too_many_roles",
            format!("Choose up to {MAX_ROLES} roles."),
        ));
    }
    let waitlist = match object.get("waitlist") {
        None | Some(Value::Null) => None,
        Some(Value::String(note)) => Some(note.trim().to_owned()).filter(|note| !note.is_empty()),
        Some(_) => return Err(problem("invalid_answer", "Send the note as text.")),
    };
    if waitlist
        .as_ref()
        .is_some_and(|note| note.chars().count() > MAX_WAITLIST_CHARS)
    {
        return Err(problem(
            "invalid_answer",
            format!("Keep the note under {MAX_WAITLIST_CHARS} characters."),
        ));
    }
    if roles.is_empty() && waitlist.is_none() {
        return Err(problem("no_roles", "Choose at least one role."));
    }
    Ok(Answer::Roles { roles, waitlist })
}

fn location(mode: Option<&str>, city: Option<&Value>) -> Result<Answer, Problem> {
    let mode = mode
        .and_then(LocationMode::parse)
        .ok_or_else(|| problem("invalid_answer", "Choose one of the options."))?;
    let city = match city {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id.clone()),
        Some(_) => return Err(problem("unknown_city", "Choose a city from the list.")),
    };
    match (mode, city) {
        (LocationMode::Remote, _) => Ok(Answer::Location { mode, city: None }),
        (_, None) => Err(problem("no_city", "Choose a city.")),
        (_, Some(id)) if taxonomy::city(&id).is_none() => {
            Err(problem("unknown_city", "Choose a city from the list."))
        }
        (_, Some(id)) => Ok(Answer::Location {
            mode,
            city: Some(id),
        }),
    }
}

fn employer(
    kind: Option<&str>,
    companies: Option<&Value>,
    context: &Context,
) -> Result<Answer, Problem> {
    let kind = kind
        .and_then(EmployerKind::parse)
        .ok_or_else(|| problem("invalid_answer", "Choose one of the options."))?;
    let family = taxonomy::family_of(context.roles).unwrap_or("tech");
    if kind.family() != family {
        return Err(problem("invalid_answer", "Choose one of the options."));
    }
    let list = strings(companies)
        .ok_or_else(|| problem("invalid_answer", "Send the companies as a list."))?;
    let mut names: Vec<String> = Vec::new();
    for name in list {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            continue;
        }
        if name.chars().count() > MAX_COMPANY_CHARS {
            return Err(problem(
                "invalid_answer",
                format!("Keep each name under {MAX_COMPANY_CHARS} characters."),
            ));
        }
        if !names
            .iter()
            .any(|known| known.to_lowercase() == name.to_lowercase())
        {
            names.push(name);
        }
    }
    if names.len() > MAX_COMPANIES {
        return Err(problem(
            "too_many_companies",
            format!("Name up to {MAX_COMPANIES} companies."),
        ));
    }
    Ok(Answer::Employer {
        kind,
        companies: names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(step: u8, body: Value) -> Answer {
        parse(step, &body, &Context::default()).unwrap()
    }

    fn code(step: u8, body: Value) -> &'static str {
        parse(step, &body, &Context::default()).unwrap_err().code
    }

    #[test]
    fn choices_accept_only_their_values() {
        assert_eq!(
            ok(1, json!({"value": "now"})),
            Answer::SearchStage(SearchStage::Now)
        );
        assert_eq!(
            ok(2, json!({"value": "work_permit"})),
            Answer::WorkStatus(WorkStatus::WorkPermit)
        );
        assert_eq!(
            ok(4, json!({"value": "senior"})),
            Answer::Experience(Experience::Senior)
        );
        assert_eq!(
            ok(8, json!({"value": "later"})),
            Answer::AgentMode(AgentMode::Later)
        );
        assert_eq!(ok(9, json!({"value": 15})), Answer::Weekly(15));
        assert_eq!(ok(10, json!({"value": "later"})), Answer::CvLater);
        for (step, body) in [
            (1, json!({"value": "soon"})),
            (2, json!({"value": 2})),
            (9, json!({"value": 6})),
            (9, json!({"value": "5"})),
            (1, json!({"value": "now", "role": "admin"})),
            (1, json!(["now"])),
            (10, json!({"value": "now"})),
        ] {
            assert!(
                parse(step, &body, &Context::default()).is_err(),
                "{step} {body}"
            );
        }
        assert_eq!(code(11, json!({"value": "x"})), "unknown_question");
        for kind in EmployerKind::ALL {
            assert_eq!(EmployerKind::parse(kind.as_str()), Some(*kind));
        }
    }

    #[test]
    fn roles_are_known_unique_at_most_five_or_a_waitlist_note() {
        assert_eq!(
            ok(
                3,
                json!({"roles": ["data-scientist", "data-scientist", "accountant"]})
            ),
            Answer::Roles {
                roles: vec!["data-scientist".into(), "accountant".into()],
                waitlist: None
            }
        );
        assert_eq!(
            ok(3, json!({"roles": [], "waitlist": "  Nurse "})),
            Answer::Roles {
                roles: vec![],
                waitlist: Some("Nurse".into())
            }
        );
        assert_eq!(code(3, json!({"roles": ["astronaut"]})), "unknown_role");
        assert_eq!(code(3, json!({"roles": []})), "no_roles");
        assert_eq!(code(3, json!({"roles": [], "waitlist": "   "})), "no_roles");
        let six = [
            "software-engineer",
            "web-developer",
            "data-scientist",
            "data-engineer",
            "data-analyst",
            "qa-engineer",
        ];
        assert_eq!(code(3, json!({ "roles": six })), "too_many_roles");
        assert_eq!(
            code(3, json!({"roles": "data-scientist"})),
            "invalid_answer"
        );
        assert_eq!(
            code(3, json!({"roles": [], "waitlist": "x".repeat(201)})),
            "invalid_answer"
        );
    }

    #[test]
    fn location_needs_a_known_city_unless_remote() {
        assert_eq!(
            ok(5, json!({"mode": "remote", "city": "toronto-on"})),
            Answer::Location {
                mode: LocationMode::Remote,
                city: None
            }
        );
        assert_eq!(
            ok(5, json!({"mode": "both", "city": "toronto-on"})),
            Answer::Location {
                mode: LocationMode::Both,
                city: Some("toronto-on".into())
            }
        );
        assert_eq!(code(5, json!({"mode": "city"})), "no_city");
        assert_eq!(
            code(5, json!({"mode": "city", "city": "paris-fr"})),
            "unknown_city"
        );
        assert_eq!(code(5, json!({"mode": "city", "city": 3})), "unknown_city");
    }

    #[test]
    fn employer_kind_follows_the_family_of_the_roles() {
        let finance = vec!["accountant".to_owned()];
        let context = Context { roles: &finance };
        let answer = parse(
            6,
            &json!({"kind": "accounting_firm", "companies": ["  KPMG ", "kpmg", "", "Deloitte"]}),
            &context,
        )
        .unwrap();
        assert_eq!(
            answer,
            Answer::Employer {
                kind: EmployerKind::AccountingFirm,
                companies: vec!["KPMG".into(), "Deloitte".into()]
            }
        );
        assert!(parse(6, &json!({"kind": "startup"}), &context).is_err());
        // No roles yet: the tech options.
        assert!(matches!(
            ok(6, json!({"kind": "startup"})),
            Answer::Employer { .. }
        ));
        let many: Vec<String> = (0..6).map(|n| format!("Company {n}")).collect();
        assert_eq!(
            code(6, json!({"kind": "startup", "companies": many})),
            "too_many_companies"
        );
        assert_eq!(
            code(6, json!({"kind": "startup", "companies": ["x".repeat(81)]})),
            "invalid_answer"
        );
    }

    #[test]
    fn pay_floor_is_a_whole_number_in_range() {
        assert_eq!(
            ok(7, json!({"floor": 120000})),
            Answer::Pay { floor: 120_000 }
        );
        for floor in [
            json!(19_999),
            json!(1_000_001),
            json!(-5),
            json!(100000.5),
            json!("100000"),
        ] {
            assert!(
                parse(7, &json!({ "floor": floor }), &Context::default()).is_err(),
                "{floor}"
            );
        }
    }
}
