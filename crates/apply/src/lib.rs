//! Tailoring, validation, quality rules, site accounts and submission (spec 3.6, 3.7, 7.1).
//!
//! Built so far (objectives 23 to 25, LOG #82; step 35): the tailored CV's shape, the
//! validator that refuses any claim without evidence, the change view, the quality rules that
//! decide whether a role may be prepared at all, and the three model steps that write a
//! tailored CV (`tailor`), whose answers pass through `validate` before anything is stored
//! ("no source, no send"). Its screen comes next (step 36).

pub mod rules;
pub mod tailor;
pub mod tailored;
pub mod validator;
