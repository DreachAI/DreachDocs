//! Renders the Markdown docs into one static HTML5 page: no scripts, no inline styles.

use std::collections::HashSet;
use std::sync::OnceLock;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd, html::push_html};

use crate::assets::FAVICON_SVG;
use crate::content::MCP_MARKDOWN;

/// The MCP page, rendered once per process.
pub fn mcp_page_html() -> &'static str {
    static PAGE: OnceLock<String> = OnceLock::new();
    PAGE.get_or_init(|| page(&Doc::parse(MCP_MARKDOWN)))
}

/// A Markdown document split into the parts the page lays out separately.
struct Doc {
    /// Everything before the first `<h2>`; sits above the endpoint card.
    intro: String,
    /// One `<li>` per `<h2>`, so every table of contents link has a target.
    toc: String,
    body: String,
}

impl Doc {
    fn parse(markdown: &str) -> Self {
        let options = Options::ENABLE_TABLES | Options::ENABLE_HEADING_ATTRIBUTES;
        let mut events: Vec<Event> = Parser::new_ext(markdown, options).map(harden).collect();
        let sections = assign_heading_ids(&mut events);

        let first_section = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    Event::Start(Tag::Heading {
                        level: HeadingLevel::H2,
                        ..
                    })
                )
            })
            .unwrap_or(events.len());
        let body = events.split_off(first_section);

        let toc = sections.into_iter().flat_map(|(id, label)| {
            [
                Event::Html(format!("<li><a href=\"#{id}\">").into()),
                Event::Text(label.into()),
                Event::Html("</a></li>\n".into()),
            ]
        });

        Self {
            intro: to_html(events.into_iter()),
            toc: to_html(toc),
            body: to_html(body.into_iter().flat_map(wrap_table)),
        }
    }
}

fn to_html<'a>(events: impl Iterator<Item = Event<'a>>) -> String {
    let mut html = String::new();
    push_html(&mut html, events);
    html
}

/// Shows raw HTML as text, and drops column alignment because it renders as an
/// inline `style`, which the CSP blocks.
fn harden(event: Event) -> Event {
    match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Table(_)) => Event::Start(Tag::Table(Vec::new())),
        other => other,
    }
}

/// Lets a wide table scroll on its own instead of widening the page.
fn wrap_table(event: Event) -> Vec<Event> {
    match event {
        Event::Start(Tag::Table(_)) => vec![Event::Html("<div class=\"table\">".into()), event],
        Event::End(TagEnd::Table) => vec![event, Event::Html("</div>\n".into())],
        other => vec![other],
    }
}

/// Gives every heading a unique id and returns the `(id, label)` of each `<h2>`.
fn assign_heading_ids(events: &mut [Event]) -> Vec<(String, String)> {
    let mut used = HashSet::new();
    let mut sections = Vec::new();

    for start in 0..events.len() {
        let label = heading_text(&events[start + 1..]);
        let Event::Start(Tag::Heading { level, id, .. }) = &mut events[start] else {
            continue;
        };
        let base = slugify(id.as_deref().unwrap_or(&label));
        let mut unique = base.clone();
        let mut copy = 2;
        while !used.insert(unique.clone()) {
            unique = format!("{base}-{copy}");
            copy += 1;
        }
        *id = Some(unique.clone().into());
        if *level == HeadingLevel::H2 {
            sections.push((unique, label));
        }
    }
    sections
}

fn heading_text(events: &[Event]) -> String {
    events
        .iter()
        .take_while(|event| !matches!(event, Event::End(TagEnd::Heading(_))))
        .filter_map(|event| match event {
            Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
            _ => None,
        })
        .collect()
}

