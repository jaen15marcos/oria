//! A role an employer posts, and the rules it must meet.
//!
//! A draft may be half written: it only has to be a posting (known fields of the right kind,
//! nothing oversized). To be published it must be complete (`problems` is empty).
//!
//! **Whom a posting is aimed at** is said with job-related facts only: the kind of role, the
//! level of experience, the place, and whether the work is remote. There is no field for
//! age, sex, origin, religion, disability, family or citizenship, and a field that is not
//! listed here is refused rather than ignored (`deny_unknown_fields`), so one cannot be
//! slipped in. A candidate's work status is never used to aim a posting. `cautions` points
//! out wording in the text itself that human rights law in Canada treats as excluding
//! people on a protected ground.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmploymentType {
    #[default]
    FullTime,
    PartTime,
    Contract,
    Internship,
    Temporary,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Workplace {
    Remote,
    Hybrid,
    #[default]
    OnSite,
}

/// The level of experience, in the words the candidates' own answers use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Early,
    Mid,
    Senior,
}

impl Level {
    /// The level as the job index stores it (`jobs.seniority`).
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Early => "early",
            Level::Mid => "mid",
            Level::Senior => "senior",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    #[default]
    #[serde(rename = "CAD")]
    Cad,
    #[serde(rename = "USD")]
    Usd,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyBy {
    /// A page of the employer's own where applications are taken.
    #[default]
    Link,
    /// An address applications are sent to.
    Email,
}

/// The candidates a posting is meant to reach: job-related facts and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Audience {
    /// Role ids of the taxonomy (`profile::taxonomy`): the kinds of work.
    pub roles: Vec<String>,
    /// Levels of experience; empty means any.
    pub levels: Vec<Level>,
    /// City ids of the taxonomy; empty means anywhere in Canada.
    pub cities: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Posting {
    pub title: String,
    pub department: String,
    pub employment_type: EmploymentType,
    pub workplace: Workplace,
    /// City and province; not needed for a remote role.
    pub location: String,
    pub vacancies: u16,
    pub overview: String,
    pub responsibilities: Vec<String>,
    pub required: Vec<String>,
    pub preferred: Vec<String>,
    pub skills: Vec<String>,
    pub min_years: Option<u8>,
    pub education: String,
    pub certifications: Vec<String>,
    pub benefits: String,
    /// A year's pay, in `currency`.
    pub pay_min: Option<u32>,
    pub pay_max: Option<u32>,
    pub currency: Currency,
    /// Whether the posting is for a role open now; `false` when it gathers people for roles
    /// to come. Ontario requires every public posting to say which (from 2026), so a posting
    /// is published only once it does.
    pub existing_vacancy: Option<bool>,
    /// Whether the employer uses artificial intelligence to screen, assess or select the
    /// people who apply. Ontario requires a posting to say so when it does; candidates are
    /// told either way.
    pub uses_ai: Option<bool>,
    pub industry: String,
    pub keywords: Vec<String>,
    pub apply_by: ApplyBy,
    /// The link (https) or the address, by `apply_by`.
    pub apply_to: String,
    /// The last day to apply, YYYY-MM-DD.
    pub deadline: Option<String>,
    /// Questions the employer will ask applicants, shown with the posting.
    pub questions: Vec<String>,
    pub instructions: String,
    pub contact: String,
    pub audience: Audience,
}

/// Something that keeps a posting from being stored or published: which field, and why,
/// in words the employer can act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub field: &'static str,
    pub message: String,
}

fn problem(field: &'static str, message: impl Into<String>) -> Problem {
    Problem {
        field,
        message: message.into(),
    }
}

const LINE: usize = 400;
const LINES: usize = 40;
const TEXT: usize = 6_000;

