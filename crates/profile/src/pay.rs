//! The three pay bands of question 7: computed for this person from the posted ranges of
//! jobs that fit their roles and city (passed in), or from a fallback table while the job
//! index holds too few (spec 3.2).

use crate::questions::Experience;

/// Fewer posted ranges than this and the fallback table is used.
pub const MIN_OBSERVED: usize = 8;
const STEP: u32 = 5_000;

/// Three increasing yearly base-pay floors in Canadian dollars.
pub fn bands(family: &str, experience: Experience, observed_midpoints: &[u32]) -> [u32; 3] {
    if observed_midpoints.len() >= MIN_OBSERVED {
        let mut sorted = observed_midpoints.to_vec();
        sorted.sort_unstable();
        let at = |q: usize| sorted[(sorted.len() - 1) * q / 4];
        return increasing([at(1), at(2), at(3)].map(|pay| pay / STEP * STEP));
    }
    fallback(family, experience)
}

/// OWNER CONFIRM: starting figures until the job index has enough posted ranges.
fn fallback(family: &str, experience: Experience) -> [u32; 3] {
    match (family, experience) {
        ("finance", Experience::Early) => [55_000, 65_000, 75_000],
        ("finance", Experience::Mid) => [75_000, 95_000, 115_000],
        ("finance", Experience::Senior) => [115_000, 140_000, 170_000],
        (_, Experience::Early) => [70_000, 85_000, 100_000],
        (_, Experience::Mid) => [100_000, 125_000, 150_000],
        (_, Experience::Senior) => [150_000, 180_000, 210_000],
    }
}

/// Each band at least one step above the one before, so the three options always differ.
fn increasing(mut bands: [u32; 3]) -> [u32; 3] {
    for i in 1..3 {
        if bands[i] < bands[i - 1] + STEP {
            bands[i] = bands[i - 1] + STEP;
        }
    }
    bands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_few_postings_use_the_fallback_table() {
        assert_eq!(
            bands("tech", Experience::Mid, &[90_000; 7]),
            [100_000, 125_000, 150_000]
        );
        assert_eq!(
            bands("finance", Experience::Early, &[]),
            [55_000, 65_000, 75_000]
        );
        for family in ["tech", "finance"] {
            for experience in Experience::ALL {
                let [a, b, c] = bands(family, *experience, &[]);
                assert!(a < b && b < c);
            }
        }
    }

    #[test]
    fn enough_postings_give_quartiles_rounded_down_and_increasing() {
        let observed: Vec<u32> = (0..9).map(|n| 80_000 + n * 10_000).collect();
        assert_eq!(
            bands("tech", Experience::Mid, &observed),
            [100_000, 120_000, 140_000]
        );
        assert_eq!(
            bands("tech", Experience::Mid, &[101_234; 8]),
            [100_000, 105_000, 110_000]
        );
    }
}
