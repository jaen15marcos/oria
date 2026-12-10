//! Filters, ranking, reasons and caches (spec 3.4).
//!
//! The hard filters and the full-text ranking are SQL in the server (`http::matching`);
//! this crate holds what code decides: a posting's level from its title, and the rerank of
//! the top postings with one readable reason each (`rerank`).

use profile::questions::Experience;
use profile::taxonomy::fold;

pub mod rerank;

/// A posting's level from its title, or `None` when the title does not say.
pub fn seniority(title: &str) -> Option<Experience> {
    let title = fold(title);
    let has = |words: &[&str]| {
        words
            .iter()
            .any(|word| profile::taxonomy::has_phrase(&title, word))
    };
    if has(&[
        "intern",
        "internship",
        "co-op",
        "coop",
        "new grad",
        "new graduate",
        "junior",
        "jr",
        "entry level",
        "entry-level",
        "graduate",
    ]) {
        Some(Experience::Early)
    } else if has(&[
        "senior",
        "sr",
        "staff",
        "principal",
        "lead",
        "director",
        "head of",
        "vp",
        "vice president",
        "chief",
        "distinguished",
    ]) {
        Some(Experience::Senior)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_comes_from_the_title() {
        assert_eq!(seniority("Senior Data Scientist"), Some(Experience::Senior));
        assert_eq!(seniority("Sr. Software Engineer"), Some(Experience::Senior));
        assert_eq!(
            seniority("Staff Engineer, Platform"),
            Some(Experience::Senior)
        );
        assert_eq!(
            seniority("Software Engineer Intern (Summer 2027)"),
            Some(Experience::Early)
        );
        assert_eq!(
            seniority("New Grad Software Engineer"),
            Some(Experience::Early)
        );
        assert_eq!(seniority("Data Scientist"), None);
        assert_eq!(seniority("Product Manager"), None);
        assert_eq!(seniority("Leadership coach"), None);
    }
}
