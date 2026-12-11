//! Board answers are other people's data: nothing in one may panic a parser, because a panic
//! costs the worker a whole turn. These tests throw thousands of awkward texts and mangled
//! answers at every parser; passing means none panicked (the assertions check what must
//! still hold).

use serde_json::Value;

use crate::{Source, html, pay, postings};

/// A small deterministic generator (an LCG): the same texts on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % sides
    }
}

/// Pieces that have broken text code before: characters of two, three and four bytes beside
/// the markers the parsers look for.
const PIECES: [&str; 28] = [
    "$",
    "$120,000",
    "$95K",
    " - ",
    " – ",
    " to ",
    "CA",
    "US",
    "USD",
    " per hour",
    "é",
    "—",
    "’",
    "😀",
    "&",
    "&amp;",
    "&#233;",
    "&#x1F600;",
    "&#xFFFFFFFF;",
    ";",
    "<",
    ">",
    "<p>",
    "</li",
    "remote",
    ",",
    " ",
    "0.5",
];

fn awkward(dice: &mut Dice) -> String {
    (0..dice.roll(12))
        .map(|_| PIECES[dice.roll(PIECES.len())])
        .collect()
}

#[test]
fn no_text_panics_the_pay_or_html_readers() {
    let mut dice = Dice(7);
    for _ in 0..20_000 {
        let text = awkward(&mut dice);
        if let Some(found) = pay::from_text(&text) {
            assert!(found.min <= found.max, "{text}");
        }
        let plain = html::to_text(&html::unescape(&text));
        assert!(!plain.contains("<p>"), "{text}");
        let _ = crate::is_canadian(&text);
        let _ = crate::remote_in_canada(&text);
        let _ = crate::dedupe_key(&text, &text, &text, Some(&text));
    }
}

/// Every string, number, flag and null of `value` swapped for something of another shape.
fn mangle(value: &mut Value, dice: &mut Dice) {
    match value {
        Value::Object(map) => map.values_mut().for_each(|inner| mangle(inner, dice)),
        Value::Array(list) => {
            if dice.roll(8) == 0 {
                list.clear();
            }
            list.iter_mut().for_each(|inner| mangle(inner, dice));
        }
        leaf => {
            if dice.roll(3) == 0 {
                *leaf = match dice.roll(7) {
                    0 => Value::Null,
                    1 => Value::String(awkward(dice)),
                    2 => Value::from(-1),
                    3 => Value::from(f64::MAX),
                    4 => Value::Bool(true),
                    5 => Value::Array(vec![]),
                    _ => Value::String("2026-12-09 10:27:3é UTC".into()),
                };
            }
        }
    }
}

#[test]
fn no_mangled_answer_panics_a_board_parser() {
    let fixtures = [
        (
            Source::Greenhouse,
            include_str!("../tests/fixtures/greenhouse.json"),
        ),
        (Source::Lever, include_str!("../tests/fixtures/lever.json")),
        (Source::Ashby, include_str!("../tests/fixtures/ashby.json")),
        (
            Source::SmartRecruiters,
            include_str!("../tests/fixtures/smartrecruiters.json"),
        ),
        (
            Source::Workable,
            include_str!("../tests/fixtures/workable.json"),
        ),
        (
            Source::Recruitee,
            include_str!("../tests/fixtures/recruitee.json"),
        ),
    ];
    let mut dice = Dice(11);
    for (source, text) in fixtures {
        let answer: Value = serde_json::from_str(text).unwrap();
        assert!(
            !postings(source, &answer).is_empty(),
            "{source:?}: the fixture has Canadian postings"
        );
        for _ in 0..500 {
            let mut mangled = answer.clone();
            mangle(&mut mangled, &mut dice);
            for posting in postings(source, &mangled) {
                assert!(!posting.title.is_empty() && !posting.external_id.is_empty());
                assert!(posting.description.chars().count() <= crate::MAX_DESCRIPTION);
            }
            let _ = crate::count(source, &mangled);
            let _ = crate::board_name(source, &mangled);
            let _ = crate::adzuna::postings(&mangled);
        }
    }
    // Answers that are not the expected shape at all.
    for odd in [
        "null",
        "[]",
        "\"text\"",
        "{\"jobs\": 3}",
        "{\"content\": {}}",
        "{\"results\": [1, null, {}]}",
    ] {
        let answer: Value = serde_json::from_str(odd).unwrap();
        for source in Source::BOARDS {
            assert!(postings(source, &answer).is_empty());
        }
        assert!(crate::adzuna::postings(&answer).is_empty());
    }
}

/// Pieces of a careers page and of a robots.txt file, to throw beside the awkward text.
const PAGE_PIECES: [&str; 18] = [
    "<script type=\"application/ld+json\">",
    "<SCRIPT TYPE='application/ld+json'>",
    "</script>",
    "<script",
    "{\"@type\":\"JobPosting\",\"title\":\"",
    "\"validThrough\":\"2026-1",
    "\"@graph\":[",
    "]",
    "}",
    "\"",
    "\\",
    "User-agent: *\n",
    "User-agent: oria\n",
    "Disallow: /",
    "Allow: /careers",
    "*",
    "$",
    "\n",
];

#[test]
fn no_page_or_robots_file_panics_the_careers_readers() {
    let job = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "JobPosting",
        "title": "Data Analyst",
        "url": "https://northwind.example/careers/1",
        "identifier": {"@type": "PropertyValue", "value": "R-1"},
        "hiringOrganization": {"@type": "Organization", "name": "Northwind"},
        "jobLocation": {"@type": "Place", "address": {"addressLocality": "Toronto", "addressRegion": "ON", "addressCountry": "CA"}},
        "baseSalary": {"currency": "CAD", "value": {"minValue": 90000, "maxValue": 110000, "unitText": "YEAR"}},
        "datePosted": "2026-12-01",
        "validThrough": "2027-01-31",
        "description": "<p>SQL &amp; Python</p>"
    });
    let mut dice = Dice(11);
    let mut read = 0;
    for round in 0..20_000 {
        // Half the pages are a real JobPosting with its fields swapped for other shapes, half
        // are pieces of markup, JSON and text in any order.
        let page = if round % 2 == 0 {
            let mut mangled = job.clone();
            mangle(&mut mangled, &mut dice);
            format!(
                "{}<script type=\"application/ld+json\">{mangled}</script>{}",
                awkward(&mut dice),
                awkward(&mut dice)
            )
        } else {
            (0..dice.roll(16))
                .map(|_| {
                    if dice.roll(2) == 0 {
                        PAGE_PIECES[dice.roll(PAGE_PIECES.len())].to_owned()
                    } else {
                        awkward(&mut dice)
                    }
                })
                .collect()
        };
        for found in
            crate::jsonld::postings(&page, "https://northwind.example/careers", "2026-12-11")
        {
            read += 1;
            assert!(!found.title.trim().is_empty(), "{page}");
            assert!(found.url.starts_with("https://"), "{page}");
            if let Some(pay) = found.pay {
                assert!(pay.min <= pay.max, "{page}");
            }
        }
        let path = awkward(&mut dice);
        let first = crate::robots::allows(&page, "oria", &path);
        assert_eq!(first, crate::robots::allows(&page, "oria", &path));
    }
    // The checks above ran on many roles, not on none.
    assert!(read > 1_000, "{read} roles read");
}
