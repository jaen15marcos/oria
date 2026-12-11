//! The validator (spec 3.6 rule 1): every claim in a tailored CV carries a reference to the
//! evidence, and says nothing the evidence does not. No source, no send.
//!
//! This is the deterministic pass, run on every CV: references exist, and no number or name
//! appears that its sources do not contain. A model pass that judges meaning (spec 6.1,
//! "Validate claims") comes after it and never instead of it.

use profile::cv::Evidence;

use crate::tailored::{TailoredCv, resolve};

/// Why a claim was refused, with the claim's place: section and claim index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub section: usize,
    pub claim: usize,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// The claim points at no evidence.
    Unsourced,
    /// A reference that names no line of the evidence.
    UnknownSource(String),
    /// A number (an amount, a percentage, a year) that its sources do not contain.
    NewNumber(String),
    /// A name or term (an employer, a tool, a credential) that its sources do not contain.
    NewName(String),
}

/// Words that start a sentence or are ordinary enough to carry no claim on their own.
const ORDINARY: [&str; 24] = [
    "a", "an", "and", "as", "at", "by", "for", "from", "in", "into", "of", "on", "or", "the", "to",
    "with", "over", "across", "per", "via", "while", "through", "within", "using",
];

/// Number words and their values: a rewrite that turns "five years" into "fifteen years"
/// changes a number as surely as one that turns 5 into 15.
const NUMBER_WORDS: [(&str, u32); 32] = [
    ("zero", 0),
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
    ("sixty", 60),
    ("seventy", 70),
    ("eighty", 80),
    ("ninety", 90),
    ("hundred", 100),
    ("thousand", 1_000),
    ("million", 1_000_000),
    ("dozen", 12),
];

fn number_word(word: &str) -> Option<u32> {
    let lower = word.to_lowercase();
    // "twenty-five" is one number.
    if let Some((tens, units)) = lower.split_once('-') {
        let value = |part: &str| {
            NUMBER_WORDS
                .iter()
                .find(|(w, _)| *w == part)
                .map(|(_, v)| *v)
        };
        return match (value(tens), value(units)) {
            (Some(tens @ 20..=90), Some(units @ 1..=9)) => Some(tens + units),
            _ => None,
        };
    }
    NUMBER_WORDS
        .iter()
        .find(|(w, _)| *w == lower)
        .map(|(_, v)| *v)
}

/// The numbers of a text, each as written and as a value to compare: digits ("40", "2,000")
/// and number words ("five", "twenty-five").
fn numbers(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut current = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (!current.is_empty() && matches!(c, '.' | ',')) {
            current.push(c);
        } else if !current.is_empty() {
            let number = current.trim_end_matches(['.', ',']).replace(',', "");
            found.push((number.clone(), number));
            current.clear();
        }
    }
    for word in words(text) {
        if let Some(value) = number_word(&word) {
            found.push((word, value.to_string()));
        }
    }
    found
}

/// The words of a text as they are compared: split on spaces and punctuation that separates
/// words, trimmed of punctuation at either end, lower-cased, and a possessive "'s" dropped.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '(' | ')' | '/' | '"'))
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '#'))
        .filter(|word| !word.is_empty())
        .map(|word| {
            let lower = word.to_lowercase();
            match lower
                .strip_suffix("'s")
                .or_else(|| lower.strip_suffix("\u{2019}s"))
            {
                Some(stem) if !stem.is_empty() => stem.to_owned(),
                _ => lower,
            }
        })
        .collect()
}

/// Capitalised words after the first, and words with a capital or digit inside (SQL, Node.js,
/// B2B): the names a rewrite could invent. A plain capitalised first word is not checked,
/// because every sentence starts with one ("Built", "Led"); a name invented there is left to
/// the model pass.
fn names(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '(' | ')' | '/' | '"'))
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '#'))
        .filter(|word| !word.is_empty())
        .enumerate()
        .filter(|(at, word)| {
            let mut chars = word.chars();
            let first_upper = chars.next().is_some_and(char::is_uppercase);
            let inner_upper = word.chars().skip(1).any(char::is_uppercase);
            (first_upper && *at > 0 || inner_upper)
                && !ORDINARY.contains(&word.to_lowercase().as_str())
        })
        .map(|(_, word)| word.to_owned())
        .collect()
}