impl Posting {
    fn lists(&self) -> [(&'static str, &Vec<String>); 7] {
        [
            ("responsibilities", &self.responsibilities),
            ("required", &self.required),
            ("preferred", &self.preferred),
            ("skills", &self.skills),
            ("certifications", &self.certifications),
            ("keywords", &self.keywords),
            ("questions", &self.questions),
        ]
    }

    fn texts(&self) -> [(&'static str, &String, usize); 9] {
        [
            ("title", &self.title, 120),
            ("department", &self.department, 120),
            ("location", &self.location, 120),
            ("overview", &self.overview, TEXT),
            ("education", &self.education, LINE),
            ("benefits", &self.benefits, TEXT),
            ("industry", &self.industry, 60),
            ("instructions", &self.instructions, TEXT),
            ("contact", &self.contact, 200),
        ]
    }

    /// Whether this can be kept at all, even as a draft: nothing is longer than a posting's
    /// part could be. The first thing that is, is named.
    pub fn oversized(&self) -> Option<Problem> {
        for (field, text, most) in self.texts() {
            if text.chars().count() > most {
                return Some(problem(
                    field,
                    format!("This is longer than {most} characters."),
                ));
            }
        }
        for (field, lines) in self.lists() {
            if lines.len() > LINES || lines.iter().any(|line| line.chars().count() > LINE) {
                return Some(problem(
                    field,
                    format!("At most {LINES} lines, each up to {LINE} characters."),
                ));
            }
        }
        (self.apply_to.chars().count() > 500)
            .then(|| problem("apply_to", "This is longer than 500 characters."))
    }

    /// What is still missing or wrong before this can be published; empty when it can.
    /// `today` is YYYY-MM-DD.
    pub fn problems(&self, today: &str) -> Vec<Problem> {
        let mut found = Vec::new();
        let filled = |lines: &Vec<String>| lines.iter().any(|line| !line.trim().is_empty());
        if self.title.trim().chars().count() < 3 {
            found.push(problem("title", "Give the role a title."));
        }
        if self.overview.trim().chars().count() < 80 {
            found.push(problem(
                "overview",
                "Describe the role in a few sentences (80 characters or more).",
            ));
        }
        if !filled(&self.responsibilities) {
            found.push(problem("responsibilities", "Say what the person will do."));
        }
        if !filled(&self.required) {
            found.push(problem("required", "Say what the role requires."));
        }
        if self.workplace != Workplace::Remote && self.location.trim().is_empty() {
            found.push(problem("location", "Say where the work is done."));
        }
        if !(1..=500).contains(&self.vacancies) {
            found.push(problem("vacancies", "Between 1 and 500 openings."));
        }
        if self.min_years.is_some_and(|years| years > 40) {
            found.push(problem("min_years", "At most 40 years of experience."));
        }
        match (self.pay_min, self.pay_max) {
            (Some(low), Some(high)) if low > high => {
                found.push(problem(
                    "pay_max",
                    "The top of the range is below the bottom.",
                ));
            }
            (low, high) if low.max(high).is_some_and(|pay| pay > 5_000_000) => {
                found.push(problem("pay_max", "Give the pay for one year."));
            }
            (Some(0), _) | (_, Some(0)) => {
                found.push(problem("pay_min", "Give the pay for a year, more than $0."));
            }
            // A role page carries its pay (spec 4), as Ontario's postings must.
            (None, _) | (_, None) => found.push(problem(
                "pay_min",
                "Give the pay for a year: the bottom and the top of the range, or one figure twice.",
            )),
            _ => {}
        }
        if self.existing_vacancy.is_none() {
            found.push(problem(
                "existing_vacancy",
                "Say whether this is for a role open now.",
            ));
        }
        if self.uses_ai.is_none() {
            found.push(problem(
                "uses_ai",
                "Say whether you use AI to screen, assess or select applicants.",
            ));
        }
        let to = self.apply_to.trim();
        let fine = match self.apply_by {
            ApplyBy::Link => is_public_link(to),
            ApplyBy::Email => to.split_once('@').is_some_and(|(name, host)| {
                !name.is_empty() && host.contains('.') && !to.contains(char::is_whitespace)
            }),
        };
        if !fine {
            found.push(problem(
                "apply_to",
                match self.apply_by {
                    ApplyBy::Link => "Give the link where people apply, starting with https://.",
                    ApplyBy::Email => "Give the address applications are sent to.",
                },
            ));
        }
        if let Some(deadline) = &self.deadline {
            let dated = deadline.len() == 10
                && deadline.char_indices().all(|(at, c)| match at {
                    4 | 7 => c == '-',
                    _ => c.is_ascii_digit(),
                });
            if !dated {
                found.push(problem("deadline", "Give the last day as year-month-day."));
            } else if deadline.as_str() < today {
                found.push(problem("deadline", "The last day to apply has passed."));
            }
        }
        if self.audience.roles.is_empty() {
            found.push(problem(
                "audience",
                "Choose the kind of role, so it reaches the people who do that work.",
            ));
        }
        if self.audience.roles.len() > 5
            || self
                .audience
                .roles
                .iter()
                .any(|id| profile::taxonomy::role(id).is_none())
        {
            found.push(problem(
                "audience",
                "Choose up to five kinds of role from the list.",
            ));
        }
        if self.audience.cities.len() > 10
            || self
                .audience
                .cities
                .iter()
                .any(|id| profile::taxonomy::city(id).is_none())
        {
            found.push(problem(
                "audience",
                "Choose up to ten cities from the list.",
            ));
        }
        found
    }

    /// The posting as one text, for search and for ranking: what a careers page would say.
    pub fn description(&self) -> String {
        let mut text = self.overview.trim().to_owned();
        for (heading, lines) in [
            ("What you will do", &self.responsibilities),
            ("What the role requires", &self.required),
            ("Good to have", &self.preferred),
            ("Skills", &self.skills),
            ("Certifications", &self.certifications),
        ] {
            let lines: Vec<&str> = lines
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .collect();
            if !lines.is_empty() {
                text.push_str(&format!("\n\n{heading}\n- {}", lines.join("\n- ")));
            }
        }
        for extra in [&self.education, &self.benefits] {
            if !extra.trim().is_empty() {
                text.push_str(&format!("\n\n{}", extra.trim()));
            }
        }
        text
    }
}

/// Wording that human rights law in Canada treats as excluding people on a protected ground
/// (age, origin, disability, creed, family). Each is paired with what to say instead.
const EXCLUDING: [(&str, &str); 10] = [
    (
        "young",
        "Age is a protected ground. Describe the work and the level instead.",
    ),
    (
        "youthful",
        "Age is a protected ground. Describe the work and the level instead.",
    ),
    (
        "digital native",
        "This reads as an age requirement. Name the tools the role uses.",
    ),
    (
        "recent graduate",
        "This can exclude people by age. Say the level of experience the role needs.",
    ),
    (
        "native speaker",
        "This excludes by place of origin. Ask for fluency instead.",
    ),
    (
        "native english",
        "This excludes by place of origin. Ask for fluency instead.",
    ),
    (
        "mother tongue",
        "This excludes by place of origin. Ask for fluency instead.",
    ),
    (
        "canadian experience",
        "Requiring Canadian experience excludes newcomers. Name the knowledge the role needs.",
    ),
    (
        "able-bodied",
        "Disability is a protected ground. Say what the work physically involves.",
    ),
    (
        "clean-shaven",
        "This can exclude on religious grounds. Say what safety equipment the work needs.",
    ),
];

/// A phrase in the posting's text that excludes people on a protected ground.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Caution {
    pub phrase: &'static str,
    pub why: &'static str,
}

/// The excluding phrases found in the posting's own words. Matching is on whole words, so
/// "Youngstown" is not "young".
pub fn cautions(posting: &Posting) -> Vec<Caution> {
    let mut text = [
        &posting.title,
        &posting.overview,
        &posting.education,
        &posting.instructions,
    ]
    .map(|part| part.to_lowercase())
    .join("\n");
    for (_, lines) in posting.lists() {
        text.push('\n');
        text.push_str(&lines.join("\n").to_lowercase());
    }
    let mut found: Vec<Caution> = EXCLUDING
        .into_iter()
        .filter(|(phrase, _)| {
            text.match_indices(phrase).any(|(at, found)| {
                let before = text[..at].chars().next_back();
                let after = text[at + found.len()..].chars().next();
                !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            })
        })
        .map(|(phrase, why)| Caution { phrase, why })
        .collect();
    // Ontario caps the width of a range for a role paying $200,000 or less. Pointed out, not
    // refused: oria cannot tell where the employer is or how many people it employs.
    if let (Some(low), Some(high)) = (posting.pay_min, posting.pay_max)
        && posting.currency == Currency::Cad
        && high <= 200_000
        && high.saturating_sub(low) > 50_000
    {
        found.push(Caution {
            phrase: "pay range",
            why: "In Ontario, the range for a role paying $200,000 or less may be at most $50,000 wide.",
        });
    }
    found
}

/// A link that may be shown to people: `https://`, a plain host name with a dot, and nothing
/// that makes a link read as going somewhere it does not: no name and password before the host
/// (`https://shopify.com@evil.example`), no spaces, control characters or backslashes.
pub fn is_public_link(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => authority,
    };
    !link
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        && host.contains('.')
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete() -> Posting {
        Posting {
            title: "Data Analyst".into(),
            employment_type: EmploymentType::FullTime,
            workplace: Workplace::Hybrid,
            location: "Toronto, ON".into(),
            vacancies: 1,
            overview: "You will build the reporting our finance team runs on, working with two other analysts and the controller.".into(),
            responsibilities: vec!["Build and maintain revenue dashboards".into()],
            required: vec!["Three years of SQL".into()],
            pay_min: Some(80_000),
            pay_max: Some(95_000),
            existing_vacancy: Some(true),
            uses_ai: Some(false),
            apply_by: ApplyBy::Link,
            apply_to: "https://example.ca/careers/data-analyst".into(),
            audience: Audience {
                roles: vec![profile::taxonomy::roles()[0].id.clone()],
                levels: vec![Level::Mid],
                cities: vec![],
            },
            ..Posting::default()
        }
    }

