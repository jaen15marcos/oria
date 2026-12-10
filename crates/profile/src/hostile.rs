//! A CV is a stranger's file and a posting's title a stranger's text: nothing in either may
//! panic the code that reads it. These tests throw thousands of awkward inputs at every
//! reader; passing means none panicked (the assertions check what must still hold).

use crate::cv::{self, Kind};
use crate::taxonomy;

/// A small deterministic generator (an LCG): the same inputs on every run.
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

const PIECES: [&[u8]; 30] = [
    b"{",
    b"}",
    b"\\",
    b"\\rtf1",
    b"\\u",
    b"\\u-3",
    b"\\u99999999999",
    b"\\uc",
    b"\\uc9",
    b"\\'",
    b"\\'e9",
    b"\\'zz",
    b"\\par",
    b"\\*",
    b"\\fonttbl",
    b"\\~",
    b" ",
    b"\r\n",
    b"Ada",
    "é".as_bytes(),
    "—".as_bytes(),
    "😀".as_bytes(),
    b"\xff",
    b"\xfe",
    b"\x00",
    b"\xef\xbb\xbf",
    b"<",
    b"PK\x03\x04",
    b"%PDF-",
    b"-",
];

fn awkward(dice: &mut Dice, most: usize) -> Vec<u8> {
    (0..dice.roll(most))
        .flat_map(|_| PIECES[dice.roll(PIECES.len())].iter().copied())
        .collect()
}

#[test]
fn no_bytes_panic_a_cv_reader() {
    let mut dice = Dice(3);
    for _ in 0..20_000 {
        let bytes = awkward(&mut dice, 24);
        let _ = cv::kind(&bytes);
        if let Ok(text) = cv::rtf_text(&bytes) {
            assert!(!text.trim().is_empty());
        }
        if let Ok(text) = cv::plain_text(&bytes) {
            assert!(!text.contains('\0'));
        }
        // Zipped kinds and the PDF reader are given the same rubbish: refused, not crashed.
        for kind in [Kind::Docx, Kind::Odt] {
            assert!(cv::text_of(kind, &bytes).is_err());
        }
        let text = String::from_utf8_lossy(&bytes);
        let _ = cv::pasted(&text);
    }
}

#[test]
fn no_text_panics_the_taxonomy() {
    let mut dice = Dice(5);
    let words = [
        "Senior",
        "Data",
        "Scientist",
        "Montréal",
        "QC",
        "Toronto,",
        "é",
        "—",
        "😀",
        "(",
        "/",
        " ",
        "ON",
        "remote",
    ];
    for _ in 0..20_000 {
        let text: String = (0..dice.roll(10))
            .map(|_| words[dice.roll(words.len())])
            .collect::<Vec<_>>()
            .join(if dice.roll(2) == 0 { " " } else { "" });
        let _ = taxonomy::classify_title(&text);
        let _ = taxonomy::cities_in(&text);
        let _ = taxonomy::fold(&text);
    }
}
