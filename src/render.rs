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
    /// Everything before the first `<h2>`; sits above the cards.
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
            body: to_html(cards(body).into_iter().flat_map(wrap_table)),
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

/// Puts each `<h2>` section in a card and folds each `<h3>` under it. The first fold starts open.
fn cards(events: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::new();
    let (mut in_card, mut in_fold, mut folded) = (false, false, false);
    for event in events {
        match &event {
            Event::Start(Tag::Heading { level, .. }) if *level <= HeadingLevel::H3 => {
                if in_fold {
                    out.push(Event::Html("</div></details>\n".into()));
                }
                in_fold = *level == HeadingLevel::H3;
                if in_fold {
                    let open = if folded { "" } else { " open" };
                    folded = true;
                    out.push(Event::Html(format!("<details{open}><summary>").into()));
                } else {
                    let close = if in_card { "</section>\n" } else { "" };
                    in_card = true;
                    out.push(Event::Html(
                        format!("{close}<section class=\"card\">\n").into(),
                    ));
                }
                out.push(event);
            }
            Event::End(TagEnd::Heading(HeadingLevel::H3)) => {
                out.push(event);
                out.push(Event::Html("</summary><div>\n".into()));
            }
            _ => out.push(event),
        }
    }
    if in_fold {
        out.push(Event::Html("</div></details>\n".into()));
    }
    if in_card {
        out.push(Event::Html("</section>\n".into()));
    }
    out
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
<title>Use Dreach from Claude or ChatGPT | Dreach Docs</title>
<meta name="description" content="Connect Claude, ChatGPT or another assistant to Dreach: how to connect, what it can do, access and privacy.">
<link rel="canonical" href="https://docs.dreach.ai/mcp">
<link rel="alternate" type="text/markdown" href="/mcp.md">
<link rel="icon" type="image/svg+xml" href="/favicon.svg">
<link rel="preload" href="/assets/hanken.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/style.css">
</head>
<body>
<header class="rail">
<a class="brand" href="/mcp">{mark}Dreach</a>
<nav aria-label="On this page">
<ul>
{toc}</ul>
</nav>
<a class="app" href="https://app.dreach.ai">Open Dreach</a>
</header>
<main>
<div class="column">
<div class="intro">
{intro}</div>
{body}<footer><a href="/mcp.md">View as Markdown</a></footer>
</div>
</main>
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
        "connect",
        "things-to-ask",
        "what-it-can-do",
        "access-and-privacy",
        "for-developers",
        "help",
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
            "<title>Use Dreach from Claude or ChatGPT | Dreach Docs</title>",
            "<link rel=\"stylesheet\" href=\"/assets/style.css\">",
            "<link rel=\"canonical\" href=\"https://docs.dreach.ai/mcp\">",
            "<a href=\"/_trap\" aria-hidden=\"true\" tabindex=\"-1\" rel=\"nofollow\" class=\"sr-trap\"></a>",
        ] {
            assert!(html.contains(expected), "missing {expected}");
        }
    }

    #[test]
    fn cards_and_folds_close_and_only_the_first_fold_is_open() {
        let html = Doc::parse("## A\n\n### x\n\none\n\n### y\n\ntwo\n\n## B\n\nthree\n").body;
        assert_eq!(html.matches("<details open>").count(), 1);
        for (start, end, count) in [("<section", "</section>", 2), ("<details", "</details>", 2)] {
            assert_eq!(html.matches(start).count(), count, "{html}");
            assert_eq!(html.matches(end).count(), count, "{html}");
        }
        assert!(html.find("two").unwrap() < html.find("</section>").unwrap());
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