    #[test]
    fn a_complete_posting_can_be_published_and_each_gap_is_named() {
        assert_eq!(complete().problems("2026-12-11"), vec![]);
        let fields = |posting: &Posting| -> Vec<&str> {
            posting
                .problems("2026-12-11")
                .iter()
                .map(|found| found.field)
                .collect()
        };
        // An empty draft: everything a posting needs, once each.
        assert_eq!(
            fields(&Posting::default()),
            [
                "title",
                "overview",
                "responsibilities",
                "required",
                "location",
                "vacancies",
                "pay_min",
                "existing_vacancy",
                "uses_ai",
                "apply_to",
                "audience"
            ]
        );
        let with = |change: fn(&mut Posting)| {
            let mut posting = complete();
            change(&mut posting);
            fields(&posting)
        };
        assert_eq!(
            with(|p| p.workplace = Workplace::Remote),
            Vec::<&str>::new()
        );
        assert_eq!(
            with(|p| {
                p.workplace = Workplace::Remote;
                p.location.clear();
            }),
            Vec::<&str>::new()
        );
        assert_eq!(with(|p| p.location = " ".into()), ["location"]);
        assert_eq!(with(|p| p.vacancies = 501), ["vacancies"]);
        assert_eq!(with(|p| p.min_years = Some(41)), ["min_years"]);
        assert_eq!(
            with(|p| {
                p.pay_min = Some(90_000);
                p.pay_max = Some(80_000);
            }),
            ["pay_max"]
        );
        assert_eq!(with(|p| p.pay_max = Some(9_000_000)), ["pay_max"]);
        assert_eq!(
            with(|p| {
                p.pay_min = Some(80_000);
                p.pay_max = Some(95_000);
            }),
            Vec::<&str>::new()
        );
        assert_eq!(
            with(|p| p.apply_to = "http://example.ca".into()),
            ["apply_to"]
        );
        assert_eq!(
            with(|p| p.apply_to = "https://example.ca/a b".into()),
            ["apply_to"]
        );
        assert_eq!(
            with(|p| {
                p.apply_by = ApplyBy::Email;
                p.apply_to = "jobs@example.ca".into();
            }),
            Vec::<&str>::new()
        );
        assert_eq!(
            with(|p| {
                p.apply_by = ApplyBy::Email;
                p.apply_to = "jobs.example.ca".into();
            }),
            ["apply_to"]
        );
        assert_eq!(
            with(|p| p.deadline = Some("2026-12-11".into())),
            Vec::<&str>::new()
        );
        assert_eq!(
            with(|p| p.deadline = Some("2026-12-10".into())),
            ["deadline"]
        );
        assert_eq!(
            with(|p| p.deadline = Some("next Friday".into())),
            ["deadline"]
        );
        assert_eq!(
            with(|p| p.audience.roles = vec!["astronaut".into()]),
            ["audience"]
        );
        assert_eq!(with(|p| p.audience.roles.clear()), ["audience"]);
        assert_eq!(
            with(|p| p.audience.cities = vec!["atlantis".into()]),
            ["audience"]
        );
    }

