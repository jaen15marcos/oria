//! The role taxonomy and the Canadian city list (spec 3.2 questions 3 and 5). Both are data
//! files in `crates/profile/data`, compiled in and checked by the tests below.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Family {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Role {
    pub id: String,
    pub label: String,
    pub family: String,
    /// The 2021 National Occupational Classification unit group.
    pub noc: String,
    /// Lowercase phrases that, as whole words in a posting's title, mean this role.
    pub titles: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct City {
    pub id: String,
    pub name: String,
    /// The two-letter province or territory code.
    pub province: String,
}

impl City {
    /// What the picker shows: "Toronto, ON".
    pub fn label(&self) -> String {
        format!("{}, {}", self.name, self.province)
    }
}

#[derive(Deserialize)]
struct RolesFile {
    families: Vec<Family>,
    roles: Vec<Role>,
}

#[derive(Deserialize)]
struct CitiesFile {
    cities: Vec<City>,
}

fn roles_file() -> &'static RolesFile {
    static FILE: OnceLock<RolesFile> = OnceLock::new();
    FILE.get_or_init(|| {
        serde_json::from_str(include_str!("../data/roles.json"))
            .expect("data/roles.json is checked by the tests")
    })
}

fn cities_file() -> &'static CitiesFile {
    static FILE: OnceLock<CitiesFile> = OnceLock::new();
    FILE.get_or_init(|| {
        serde_json::from_str(include_str!("../data/cities.json"))
            .expect("data/cities.json is checked by the tests")
    })
}

pub fn families() -> &'static [Family] {
    &roles_file().families
}

pub fn roles() -> &'static [Role] {
    &roles_file().roles
}

pub fn cities() -> &'static [City] {
    &cities_file().cities
}

pub fn role(id: &str) -> Option<&'static Role> {
    roles().iter().find(|role| role.id == id)
}

pub fn city(id: &str) -> Option<&'static City> {
    cities().iter().find(|city| city.id == id)
}

/// The family of the first role, which decides the options of question 6.
pub fn family_of(role_ids: &[String]) -> Option<&'static str> {
    role_ids
        .iter()
        .find_map(|id| role(id))
        .map(|role| role.family.as_str())
}

/// Accents and case removed, so "Montréal" and "MONTREAL" compare equal.
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'û' | 'ù' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// The cities a posting's location names ("Toronto, ON; Vancouver" is two). A name shared
/// by two provinces counts only with its province; the longer of two nested names wins.
pub fn cities_in(location: &str) -> Vec<&'static City> {
    let text = fold(location);
    let found: Vec<&'static City> = cities()
        .iter()
        .filter(|city| {
            let name = fold(&city.name);
            if !has_phrase(&text, &name) {
                return false;
            }
            let shared = cities()
                .iter()
                .filter(|other| fold(&other.name) == name)
                .count()
                > 1;
            !shared || has_phrase(&text, &city.province.to_lowercase())
        })
        .collect();
    // "Richmond Hill" is not also Richmond, nor "North Vancouver" also Vancouver.
    found
        .iter()
        .copied()
        .filter(|city| {
            let name = fold(&city.name);
            !found.iter().any(|other| {
                let longer = fold(&other.name);
                longer.len() > name.len() && has_phrase(&longer, &name)
            })
        })
        .collect()
}

/// Every role whose title phrases appear as whole words in `title`, in taxonomy order.
pub fn classify_title(title: &str) -> Vec<&'static Role> {
    let title = title.to_lowercase();
    roles()
        .iter()
        .filter(|role| role.titles.iter().any(|phrase| has_phrase(&title, phrase)))
        .collect()
}

