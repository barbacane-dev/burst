//! Search snippets: the text around a message's matches, as HTML safe to render.

/// Opens a match in the text PostgreSQL's `ts_headline` returns. A private-use
/// character, which the search removes from message content beforehand.
pub const MATCH_START: char = '\u{E000}';
/// Closes a match.
pub const MATCH_END: char = '\u{E001}';

/// HTML for a headline whose matches are wrapped in [`MATCH_START`] and
/// [`MATCH_END`]: Markdown syntax removed, lines joined with " · ", every
/// character escaped, and each match in `<mark>`. No other tag can appear.
pub fn snippet_html(headline: &str) -> String {
    let text = headline
        .lines()
        .filter_map(plain_line)
        .collect::<Vec<_>>()
        .join(" · ");
    let mut html = String::with_capacity(text.len() + 32);
    let mut open = false;
    for c in text.chars() {
        match c {
            MATCH_START if !open => {
                html.push_str("<mark>");
                open = true;
            }
            MATCH_END if open => {
                html.push_str("</mark>");
                open = false;
            }
            MATCH_START | MATCH_END => {}
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#39;"),
            c => html.push(c),
        }
    }
    if open {
        html.push_str("</mark>");
    }
    html
}

/// A line without its Markdown syntax, or `None` when nothing readable is left
/// (a blank line or a code fence).
fn plain_line(line: &str) -> Option<String> {
    let mut rest = line.trim();
    if rest.starts_with("```") || rest.starts_with("~~~") {
        return None;
    }
    loop {
        let before = rest;
        rest = strip_block_marker(rest).trim_start();
        if rest == before {
            break;
        }
    }
    let text = strip_links(rest)
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// `rest` without one leading quote, heading, list or task marker.
fn strip_block_marker(rest: &str) -> &str {
    if let Some(after) = rest.strip_prefix('>') {
        return after;
    }
    let hashes = rest.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return &rest[hashes..];
    }
    for marker in ["- ", "* ", "+ ", "[ ] ", "[x] ", "[X] "] {
        if let Some(after) = rest.strip_prefix(marker) {
            return after;
        }
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") ")) {
        return &rest[digits + 2..];
    }
    rest
}

/// `[text](url)` and `![alt](url)` reduced to their text.
fn strip_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(end) = rest[close + 2..].find(')').map(|i| close + 2 + i) else {
            break;
        };
        let lead = &rest[..open];
        out.push_str(lead.strip_suffix('!').unwrap_or(lead));
        out.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(word: &str) -> String {
        format!("{MATCH_START}{word}{MATCH_END}")
    }

    #[test]
    fn matches_become_marks() {
        let headline = format!("The {} is ready", matched("deploy"));
        assert_eq!(snippet_html(&headline), "The <mark>deploy</mark> is ready");
    }

    #[test]
    fn html_in_a_message_is_escaped() {
        let headline = format!("{} <img src=x onerror=alert(1)> notes", matched("word"));
        assert_eq!(
            snippet_html(&headline),
            "<mark>word</mark> &lt;img src=x onerror=alert(1)&gt; notes"
        );
        assert_eq!(
            snippet_html("a \"quote\" & 'apostrophe' <mark>"),
            "a &quot;quote&quot; &amp; &#39;apostrophe&#39; &lt;mark&gt;"
        );
    }

    #[test]
    fn markdown_syntax_is_removed() {
        let headline = format!(
            "**Release {} for Thursday**\n\n- Migrations reviewed\n- `cargo test` green\n\n```ts\nconst x = 1;\n```",
            matched("checklist")
        );
        assert_eq!(
            snippet_html(&headline),
            "Release <mark>checklist</mark> for Thursday · Migrations reviewed · cargo test green · const x = 1;"
        );
    }

    #[test]
    fn headings_quotes_numbered_lists_and_links_lose_their_syntax() {
        assert_eq!(snippet_html("## Plan"), "Plan");
        assert_eq!(snippet_html("> > quoted"), "quoted");
        assert_eq!(snippet_html("1. first\n2) second"), "first · second");
        assert_eq!(snippet_html("- [x] done"), "done");
        assert_eq!(
            snippet_html("see [the docs](https://example.com/a) and ![chart](c.png)"),
            "see the docs and chart"
        );
    }

    #[test]
    fn text_that_only_looks_like_syntax_stays() {
        assert_eq!(snippet_html("#general at 10:00"), "#general at 10:00");
        assert_eq!(snippet_html("snake_case and 3*4"), "snake_case and 3*4");
        assert_eq!(
            snippet_html("[not a link] (really)"),
            "[not a link] (really)"
        );
    }

    #[test]
    fn unbalanced_markers_cannot_leave_a_mark_open() {
        assert_eq!(snippet_html(&format!("{MATCH_START}a")), "<mark>a</mark>");
        assert_eq!(snippet_html(&format!("a{MATCH_END}b")), "ab");
    }
}