    #[test]
    fn nothing_about_a_person_but_their_work_can_be_used_to_aim_a_posting() {
        // The audience has three fields. Anything else is refused, not ignored: a ground
        // the law protects cannot be sent under any name.
        for field in [
            "age",
            "max_age",
            "gender",
            "sex",
            "religion",
            "ethnicity",
            "citizenship",
            "work_status",
            "disability",
            "marital_status",
            "born_after",
            "photo",
        ] {
            let sent = serde_json::json!({ "title": "Analyst", "audience": { field: "x" } });
            assert!(
                serde_json::from_value::<Posting>(sent).is_err(),
                "{field} was accepted"
            );
            let sent = serde_json::json!({ "title": "Analyst", field: "x" });
            assert!(
                serde_json::from_value::<Posting>(sent).is_err(),
                "{field} was accepted"
            );
        }
        let fine = serde_json::json!({ "audience": { "roles": [], "levels": ["early", "senior"], "cities": [] } });
        let posting: Posting = serde_json::from_value(fine).unwrap();
        assert_eq!(posting.audience.levels, [Level::Early, Level::Senior]);
        assert_eq!(Level::Mid.as_str(), "mid");
        // A level is one of three: "under 30" is not a level.
        let aged = serde_json::json!({ "audience": { "levels": ["under 30"] } });
        assert!(serde_json::from_value::<Posting>(aged).is_err());
    }

