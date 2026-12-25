//! End-to-end HTTP tests against the full router with its production defaults.
//!
//! Each test builds its own app, so rate-limit and cooldown state never leaks between tests.

use axum::{
    Router,
    body::{Body, Bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use dreach_docs::{app, config::Config};
use http_body_util::BodyExt;
use tower::ServiceExt;

const BROWSER: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const CLAUDE_USER: &str = "Mozilla/5.0 (compatible; Claude-User/1.0; +Claude-User@anthropic.com)";
const CLAUDE_BOT: &str = "Mozilla/5.0 (compatible; ClaudeBot/1.0; +claudebot@anthropic.com)";

const IP: &str = "203.0.113.7";
const OTHER_IP: &str = "198.51.100.9";

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Reply {
    fn header(&self, name: impl header::AsHeaderName) -> &str {
        self.headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap()
    }
}

fn new_app() -> Router {
    app(Config::default())
}

/// `agent: None` leaves the User-Agent header out.
async fn send(app: &Router, method: Method, path: &str, ip: &str, agent: Option<&str>) -> Reply {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("cf-connecting-ip", ip);
    if let Some(agent) = agent {
        request = request.header(header::USER_AGENT, agent);
    }
    let request = request.body(Body::empty()).unwrap();
    let (parts, body) = app.clone().oneshot(request).await.unwrap().into_parts();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: body.collect().await.unwrap().to_bytes(),
    }
}

async fn get(app: &Router, path: &str, ip: &str) -> Reply {
    send(app, Method::GET, path, ip, Some(BROWSER)).await
}

fn assert_too_many_requests(reply: &Reply) {
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = reply.header(header::RETRY_AFTER).parse().unwrap();
    assert!(retry_after > 0);
}

fn assert_security_headers(reply: &Reply) {
    let csp = reply.header(header::CONTENT_SECURITY_POLICY);
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert!(
        !csp.contains("unsafe-") && !csp.contains("script-src"),
        "{csp}"
    );
    assert_eq!(reply.header(header::X_FRAME_OPTIONS), "DENY");
    assert_eq!(reply.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
    let hsts = reply.header(header::STRICT_TRANSPORT_SECURITY);
    assert!(hsts.starts_with("max-age="), "{hsts}");
}

#[tokio::test]
async fn root_redirects_to_the_mcp_page() {
    let reply = get(&new_app(), "/", IP).await;
    assert_eq!(reply.status, StatusCode::FOUND);
    assert_eq!(reply.header(header::LOCATION), "/mcp");
    assert_security_headers(&reply);
}

#[tokio::test]
async fn mcp_page_is_served_to_browsers_and_claude_without_scripts() {
    let app = new_app();
    for agent in [BROWSER, CLAUDE_USER, CLAUDE_BOT] {
        let reply = send(&app, Method::GET, "/mcp", IP, Some(agent)).await;
        assert_eq!(reply.status, StatusCode::OK, "{agent}");
        assert_eq!(
            reply.header(header::CONTENT_TYPE),
            "text/html; charset=utf-8"
        );
        assert_security_headers(&reply);

        let html = reply.text();
        assert!(html.contains("https://app.dreach.ai/mcp"));
        for tool in ["search", "read", "act", "ids", "send_feedback"] {
            assert!(
                html.contains(&format!("<code>{tool}</code>")),
                "missing {tool}"
            );
        }
        assert!(!html.to_ascii_lowercase().contains("<script"));
    }
}

#[tokio::test]
async fn public_files_have_exact_content_types() {
    let app = new_app();
    for (path, content_type) in [
        ("/mcp.md", "text/markdown; charset=utf-8"),
        ("/llms.txt", "text/plain; charset=utf-8"),
        ("/robots.txt", "text/plain; charset=utf-8"),
        ("/assets/style.css", "text/css; charset=utf-8"),
        ("/assets/hanken.woff2", "font/woff2"),
        ("/favicon.svg", "image/svg+xml"),
        ("/healthz", "text/plain; charset=utf-8"),
    ] {
        let reply = get(&app, path, IP).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(reply.header(header::CONTENT_TYPE), content_type, "{path}");
        assert!(!reply.body.is_empty(), "{path}");
        assert_security_headers(&reply);
    }
}

#[tokio::test]
async fn post_is_rejected_with_the_allowed_methods() {
    let reply = send(&new_app(), Method::POST, "/mcp", IP, Some(BROWSER)).await;
    assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(reply.header(header::ALLOW), "GET, HEAD");
    assert_security_headers(&reply);
}

#[tokio::test]
async fn scanner_probes_are_rejected_then_cool_down_only_that_ip() {
    for path in ["/.env", "/wp-login.php", "/.git/config"] {
        let app = new_app();
        let first = get(&app, path, IP).await;
        assert!(
            matches!(first.status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
            "{path}: {}",
            first.status
        );
        assert_security_headers(&first);

        assert_too_many_requests(&get(&app, path, IP).await);
        assert_too_many_requests(&get(&app, "/mcp", IP).await);
        assert_eq!(get(&app, "/mcp", OTHER_IP).await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn hostile_and_missing_user_agents_are_forbidden_except_on_healthz() {
    let app = new_app();
    for agent in [
        Some("Mozilla/5.0 (compatible; Bytespider; spider-feedback@bytedance.com)"),
        Some("Mozilla/5.0 (compatible; SemrushBot/7~bl; +http://www.semrush.com/bot.html)"),
        Some("sqlmap/1.8#stable (https://sqlmap.org)"),
        Some(""),
        None,
    ] {
        let reply = send(&app, Method::GET, "/mcp", IP, agent).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{agent:?}");
        assert_security_headers(&reply);
    }
    for agent in [Some(""), None] {
        let health = send(&app, Method::GET, "/healthz", IP, agent).await;
        assert_eq!(health.status, StatusCode::OK, "{agent:?}");
    }
}

#[tokio::test]
async fn honeypot_looks_like_a_404_and_cools_down_only_that_ip() {
    let app = new_app();
    let trap = get(&app, "/_trap", IP).await;
    let missing = get(&app, "/no-such-page", OTHER_IP).await;
    assert_eq!(trap.status, StatusCode::NOT_FOUND);
    assert_eq!(trap.status, missing.status);
    assert_eq!(trap.body, missing.body);

    assert_too_many_requests(&get(&app, "/mcp", IP).await);
    assert_eq!(get(&app, "/mcp", OTHER_IP).await.status, StatusCode::OK);
}

#[tokio::test]
async fn burst_exhaustion_limits_only_that_ip() {
    let app = new_app();
    // The bucket refills while the loop runs, so allow far more requests than the burst.
    let mut served = 0;
    let limited = loop {
        let reply = get(&app, "/robots.txt", IP).await;
        if reply.status != StatusCode::OK {
            break reply;
        }
        served += 1;
        assert!(served < 1_000, "never rate-limited");
    };
    assert!(served > 1, "a normal page load must fit in the burst");
    assert_too_many_requests(&limited);
    assert_security_headers(&limited);
    assert_eq!(get(&app, "/mcp", OTHER_IP).await.status, StatusCode::OK);
}
