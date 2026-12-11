//! Whether a site's `robots.txt` lets a reader fetch a path (RFC 9309).
//!
//! oria reads official boards through their public interfaces. Before any page of a
//! company's own site is read, this decides whether the site allows it. When a rule could
//! be read two ways, the answer is no.

/// The name oria's reader gives itself in `robots.txt` terms.
pub const AGENT: &str = "oria";

struct Rule<'a> {
    allow: bool,
    path: &'a str,
}

/// The rules of the groups that name `agent`, or of the groups for every reader (`*`). A
/// group names the agent when its `User-agent` value is the agent's product token, letter
/// for letter, case aside (RFC 9309 2.2.1): `or` does not name `oria`.
fn rules<'a>(robots: &'a str, agent: &str) -> Vec<Rule<'a>> {
    let (mut named, mut any) = (Vec::new(), Vec::new());
    // Which of the two groups the lines being read belong to: (named, any).
    let (mut in_named, mut in_any, mut in_agents) = (false, false, false);
    // A file may start with a byte order mark and end its lines with CR, LF or both.
    let robots = robots.strip_prefix('\u{feff}').unwrap_or(robots);
    for line in robots.split(['\r', '\n']) {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match key.as_str() {
            "user-agent" => {
                // Several user-agent lines in a row share the rules that follow them.
                if !in_agents {
                    (in_named, in_any) = (false, false);
                }
                in_agents = true;
                in_named |= value.eq_ignore_ascii_case(agent);
                in_any |= value == "*";
            }
            "allow" | "disallow" => {
                in_agents = false;
                let rule = || Rule {
                    allow: key == "allow",
                    path: value,
                };
                if in_named {
                    named.push(rule());
                }
                if in_any {
                    any.push(rule());
                }
            }
            _ => in_agents = false,
        }
    }
    if named.is_empty() { any } else { named }
}

/// A path or a rule in one form for comparing (RFC 9309 2.2.2): a character outside ASCII is
/// percent-encoded from its UTF-8 bytes, a percent-encoded printable ASCII character is decoded
/// (but `%`, `*` and `$`), and any other `%xx` is written in capitals. So `/carrières/`,
/// `/carri%C3%A8res/` and `/carri%c3%a8res/` are one path, `/%63areers/` is `/careers/`, and
/// `?u=https%3A%2F%2Fx` is `?u=https://x`.
fn normal(text: &str) -> String {
    let hex = |byte: u8| char::from_digit(u32::from(byte), 16).map(|c| c.to_ascii_uppercase());
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let pair = bytes.get(at + 1..at + 3).and_then(|pair| {
            let digits = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(digits, 16).ok()
        });
        match (byte, pair) {
            (b'%', Some(decoded)) => {
                // Every printable ASCII character is compared decoded, reserved ones too, so
                // `https%3A%2F%2F` and `https://` are one (RFC 9309, figure 4, row 2): read the
                // other way, a site's refusal could be stepped round. `%`, `*` and `$` stay
                // encoded, so an encoded one is never taken for a wildcard.
                if decoded.is_ascii_graphic() && !matches!(decoded, b'%' | b'*' | b'$') {
                    out.push(char::from(decoded));
                } else {
                    out.push('%');
                    out.extend(hex(decoded >> 4));
                    out.extend(hex(decoded & 0xf));
                }
                at += 3;
            }
            (byte, _) if byte.is_ascii() => {
                out.push(char::from(byte));
                at += 1;
            }
            (byte, _) => {
                out.push('%');
                out.extend(hex(byte >> 4));
                out.extend(hex(byte & 0xf));
                at += 1;
            }
        }
    }
    out
}

/// Whether `path` matches `pattern`: `*` stands for any run of characters, a `$` at the end
/// for the end of the path, and otherwise the pattern needs only to begin the path.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(pattern) => (pattern, true),
        None => (pattern, false),
    };
    let (pattern, path) = (pattern.as_bytes(), path.as_bytes());
    // reach[j]: the pattern read so far can end just before byte j of the path.
    let mut reach = vec![false; path.len() + 1];
    reach[0] = true;
    for &c in pattern {
        if c == b'*' {
            for j in 1..=path.len() {
                reach[j] |= reach[j - 1];
            }
        } else {
            for j in (1..=path.len()).rev() {
                reach[j] = reach[j - 1] && path[j - 1] == c;
            }
            reach[0] = false;
        }
    }
    if anchored {
        reach[path.len()]
    } else {
        reach.contains(&true)
    }
}

