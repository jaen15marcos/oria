//! A tailored CV: sections of claims, each claim pointing at the evidence lines it rests on.
//! Evidence lines are addressed by path into the evidence profile:
//! `experience.0` (the role itself: title, employer, dates), `experience.0.lines.2`,
//! `education.1`, `skills.3`, `projects.0`, `projects.0.lines.1`, `summary`.

use profile::cv::Evidence;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub text: String,
    #[serde(default)]
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// A standard heading ("Experience", "Education", "Skills", "Projects", "Summary").
    pub heading: String,
    pub claims: Vec<Claim>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TailoredCv {
    pub sections: Vec<Section>,
}

/// The text of the evidence line at `path`, or `None` when there is no such line.
pub fn resolve(evidence: &Evidence, path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('.').collect();
    let index = |at: usize| parts.get(at).and_then(|part| part.parse::<usize>().ok());
    match parts.as_slice() {
        ["summary"] => evidence.summary.clone(),
        ["experience", _] => evidence.experience.get(index(1)?).map(|job| {
            let dates = [job.start.as_deref(), job.end.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" to ");
            format!("{}, {}, {dates}", job.title, job.employer)
        }),
        ["experience", _, "lines", _] => evidence
            .experience
            .get(index(1)?)?
            .lines
            .get(index(3)?)
            .cloned(),
        ["education", _] => evidence.education.get(index(1)?).map(|school| {
            [
                Some(school.institution.as_str()),
                school.credential.as_deref(),
                school.year.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
        }),
        ["skills", _] => evidence.skills.get(index(1)?).cloned(),
        ["projects", _] => evidence
            .projects
            .get(index(1)?)
            .map(|project| project.name.clone()),
        ["projects", _, "lines", _] => evidence
            .projects
            .get(index(1)?)?
            .lines
            .get(index(3)?)
            .cloned(),
        _ => None,
    }
}

/// One line of the change view (spec 3.7): the tailored line beside the evidence it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub heading: String,
    pub tailored: String,
    /// `(path, original text)` for each source; a path that resolves to nothing is left out
    /// (the validator refuses such a CV before anyone sees it).
    pub evidence: Vec<(String, String)>,
}

/// The change view of a whole CV, in reading order.
pub fn changes(evidence: &Evidence, cv: &TailoredCv) -> Vec<Change> {
    cv.sections
        .iter()
        .flat_map(|section| {
            section.claims.iter().map(|claim| Change {
                heading: section.heading.clone(),
                tailored: claim.text.clone(),
                evidence: claim
                    .sources
                    .iter()
                    .filter_map(|path| resolve(evidence, path).map(|text| (path.clone(), text)))
                    .collect(),
            })
        })
        .collect()
}
