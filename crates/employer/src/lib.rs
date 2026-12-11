//! Company accounts and the roles employers post themselves (spec 7.1; the owner's request
//! of 2026-12-11). This crate holds the rules, with no database and no network: what a
//! posting is, when it is complete enough to publish, and which candidates it may be aimed
//! at. `http` stores postings and publishes them to the one job board.

pub mod posting;
