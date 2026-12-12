//! Email (spec 7.1). Messages are written here and put in the server's outbox; nothing is
//! sent until the owner sets up a sending domain with SPF, DKIM and DMARC (spec 7.10), so
//! every message waits as "held".
//!
//! There is no daily email (LOG #73): a person who stays away gets one reminder after 3 days
//! and one after 7, then nothing until they come back. A person who is using the app gets a
//! summary every two weeks (LOG #83). The wording is a first draft; the owner wants a style
//! close to Duolingo's reminders later.

/// One message, plain text (an HTML part comes with the sending provider).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// A match as the reminder shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchLine {
    pub title: String,
    pub employer: String,
    pub reason: String,
}

/// Which reminder of an absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reminder {
    /// After 3 days away.
    First,
    /// After 7 days away: the last one.
    Last,
}

impl Reminder {
    /// The `emails.kind` it is stored as.
    pub fn kind(self) -> &'static str {
        match self {
            Reminder::First => "reminder_3_days",
            Reminder::Last => "reminder_7_days",
        }
    }
}

/// The reminder for someone who has been away. `found` are the roles that fit and that they
/// have not seen; `app_url` is where they sign in; `stop_url` stops the emails without
/// signing in.
pub fn reminder(
    to: &str,
    which: Reminder,
    found: &[MatchLine],
    app_url: &str,
    stop_url: &str,
) -> Email {
    let count = found.len();
    let subject = match (which, count) {
        (Reminder::First, 0) => "Your agent is still looking for you".to_owned(),
        (Reminder::First, 1) => "1 role fits you, and it's waiting".to_owned(),
        (Reminder::First, n) => format!("{n} roles fit you, and they're waiting"),
        (Reminder::Last, 0) => "One last check-in from your agent".to_owned(),
        (Reminder::Last, n) => format!("Last reminder: {n} roles are still open for you"),
    };
    let mut text = match which {
        Reminder::First => String::from(
            "You haven't been back for a few days, so here is what your agent found.\n\n",
        ),
        Reminder::Last => {
            String::from("It has been a week. Roles close, so here is what is still open.\n\n")
        }
    };
    text.push_str(&roles(found));
    if count == 0 {
        text.push_str("Nothing fits yet. Adding your CV, or another role, widens the search.\n\n");
    }
    text.push_str(&format!("Pick up where you left off: {app_url}\n\n"));
    if which == Reminder::Last {
        text.push_str("We won't email again until you come back.\n");
    }
    text.push_str(&footer(stop_url));
    Email {
        to: to.to_owned(),
        subject,
        text,
    }
}

/// The summary for someone who is using the app (LOG #83): the roles found in the last two
/// weeks. The caller sends none when nothing was found.
pub fn summary(to: &str, found: &[MatchLine], app_url: &str, stop_url: &str) -> Email {
    let subject = match found.len() {
        1 => "Your two weeks: 1 new role fits you".to_owned(),
        n => format!("Your two weeks: {n} new roles fit you"),
    };
    let mut text = String::from("Here is what your agent found in the last two weeks.\n\n");
    text.push_str(&roles(found));
    text.push_str(&format!("See them all: {app_url}\n\n"));
    text.push_str(&footer(stop_url));
    Email {
        to: to.to_owned(),
        subject,
        text,
    }
}

/// How many roles an email spells out; the rest are counted.
const ROLES_SHOWN: usize = 3;

fn roles(found: &[MatchLine]) -> String {
    let mut text = String::new();
    for line in found.iter().take(ROLES_SHOWN) {
        text.push_str(&format!(
            "{} at {}\n{}\n\n",
            line.title, line.employer, line.reason
        ));
    }
    if found.len() > ROLES_SHOWN {
        text.push_str(&format!("And {} more.\n\n", found.len() - ROLES_SHOWN));
    }
    text
}

/// Every email says an AI wrote it and how to stop the emails: a link that works without
/// signing in (spec 12).
fn footer(stop_url: &str) -> String {
    format!(
        "This email was written by your oria agent, an AI that searches for you.\n\
         To stop these emails: {stop_url}\n"
    )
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
    fn the_first_reminder_shows_three_roles_and_how_to_stop() {
        let lines: Vec<MatchLine> = (1..=5).map(line).collect();
        let email = reminder(
            "a@b.ca",
            Reminder::First,
            &lines,
            "https://app",
            "https://app/stop/t",
        );
        assert_eq!(email.to, "a@b.ca");
        assert_eq!(email.subject, "5 roles fit you, and they're waiting");
        assert!(email.text.contains("Role 3 at Faire\nReason 3.\n"));
        assert!(!email.text.contains("Role 4"));
        assert!(email.text.contains("And 2 more."));
        assert!(email.text.contains("an AI that searches for you"));
        assert!(!email.text.contains("won't email again"));
        assert!(
            email
                .text
                .ends_with("To stop these emails: https://app/stop/t\n")
        );
        assert_eq!(Reminder::First.kind(), "reminder_3_days");
        assert_eq!(
            reminder("a@b.ca", Reminder::First, &lines[..1], "u", "s").subject,
            "1 role fits you, and it's waiting"
        );
    }

    #[test]
    fn the_summary_counts_what_two_weeks_found() {
        let lines: Vec<MatchLine> = (1..=4).map(line).collect();
        let email = summary("a@b.ca", &lines, "https://app", "https://app/stop/t");
        assert_eq!(email.subject, "Your two weeks: 4 new roles fit you");
        assert!(email.text.contains("Role 1 at Faire\nReason 1.\n"));
        assert!(email.text.contains("And 1 more."));
        assert!(email.text.contains("See them all: https://app\n"));
        assert!(email.text.contains("an AI that searches for you"));
        assert!(
            email
                .text
                .ends_with("To stop these emails: https://app/stop/t\n")
        );
        assert_eq!(
            summary("a@b.ca", &lines[..1], "u", "s").subject,
            "Your two weeks: 1 new role fits you"
        );
    }

    #[test]
    fn the_last_reminder_says_it_is_the_last_and_handles_nothing_found() {
        let email = reminder(
            "a@b.ca",
            Reminder::Last,
            &[],
            "https://app",
            "https://app/stop/t",
        );
        assert_eq!(email.subject, "One last check-in from your agent");
        assert!(email.text.contains("Nothing fits yet."));
        assert!(
            email
                .text
                .contains("We won't email again until you come back.")
        );
        assert_eq!(Reminder::Last.kind(), "reminder_7_days");
        assert_eq!(
            reminder("a@b.ca", Reminder::First, &[], "u", "s").subject,
            "Your agent is still looking for you"
        );
        assert_eq!(
            reminder("a@b.ca", Reminder::Last, &[line(1), line(2)], "u", "s").subject,
            "Last reminder: 2 roles are still open for you"
        );
    }
}
