//! Tailoring, validation, quality rules, site accounts and submission (spec 3.6, 3.7, 7.1).
//!
//! Built so far (objectives 23 to 25, LOG #82): the tailored CV's shape, the validator that
//! refuses any claim without evidence, the change view, and the quality rules that decide
//! whether a role may be prepared at all. The model steps that write the tailored CV, its
//! storage and its screen come next; they must pass through `validate` before anything is
//! shown or sent ("no source, no send").

pub mod rules;
pub mod tailored;
pub mod validator;