/// Every problem in the CV; empty means it may be shown and sent.
pub fn validate(evidence: &Evidence, cv: &TailoredCv) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (section_at, section) in cv.sections.iter().enumerate() {
        for (claim_at, claim) in section.claims.iter().enumerate() {
            let mut problem = |kind| {
                problems.push(Problem {
                    section: section_at,
                    claim: claim_at,
                    kind,
                })
            };
            if claim.sources.is_empty() {
                problem(Kind::Unsourced);
                continue;
            }
            let mut sources = String::new();
            for path in &claim.sources {
                match resolve(evidence, path) {
                    Some(text) => {
                        sources.push_str(&text);
                        sources.push('\n');
                    }
                    None => problem(Kind::UnknownSource(path.clone())),
                }
            }
            let source_numbers: Vec<String> = numbers(&sources)
                .into_iter()
                .map(|(_, value)| value)
                .collect();
            for (written, value) in numbers(&claim.text) {
                if !source_numbers.contains(&value) {
                    problem(Kind::NewNumber(written));
                }
            }
            // A name counts only as a whole word of its sources: "R" is not in "Wrote", nor
            // "AWS" in "laws".
            let source_words: Vec<String> = words(&sources);
            for name in names(&claim.text) {
                let wanted = words(&name).join(" ");
                if !source_words.contains(&wanted) {
                    problem(Kind::NewName(name));
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailored::{Claim, Section, changes};
    use profile::cv::{Job, School};

    fn evidence() -> Evidence {
        Evidence {
            summary: None,
            experience: vec![Job {
                employer: "Shopify".into(),
                title: "Data Analyst".into(),
                start: Some("2022".into()),
                end: Some("present".into()),
                lines: vec![
                    "Built weekly revenue dashboards in SQL and Python for merchant success".into(),
                    "Cut the monthly reporting cycle from 5 days to 2 by automating exports".into(),
                ],
            }],
            education: vec![School {
                institution: "University of Waterloo".into(),
                credential: Some("BMath, Statistics".into()),
                year: Some("2020".into()),
            }],
            skills: vec!["Looker".into(), "A/B testing".into()],
            projects: vec![],
        }
    }

    fn cv(claims: Vec<Claim>) -> TailoredCv {
        TailoredCv {
            sections: vec![Section {
                heading: "Experience".into(),
                claims,
            }],
        }
    }

    fn claim(text: &str, sources: &[&str]) -> Claim {
        Claim {
            text: text.into(),
            sources: sources.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn faithful_rewrites_pass() {
        let good = cv(vec![
            claim("Data Analyst at Shopify since 2022", &["experience.0"]),
            claim(
                "Automated exports, cutting monthly reporting from 5 days to 2",
                &["experience.0.lines.1"],
            ),
            claim(
                "Revenue dashboards in SQL and Python, used by merchant success",
                &["experience.0.lines.0"],
            ),
            claim(
                "Statistics degree, University of Waterloo, 2020",
                &["education.0"],
            ),
            claim("Looker; A/B testing", &["skills.0", "skills.1"]),
        ]);
        assert_eq!(validate(&evidence(), &good), vec![]);
    }

    #[test]
    fn unsourced_unknown_and_invented_claims_are_refused() {
        let bad = cv(vec![
            claim("Led a team of analysts", &[]),
            claim("Built dashboards", &["experience.4.lines.0"]),
            claim("Cut reporting time by 60%", &["experience.0.lines.1"]),
            claim(
                "Built dashboards in SQL, Python and Tableau",
                &["experience.0.lines.0"],
            ),
            claim("Data Analyst at Shopify since 2019", &["experience.0"]),
        ]);
        let kinds: Vec<(usize, Kind)> = validate(&evidence(), &bad)
            .into_iter()
            .map(|p| (p.claim, p.kind))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (0, Kind::Unsourced),
                (1, Kind::UnknownSource("experience.4.lines.0".into())),
                (2, Kind::NewNumber("60".into())),
                (3, Kind::NewName("Tableau".into())),
                (4, Kind::NewNumber("2019".into())),
            ]
        );
    }

    #[test]
    fn the_change_view_puts_each_line_beside_its_evidence() {
        let view = changes(
            &evidence(),
            &cv(vec![claim(
                "Looker and A/B testing",
                &["skills.0", "skills.1", "skills.9"],
            )]),
        );
        assert_eq!(view.len(), 1);
        assert_eq!(view[0].heading, "Experience");
        assert_eq!(
            view[0].evidence,
            vec![
                ("skills.0".into(), "Looker".into()),
                ("skills.1".into(), "A/B testing".into())
            ]
        );
        assert_eq!(resolve(&evidence(), "summary"), None);
        assert_eq!(resolve(&evidence(), "projects.0"), None);
        assert_eq!(resolve(&evidence(), "experience.x"), None);
    }

    #[test]
    fn numbers_and_names_are_read_as_a_reader_would() {
        let values = |text: &str| -> Vec<String> {
            numbers(text).into_iter().map(|(_, value)| value).collect()
        };
        assert_eq!(
            values("C$1,200,000 in 2023, up 4.5%."),
            vec!["1200000", "2023", "4.5"]
        );
        assert_eq!(
            values("Five years, twenty-five clients and a dozen reports"),
            vec!["5", "25", "12"]
        );
        assert_eq!(
            names("Built dashboards in Looker for the B2B team"),
            vec!["Looker", "B2B"]
        );
        assert_eq!(
            words("Shopify's API, end-to-end"),
            vec!["shopify", "api", "end-to-end"]
        );
    }

    /// A claim may say only what its one line says. Each case is a way a rewrite could add to it.
    fn added(line: &str, claim: &str) -> Vec<Kind> {
        let evidence = Evidence {
            summary: Some(line.to_owned()),
            ..Evidence::default()
        };
        let cv = TailoredCv {
            sections: vec![Section {
                heading: "Summary".into(),
                claims: vec![Claim {
                    text: claim.into(),
                    sources: vec!["summary".into()],
                }],
            }],
        };
        validate(&evidence, &cv)
            .into_iter()
            .map(|problem| problem.kind)
            .collect()
    }

    #[test]
    fn a_name_counts_only_as_a_whole_word_and_a_number_word_by_its_value() {
        // A name hidden inside another word of the line is not in it.
        assert_eq!(
            added(
                "Wrote monthly risk summaries",
                "Wrote monthly risk summaries in R"
            ),
            vec![Kind::NewName("R".into())]
        );
        assert_eq!(
            added("Read the privacy laws", "Read the privacy laws on AWS"),
            vec![Kind::NewName("AWS".into())]
        );
        assert_eq!(
            added(
                "Wrote excellent reports",
                "Wrote excellent reports in Excel"
            ),
            vec![Kind::NewName("Excel".into())]
        );
        // A number written out is still a number.
        assert_eq!(
            added(
                "Analyst with five years of SQL",
                "Analyst with fifteen years of SQL"
            ),
            vec![Kind::NewNumber("fifteen".into())]
        );
        // What the line does say may be said again, in another form of the same word.
        assert_eq!(
            added(
                "Five years with Shopify",
                "Shopify's analyst for five years"
            ),
            Vec::new()
        );
        assert_eq!(
            added("Built 5 dashboards", "Built five dashboards"),
            Vec::new()
        );
        assert_eq!(
            added(
                "Built dashboards in SQL and Excel",
                "Built Excel and SQL dashboards"
            ),
            Vec::new()
        );
    }
}