/// Whether `phrase` occurs in `text` with no letter or digit right before or after it.
pub fn has_phrase(text: &str, phrase: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(phrase).any(|(at, found)| {
        let before = text[..at].chars().next_back();
        let after = text[at + found.len()..].chars().next();
        !word(before) && !word(after)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_role_is_complete_unique_and_in_a_known_family() {
        let families: HashSet<_> = families().iter().map(|f| f.id.as_str()).collect();
        assert_eq!(families, HashSet::from(["tech", "finance"]));
        let mut ids = HashSet::new();
        let mut phrases = HashSet::new();
        assert!(roles().len() >= 20);
        for role in roles() {
            assert!(ids.insert(role.id.as_str()), "{} twice", role.id);
            assert!(families.contains(role.family.as_str()), "{}", role.id);
            assert!(
                role.noc.len() == 5 && role.noc.bytes().all(|b| b.is_ascii_digit()),
                "{}: {}",
                role.id,
                role.noc
            );
            assert!(
                !role.label.is_empty() && !role.titles.is_empty(),
                "{}",
                role.id
            );
            for phrase in &role.titles {
                assert_eq!(phrase, &phrase.trim().to_lowercase(), "{}", role.id);
                assert!(phrases.insert(phrase.as_str()), "{phrase} in two roles");
            }
        }
        // The examples spec 3.2 names are all there.
        for id in [
            "data-scientist",
            "machine-learning-engineer",
            "software-engineer",
            "product-manager",
        ] {
            assert!(role(id).is_some(), "{id}");
        }
    }

    #[test]
    fn every_city_is_unique_and_every_capital_is_listed() {
        let provinces = [
            "AB", "BC", "MB", "NB", "NL", "NS", "NT", "NU", "ON", "PE", "QC", "SK", "YT",
        ];
        let mut ids = HashSet::new();
        for city in cities() {
            assert!(ids.insert(city.id.as_str()), "{} twice", city.id);
            assert!(provinces.contains(&city.province.as_str()), "{}", city.id);
            assert!(
                city.id
                    .ends_with(&format!("-{}", city.province.to_lowercase()))
            );
            assert!(
                city.id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
        }
        let capitals = [
            "victoria-bc",
            "edmonton-ab",
            "regina-sk",
            "winnipeg-mb",
            "toronto-on",
            "quebec-city-qc",
            "fredericton-nb",
            "halifax-ns",
            "charlottetown-pe",
            "st-john-s-nl",
            "whitehorse-yt",
            "yellowknife-nt",
            "iqaluit-nu",
        ];
        for id in capitals {
            assert!(city(id).is_some(), "{id}");
        }
        assert_eq!(city("montreal-qc").unwrap().label(), "Montréal, QC");
    }

    #[test]
    fn titles_are_classified_by_whole_words() {
        let ids = |title: &str| {
            classify_title(title)
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids("Senior Software Engineer, Payments"),
            ["software-engineer"]
        );
        assert_eq!(
            ids("Machine Learning Engineer II"),
            ["machine-learning-engineer"]
        );
        assert_eq!(ids("Data Engineer"), ["data-engineer"]);
        assert_eq!(ids("Staff Accountant (Contract)"), ["accountant"]);
        assert_eq!(ids("Product Manager - Growth"), ["product-manager"]);
        assert!(ids("Sales Representative").is_empty());
        // "sre" inside a word, or "cfo" inside another, is not the role.
        assert!(ids("Pressroom operator").is_empty());
        assert!(has_phrase("lead sre, platform", "sre"));
        assert!(!has_phrase("mesre", "sre"));
        assert_eq!(
            family_of(&["accountant".into(), "data-scientist".into()]),
            Some("finance")
        );
        assert_eq!(family_of(&["nothing".into()]), None);
    }

    #[test]
    fn locations_name_cities_with_or_without_accents() {
        let ids = |text: &str| {
            cities_in(text)
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids("Toronto, ON; Vancouver, BC"),
            ["toronto-on", "vancouver-bc"]
        );
        assert_eq!(ids("MONTREAL, Quebec"), ["montreal-qc"]);
        assert_eq!(ids("Québec City"), ["quebec-city-qc"]);
        assert_eq!(ids("Richmond, BC"), ["richmond-bc"]);
        assert_eq!(ids("Richmond Hill, ON"), ["richmond-hill-on"]);
        assert_eq!(ids("North Vancouver"), ["north-vancouver-bc"]);
        assert!(ids("Remote").is_empty());
        assert_eq!(fold("Ça, ÉTÉ, naïve, Lévis"), "ca, ete, naive, levis");
    }
}