    #[test]
    fn wording_that_excludes_on_a_protected_ground_is_pointed_out() {
        let mut posting = complete();
        assert_eq!(cautions(&posting), vec![]);
        posting.overview =
            "We are a young, energetic team in Youngstown looking for a digital native.".into();
        posting.required = vec![
            "Native speaker of English".into(),
            "Canadian experience".into(),
        ];
        let found: Vec<&str> = cautions(&posting)
            .iter()
            .map(|caution| caution.phrase)
            .collect();
        assert_eq!(
            found,
            [
                "young",
                "digital native",
                "native speaker",
                "canadian experience"
            ]
        );
        assert!(
            cautions(&posting)[0]
                .why
                .contains("Age is a protected ground")
        );
        // Part of another word is not the phrase.
        posting.overview = "Our office is in Youngstown.".into();
        posting.required = vec!["Fluent English".into()];
        assert_eq!(cautions(&posting), vec![]);
    }

    #[test]
    fn a_posting_says_its_pay_whether_a_role_is_open_and_whether_ai_screens_before_it_is_published()
    {
        let gaps = |change: fn(&mut Posting)| -> Vec<&'static str> {
            let mut posting = complete();
            change(&mut posting);
            posting
                .problems("2026-12-12")
                .iter()
                .map(|found| found.field)
                .collect()
        };
        assert_eq!(gaps(|p| p.pay_min = None), ["pay_min"]);
        assert_eq!(gaps(|p| p.pay_max = None), ["pay_min"]);
        assert_eq!(gaps(|p| p.pay_max = Some(80_000)), Vec::<&str>::new());
        // Letters typed into the pay become nothing, not a pay of $0.
        assert_eq!(gaps(|p| p.pay_min = Some(0)), ["pay_min"]);
        assert_eq!(gaps(|p| p.existing_vacancy = None), ["existing_vacancy"]);
        // "No" is an answer: a posting that gathers people for later roles may be published.
        assert_eq!(
            gaps(|p| p.existing_vacancy = Some(false)),
            Vec::<&str>::new()
        );
        assert_eq!(gaps(|p| p.uses_ai = None), ["uses_ai"]);
        assert_eq!(gaps(|p| p.uses_ai = Some(true)), Vec::<&str>::new());

