//! Email (spec 7.1). Messages are written here and put in the server's outbox; nothing is
//! sent until the owner sets up a sending domain with SPF, DKIM and DMARC (spec 7.10), so
//! every message waits as "held".

/// One message, plain text (an HTML part comes with the sending provider).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// A match as the daily email shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchLine {
    pub title: String,
    pub employer: String,
    pub reason: String,
}

/// The daily email of new matches (spec 3.4). `app_url` is where the person signs in;
/// `settings_url` is where the email is turned off.
pub fn daily_matches(
    to: &str,
    matches: &[MatchLine],
    app_url: &str,
    settings_url: &str,
) -> Option<Email> {
    if matches.is_empty() {
        return None;
    }
    let count = matches.len();
    let subject = if count == 1 {
        format!(
            "1 new role fits you: {} at {}",
            matches[0].title, matches[0].employer
        )
    } else {
        format!("{count} new roles fit you today")
    };
    let mut text = String::from("Here is what your agent found today.\n\n");
    for line in matches.iter().take(10) {
        text.push_str(&format!(
            "{} at {}\n{}\n\n",
            line.title, line.employer, line.reason
        ));
    }
    if count > 10 {
        text.push_str(&format!("And {} more.\n\n", count - 10));
    }
    text.push_str(&format!(
        "See them all and choose what to do: {app_url}\n\n"
    ));
    text.push_str("This email was written by your oria agent, an AI that searches for you.\n");
    text.push_str(&format!("To stop these daily emails: {settings_url}\n"));
    Some(Email {
        to: to.to_owned(),
        subject,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize) -> MatchLine {
        MatchLine {
            title: format!("Role {n}"),
            employer: "Faire".into(),
            reason: format!("Reason {n}."),
        }
    }

    #[test]
    fn the_daily_email_lists_matches_says_it_is_an_agent_and_how_to_stop() {
        assert_eq!(
            daily_matches("a@b.ca", &[], "https://app", "https://app/settings"),
            None
        );
        let one =
            daily_matches("a@b.ca", &[line(1)], "https://app", "https://app/settings").unwrap();
        assert_eq!(one.subject, "1 new role fits you: Role 1 at Faire");
        assert_eq!(one.to, "a@b.ca");
        let many: Vec<MatchLine> = (1..=12).map(line).collect();
        let email = daily_matches("a@b.ca", &many, "https://app", "https://app/settings").unwrap();
        assert_eq!(email.subject, "12 new roles fit you today");
        assert!(email.text.contains("Role 10 at Faire\nReason 10.\n"));
        assert!(!email.text.contains("Role 11"));
        assert!(email.text.contains("And 2 more."));
        assert!(email.text.contains("an AI that searches for you"));
        assert!(
            email
                .text
                .ends_with("To stop these daily emails: https://app/settings\n")
        );
    }
}
