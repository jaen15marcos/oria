//! Sign-in methods and roles (spec 3.1). This crate holds the rules that need no database:
//! what an email address and a password must be, how a password is hashed and checked, and
//! what a session token is. The tables and routes are in the `http` crate, which owns sessions.

use std::sync::OnceLock;

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};

/// The shortest password accepted, in characters.
pub const PASSWORD_MIN: usize = 10;
/// The longest password accepted, in characters: argon2 is slow on purpose, and a megabyte of
/// password would make sign-in a way to tie up the server.
pub const PASSWORD_MAX: usize = 128;
/// The longest email address accepted (RFC 5321 path limit).
pub const EMAIL_MAX: usize = 254;

/// The address in the form it is stored and compared: trimmed and lower-cased. `None` when it
/// is not an address: exactly one `@`, something before it, a dot inside the part after it,
/// no spaces or control characters, at most [`EMAIL_MAX`] bytes.
pub fn normalize_email(input: &str) -> Option<String> {
    let email = input.trim().to_lowercase();
    if email.is_empty() || email.len() > EMAIL_MAX {
        return None;
    }
    if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (local, domain) = email.split_once('@')?;
    if local.is_empty() || domain.contains('@') {
        return None;
    }
    let dot = domain.find('.')?;
    if dot == 0 || domain.ends_with('.') || domain.contains("..") {
        return None;
    }
    Some(email)
}

/// Why a password is refused, as a message for the person typing it.
pub fn password_problem(password: &str) -> Option<&'static str> {
    let length = password.chars().count();
    if length < PASSWORD_MIN {
        Some("Use at least 10 characters.")
    } else if length > PASSWORD_MAX {
        Some("Use at most 128 characters.")
    } else {
        None
    }
}

/// The argon2id hash of `password` with a fresh random salt, in the PHC string form that
/// [`verify_password`] reads. Panics only if the operating system cannot give random bytes.
pub fn hash_password(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes())
        .expect("the operating system gives random bytes for a salt")
        .to_string()
}

/// Whether `password` matches `stored`. A stored value that is not a hash never matches.
pub fn verify_password(password: &str, stored: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), stored)
        .is_ok()
}

/// Does the work of a password check against a hash nobody has, so that signing in with an
/// unknown address takes as long as with a known one and the time does not tell them apart.
pub fn verify_against_nothing(password: &str) {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let dummy = DUMMY.get_or_init(|| hash_password("a password that belongs to nobody"));
    let _ = verify_password(password, dummy);
}

/// A new session token: the value for the cookie (64 hex characters, 256 random bits) and the
/// SHA-256 of it, which is all the database keeps. A stolen database therefore holds no
/// session anyone can use.
pub fn new_session_token() -> (String, [u8; 32]) {
    let bytes: [u8; 32] = rand::random();
    let value = hex(&bytes);
    let hash = session_token_hash(&value);
    (value, hash)
}

/// The SHA-256 of a token value, as stored.
pub fn session_token_hash(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

/// Whether `value` has the shape of a token this crate made: 64 lower-case hex characters.
/// Anything else is refused before the database is asked.
pub fn is_session_token(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_trimmed_and_lower_cased() {
        assert_eq!(
            normalize_email("  Ada.Lovelace@Example.CA "),
            Some("ada.lovelace@example.ca".to_owned())
        );
    }

    #[test]
    fn email_that_is_not_an_address_is_refused() {
        for bad in [
            "",
            "   ",
            "no-at-sign.ca",
            "@example.ca",
            "ada@",
            "ada@example",
            "ada@.example.ca",
            "ada@example.ca.",
            "ada@example..ca",
            "ada@@example.ca",
            "ada@exa@mple.ca",
            "ada lovelace@example.ca",
            "ada@exam\nple.ca",
            "ada\u{0}@example.ca",
        ] {
            assert_eq!(normalize_email(bad), None, "{bad:?}");
        }
        let long = format!("{}@example.ca", "a".repeat(EMAIL_MAX));
        assert_eq!(normalize_email(&long), None);
    }

    #[test]
    fn password_length_is_counted_in_characters() {
        assert!(password_problem("123456789").is_some());
        assert!(password_problem("1234567890").is_none());
        // Ten characters, more than ten bytes.
        assert!(password_problem("éééééééééé").is_none());
        assert!(password_problem(&"x".repeat(PASSWORD_MAX)).is_none());
        assert!(password_problem(&"x".repeat(PASSWORD_MAX + 1)).is_some());
    }

    #[test]
    fn a_hash_verifies_its_password_and_no_other() {
        let hash = hash_password("correct horse battery");
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(!hash.contains("correct horse battery"));
        assert!(verify_password("correct horse battery", &hash));
        assert!(!verify_password("correct horse batterY", &hash));
        assert!(!verify_password("", &hash));
    }

    #[test]
    fn the_same_password_hashes_differently_each_time() {
        assert_ne!(
            hash_password("same password"),
            hash_password("same password")
        );
    }

    #[test]
    fn a_stored_value_that_is_not_a_hash_never_matches() {
        for stored in ["", "plain text", "$argon2id$broken"] {
            assert!(!verify_password("plain text", stored), "{stored:?}");
        }
        verify_against_nothing("anything");
    }

    #[test]
    fn session_tokens_are_random_hex_and_stored_only_as_a_hash() {
        let (first, first_hash) = new_session_token();
        let (second, _) = new_session_token();
        assert_ne!(first, second);
        assert!(is_session_token(&first), "{first}");
        assert_eq!(session_token_hash(&first), first_hash);
        assert_ne!(&first_hash[..], first.as_bytes());
    }

    #[test]
    fn only_the_token_shape_is_accepted() {
        assert!(is_session_token(&"a".repeat(64)));
        for bad in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "A".repeat(64),
            "g".repeat(64),
            format!("{} ", "a".repeat(63)),
        ] {
            assert!(!is_session_token(&bad), "{bad:?}");
        }
    }

    #[test]
    fn hex_writes_two_digits_per_byte() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa0, 0xff]), "000fa0ff");
    }
}