/// Whether `path` (with its query) may be fetched by `agent` (RFC 9309 2.2.2). The rule with
/// the longest pattern that matches decides, wildcards included, and `Allow` wins a tie.
pub fn allows(robots: &str, agent: &str, path: &str) -> bool {
    let path = normal(path);
    let mut best: Option<(usize, bool)> = None;
    for rule in rules(robots, agent) {
        let pattern = normal(rule.path);
        // "Disallow:" with nothing after it allows everything.
        if pattern.is_empty() || !matches(&pattern, &path) {
            continue;
        }
        let length = pattern.len();
        if best.is_none_or(|(longest, allow)| {
            length > longest || (length == longest && rule.allow && !allow)
        }) {
            best = Some((length, rule.allow));
        }
    }
    best.is_none_or(|(_, allow)| allow)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROBOTS: &str = "\
# A careers site
User-agent: *
Disallow: /admin/
Disallow: /careers/apply
Allow: /careers/
Disallow: /search?*page=

User-agent: BadBot
User-agent: oria
Disallow: /careers/internal/
Allow: /careers/

User-agent: nobody
Disallow: /
";

    #[test]
    fn the_longest_rule_decides_and_a_doubt_is_a_no() {
        // The group that names the reader is the one that counts for it.
        assert!(allows(ROBOTS, AGENT, "/careers/data-analyst"));
        assert!(!allows(ROBOTS, AGENT, "/careers/internal/board"));
        assert!(allows(ROBOTS, AGENT, "/admin/"));
        // Any other reader gets the rules for everyone.
        assert!(allows(ROBOTS, "someone", "/careers/data-analyst"));
        assert!(!allows(ROBOTS, "someone", "/careers/apply/42"));
        assert!(!allows(ROBOTS, "someone", "/admin/users"));
        assert!(allows(ROBOTS, "someone", "/about"));
        // A wildcard rule refuses what its whole pattern matches (RFC 9309), and only that.
        assert!(!allows(ROBOTS, "someone", "/search?q=analyst&page=2"));
        assert!(allows(ROBOTS, "someone", "/search?q=analyst"));
        assert!(!allows(ROBOTS, "nobody", "/careers/"));
    }

    #[test]
    fn no_file_or_an_empty_disallow_allows_and_allow_wins_a_tie() {
        assert!(allows("", AGENT, "/anything"));
        assert!(allows("User-agent: *\nDisallow:\n", AGENT, "/anything"));
        assert!(!allows("User-agent: *\nDisallow: /\n", AGENT, "/anything"));
        assert!(allows(
            "User-agent: *\nDisallow: /jobs\nAllow: /jobs\n",
            AGENT,
            "/jobs/1"
        ));
        // Lines that are not rules, and rules before any reader is named, are passed over.
        assert!(allows(
            "Disallow: /\nSitemap: https://x.example/sitemap.xml\nUser-agent: *\nCrawl-delay: 5\nAllow: /\n",
            AGENT,
            "/jobs"
        ));
    }

    #[test]
    fn rules_are_read_as_rfc_9309_writes_them() {
        // The whole pattern decides which rule is longer, wildcard and all.
        let wildcard = "User-agent: *\nDisallow: /*/private\nAllow: /careers/\n";
        assert!(!allows(wildcard, AGENT, "/careers/private"));
        assert!(allows(wildcard, AGENT, "/careers/data-analyst"));
        // "$" ends the pattern: /jobs$ allows /jobs and nothing under it.
        let ended = "User-agent: *\nDisallow: /\nAllow: /jobs$\n";
        assert!(allows(ended, AGENT, "/jobs"));
        assert!(!allows(ended, AGENT, "/jobs/secret"));
        assert!(!allows(ended, AGENT, "/jobs?page=2"));
        // "*" in the middle and "$" after it.
        let pdfs = "User-agent: *\nDisallow: /*.pdf$\n";
        assert!(!allows(pdfs, AGENT, "/files/cv.pdf"));
        assert!(allows(pdfs, AGENT, "/files/cv.pdf?download=1"));
        // Lines ended by CR alone, or by CRLF, and a byte order mark at the start.
        for file in [
            "User-agent: *\rDisallow: /\r",
            "User-agent: *\r\nDisallow: /\r\n",
            "\u{feff}User-agent: *\nDisallow: /\n",
        ] {
            assert!(!allows(file, AGENT, "/careers/"), "{file:?}");
        }
        // A group names oria only by oria's own token, any case: "or" is someone else.
        let other = "User-agent: or\nDisallow: /\n";
        assert!(allows(other, AGENT, "/careers/"));
        let ours = "User-agent: ORIA\nDisallow: /careers/\nUser-agent: *\nAllow: /\n";
        assert!(!allows(ours, AGENT, "/careers/"));
        assert!(allows(ours, "someone-else", "/careers/"));
        // Paths are compared percent-encoded as the RFC says (2.2.2, its figure 4).
        let french = "User-agent: *\nDisallow: /carrières/\n";
        assert!(!allows(french, AGENT, "/carri%C3%A8res/emplois"));
        assert!(!allows(french, AGENT, "/carri%c3%a8res/emplois"));
        let encoded = "User-agent: *\nDisallow: /carri%C3%A8res/\n";
        assert!(!allows(encoded, AGENT, "/carrières/emplois"));
        let plain = "User-agent: *\nDisallow: /careers/\n";
        assert!(!allows(plain, AGENT, "/%63areers/jobs"));
        assert!(!allows(
            "User-agent: *\nDisallow: /%62%61%7A\n",
            AGENT,
            "/baz"
        ));
        // The RFC's figure 4, row 2: a reserved character written encoded is the same rule.
        let query = "User-agent: *\nDisallow: /foo/bar?baz=https://foo.bar\n";
        assert!(!allows(query, AGENT, "/foo/bar?baz=https%3A%2F%2Ffoo.bar"));
        assert!(!allows(query, AGENT, "/foo/bar?baz=https://foo.bar"));
        // In doubt, no: an encoded slash is read as a slash.
        assert!(!allows("User-agent: *\nDisallow: /a/b\n", AGENT, "/a%2Fb"));
        // An encoded star is a star, never a wildcard.
        assert!(allows("User-agent: *\nDisallow: /a%2Ab\n", AGENT, "/axb"));
        assert_eq!(normal("/ツ"), "/%E3%83%84");
        assert_eq!(normal("/%e3%83%84%7E%2f%2a%25"), "/%E3%83%84~/%2A%25");
    }
}