/// `Permissions & Security` becomes `permissions-and-security`.
fn slugify(text: &str) -> String {
    text.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn page(Doc { intro, toc, body }: &Doc) -> String {
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Dreach MCP — Dreach Docs</title>
<meta name="description" content="Connect an AI assistant to Dreach over MCP: the endpoint, sign-in, tools, permissions and data handling.">
<link rel="canonical" href="https://docs.dreach.ai/mcp">
<link rel="alternate" type="text/markdown" href="/mcp.md">
<link rel="icon" type="image/svg+xml" href="/favicon.svg">
<link rel="stylesheet" href="/assets/style.css">
</head>
<body>
<header class="sidebar">
<a class="brand" href="/mcp"><span class="mark" aria-hidden="true">{mark}</span>Dreach Docs</a>
<nav aria-label="Docs"><a href="/mcp" aria-current="page">MCP</a></nav>
</header>
<main>
<div class="intro">
{intro}<section class="endpoint" aria-label="MCP endpoint">
<code>https://app.dreach.ai/mcp</code>
<div class="endpoint-meta">
<span>Streamable HTTP · OAuth 2.0 · Read / Write separated</span>
<a href="/mcp.md">View as Markdown</a>
</div>
</section>
</div>
<nav class="toc" aria-labelledby="toc-label">
<p id="toc-label">On this page</p>
<ul>
{toc}</ul>
</nav>
<article class="prose">
{body}</article>
</main>
<footer>
<a href="https://dreach.ai">dreach.ai</a>
<a href="https://dreach.ai/privacy">Privacy</a>
<a href="https://dreach.ai/security">Security</a>
</footer>
<a href="/_trap" aria-hidden="true" tabindex="-1" rel="nofollow" class="sr-trap"></a>
</body>
</html>
"##,
        mark = FAVICON_SVG.trim(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECTIONS: [&str; 6] = [
        "overview",
        "connect",
        "tools",
        "permissions-and-security",
        "data-and-privacy",
        "support",
    ];

    #[test]
    fn every_section_has_one_heading_and_one_toc_link() {
        let html = mcp_page_html();
        for id in SECTIONS {
            assert_eq!(
                html.matches(&format!("<h2 id=\"{id}\">")).count(),
                1,
                "h2 {id}"
            );
            assert_eq!(
                html.matches(&format!("href=\"#{id}\"")).count(),
                1,
                "toc {id}"
            );
        }
        assert_eq!(html.matches("<h2").count(), SECTIONS.len());
        assert_eq!(html.matches("<h1").count(), 1);
    }

    #[test]
    fn page_has_endpoint_metadata_and_honeypot() {
        let html = mcp_page_html();
        for expected in [
            "<code>https://app.dreach.ai/mcp</code>",
            "<a href=\"/mcp.md\">View as Markdown</a>",
            "<title>Dreach MCP — Dreach Docs</title>",
            "<link rel=\"stylesheet\" href=\"/assets/style.css\">",
            "<link rel=\"canonical\" href=\"https://docs.dreach.ai/mcp\">",
            "<a href=\"/_trap\" aria-hidden=\"true\" tabindex=\"-1\" rel=\"nofollow\" class=\"sr-trap\"></a>",
        ] {
            assert!(html.contains(expected), "missing {expected}");
        }
    }

    #[test]
    fn page_has_nothing_the_csp_blocks() {
        let html = mcp_page_html();
        for blocked in ["<script", "<style", " style=\"", "javascript:"] {
            assert!(!html.contains(blocked), "found {blocked}");
        }
    }

    #[test]
    fn markdown_cannot_inject_html_or_inline_styles() {
        let doc = Doc::parse("## A <b>x</b>\n\n<script>alert(1)</script>\n\n| n |\n|--:|\n| 1 |\n");
        assert!(!doc.body.contains("<script"));
        assert!(!doc.body.contains("<b>"));
        assert!(!doc.body.contains("style="));
        assert!(doc.body.contains("<div class=\"table\"><table>"));
    }

    #[test]
    fn heading_ids_are_slugged_unique_and_escaped_in_the_toc() {
        let doc = Doc::parse(
            "# T\n\nLede.\n\n## Data & Privacy\n\n### `read`\n\n## Data & Privacy\n\n## Help {#support}\n",
        );
        assert_eq!(doc.intro.trim(), "<h1 id=\"t\">T</h1>\n<p>Lede.</p>");
        assert!(doc.body.contains("<h2 id=\"data-and-privacy\">"));
        assert!(doc.body.contains("<h3 id=\"read\">"));
        assert!(doc.body.contains("<h2 id=\"data-and-privacy-2\">"));
        assert!(doc.body.contains("<h2 id=\"support\">Help</h2>"));
        assert!(
            doc.toc
                .contains("<a href=\"#data-and-privacy\">Data &amp; Privacy</a>")
        );
        assert!(!doc.toc.contains("#read"));
    }
}
