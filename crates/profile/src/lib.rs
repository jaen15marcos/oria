//! Questions, CV intake, the evidence profile and contributions.
//!
//! This crate holds the rules; the tables and routes are in `http`. `taxonomy` is the role
//! taxonomy and the city list (M1-04), `questions` the ten questions and what a valid answer
//! is (M1-03), `pay` the three pay bands of question 7.

pub mod cv;
#[cfg(test)]
mod hostile;
pub mod pay;
pub mod questions;
pub mod taxonomy;
pub mod testing;
