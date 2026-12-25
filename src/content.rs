//! Public documentation content served by the routes and the renderer.

/// Source of `/mcp` (rendered) and `/mcp.md` (raw).
pub const MCP_MARKDOWN: &str = include_str!("../content/mcp.md");

/// Served at `/llms.txt`.
pub const LLMS_TXT: &str = "\
# Dreach

> Dreach is a recruiting CRM and applicant tracking system. Its remote MCP server lets an AI assistant work in a Dreach workspace as the signed-in member.

- MCP server: https://app.dreach.ai/mcp (Streamable HTTP, OAuth 2.0 sign-in)
- Tools: search, read, act, ids, send_feedback

## Docs

- [Use Dreach from Claude or ChatGPT](https://docs.dreach.ai/mcp): How to connect, what it can do, access, privacy and tools
- [Use Dreach from Claude or ChatGPT (Markdown)](https://docs.dreach.ai/mcp.md): The same page as plain Markdown
";

/// Served at `/robots.txt`.
///
/// A crawler follows only the most specific group that names it, so the group
/// for named, allowed crawlers repeats the `/_trap` rule.
pub const ROBOTS_TXT: &str = "\
User-agent: Bytespider
User-agent: PetalBot
User-agent: SemrushBot
User-agent: AhrefsBot
User-agent: MJ12bot
User-agent: DotBot
User-agent: BLEXBot
User-agent: DataForSeoBot
User-agent: Scrapy
User-agent: CCBot
Disallow: /

User-agent: ClaudeBot
User-agent: Claude-User
User-agent: Googlebot
User-agent: Bingbot
Allow: /mcp
Allow: /llms.txt
Disallow: /_trap

User-agent: *
Allow: /
Disallow: /_trap
";