        // Ontario's cap on the width of a range is pointed out, never refused.
        let range = |low: u32, high: u32, currency: Currency| {
            let mut posting = complete();
            (posting.pay_min, posting.pay_max, posting.currency) =
                (Some(low), Some(high), currency);
            assert_eq!(posting.problems("2026-12-12"), vec![]);
            cautions(&posting)
                .iter()
                .map(|caution| caution.phrase)
                .collect::<Vec<_>>()
        };
        assert_eq!(range(80_000, 130_000, Currency::Cad), Vec::<&str>::new());
        assert_eq!(range(80_000, 130_001, Currency::Cad), ["pay range"]);
        assert_eq!(range(150_000, 250_000, Currency::Cad), Vec::<&str>::new());
        assert_eq!(range(80_000, 140_000, Currency::Usd), Vec::<&str>::new());

        // Older drafts stored without the two answers still read, as unanswered.
        let old: Posting =
            serde_json::from_value(serde_json::json!({ "title": "Analyst" })).unwrap();
        assert_eq!((old.existing_vacancy, old.uses_ai), (None, None));
    }

    #[test]
    fn a_draft_may_be_half_written_but_not_oversized_and_reads_as_one_text() {
        assert_eq!(Posting::default().oversized(), None);
        let mut posting = complete();
        posting.title = "t".repeat(121);
        assert_eq!(posting.oversized().map(|found| found.field), Some("title"));
        let mut posting = complete();
        posting.skills = vec!["s".into(); 41];
        assert_eq!(posting.oversized().map(|found| found.field), Some("skills"));
        let mut posting = complete();
        posting.questions = vec!["q".repeat(401)];
        assert_eq!(
            posting.oversized().map(|found| found.field),
            Some("questions")
        );
        let mut posting = complete();
        posting.apply_to = format!("https://example.ca/{}", "a".repeat(500));
        assert_eq!(
            posting.oversized().map(|found| found.field),
            Some("apply_to")
        );

        let mut posting = complete();
        posting.preferred = vec![" dbt ".into(), String::new()];
        posting.benefits = "Health and dental from day one.".into();
        let text = posting.description();
        assert!(text.starts_with("You will build the reporting"));
        assert!(text.contains("\n\nWhat you will do\n- Build and maintain revenue dashboards"));
        assert!(text.contains("\n\nGood to have\n- dbt"));
        assert!(!text.contains("Skills"));
        assert!(text.ends_with("Health and dental from day one."));
    }

    #[test]
    fn a_link_shown_to_people_is_https_to_a_plain_host_and_cannot_mislead() {
        for good in [
            "https://example.ca",
            "https://careers.example.ca/jobs/1?ref=oria#apply",
            "https://example.ca:8443/a",
        ] {
            assert!(is_public_link(good), "{good}");
        }
        for bad in [
            "http://example.ca",
            "javascript:alert(1)",
            "https://",
            "https://localhost",
            "https://shopify.com@evil.example",
            "https://user:pass@evil.example/",
            "https://evil.example\\@shopify.com",
            "https://exa mple.ca",
            "https://example.ca/a\u{0}b",
            "https://.example.ca",
            "https://example.ca.",
            "https://[::1]/",
            "https://example.ca:port/",
            " https://example.ca",
        ] {
            assert!(!is_public_link(bad), "{bad}");
        }
    }
}
