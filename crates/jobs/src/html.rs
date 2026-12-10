//! Board descriptions arrive as HTML (Greenhouse sends it escaped). Plain text is enough for
//! ranking and reading: tags become breaks or nothing, entities become characters.

/// `&lt;p&gt;` into `<p>`, and the usual named and numeric entities.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // An entity is short: look for its `;` in the next few characters (not bytes: a
        // character can be several bytes, and a slice must not cut one).
        let Some((end, _)) = rest.char_indices().take(12).find(|(_, c)| *c == ';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Tags removed; block ends and `<br>` become line breaks; runs of blank lines collapsed.
pub fn to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end]
            .trim_start_matches('/')
            .to_lowercase();
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if matches!(
            name.as_str(),
            "p" | "br" | "li" | "div" | "h1" | "h2" | "h3" | "h4" | "ul" | "ol" | "tr"
        ) {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    let text = unescape(&out);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_becomes_plain_text() {
        let html = unescape(
            "&lt;h2&gt;About the role&lt;/h2&gt;&lt;p&gt;Build &amp;amp; ship.&lt;br/&gt;Next line&lt;/p&gt;",
        );
        assert_eq!(to_text(&html), "About the role\nBuild & ship.\nNext line");
        assert_eq!(
            unescape("a &#233; &#xE9; &unknown; & b &nbsp;"),
            "a é é &unknown; & b  "
        );
        assert_eq!(to_text("<p>open <b"), "open");
        // Found on a live board: a long character right after `&` once cut a slice in half.
        assert_eq!(
            unescape("R&D — équipe & ç’est “fini”;"),
            "R&D — équipe & ç’est “fini”;"
        );
        assert_eq!(unescape("&——————————;"), "&——————————;");
    }
}
