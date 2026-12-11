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

/// The rules of the group that names `agent`, or of the group for every reader (`*`).
fn rules<'a>(robots: &'a str, agent: &str) -> Vec<Rule<'a>> {
    let agent = agent.to_ascii_lowercase();
    let (mut named, mut any) = (Vec::new(), Vec::new());
    // Which of the two groups the lines being read belong to: (named, any).
    let (mut in_named, mut in_any, mut in_agents) = (false, false, false);
    for line in robots.lines() {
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
                let name = value.to_ascii_lowercase();
                in_named |= name != "*" && !name.is_empty() && agent.contains(&name);
                in_any |= name == "*";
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

/// Whether `path` (with its query) may be fetched by `agent`. The longest rule that matches
/// decides, and `Allow` wins a tie. A rule with a wildcard is matched on what stands before
/// the wildcard: that can only refuse more than the site asked, never less.
pub fn allows(robots: &str, agent: &str, path: &str) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for rule in rules(robots, agent) {
        // "Disallow:" with nothing after it allows everything.
        if rule.path.is_empty() {
            continue;
        }
        let literal = rule.path.split(['*', '$']).next().unwrap_or("");
        if !path.starts_with(literal) {
            continue;
        }
        let length = literal.len();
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
        // A wildcard rule refuses everything that starts the way it starts.
        assert!(!allows(ROBOTS, "someone", "/search?q=analyst"));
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
}
