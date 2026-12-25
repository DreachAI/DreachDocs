//! HTTP routes and the middleware stack around them.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    BoxError, Router,
    error_handling::HandleErrorLayer,
    extract::{ConnectInfo, Request, State},
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION},
    },
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use tower::{ServiceBuilder, timeout::TimeoutLayer};
use tower_http::{compression::CompressionLayer, limit::RequestBodyLimitLayer};

use crate::{
    assets, content, render,
    shield::{Shield, shield_middleware},
};

const HTML: &str = "text/html; charset=utf-8";
const MARKDOWN: &str = "text/markdown; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const SVG: &str = "image/svg+xml";
const WOFF2: &str = "font/woff2";

const PAGE_CACHE: &str = "public, max-age=300, stale-while-revalidate=86400";
const FIVE_MINUTES: &str = "public, max-age=300";
const ONE_HOUR: &str = "public, max-age=3600";
const ONE_DAY: &str = "public, max-age=86400";
const NO_STORE: &str = "no-store";

const MAX_BODY_BYTES: usize = 16 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

pub fn router(shield: Arc<Shield>) -> Router {
    let timeout = ServiceBuilder::new()
        .layer(HandleErrorLayer::new(|_: BoxError| async {
            StatusCode::REQUEST_TIMEOUT
        }))
        .layer(TimeoutLayer::new(REQUEST_TIMEOUT));

    // Each `layer` wraps the ones above it, so the shield also covers the 404, 408 and 413 responses.
    Router::new()
        .route(
            "/",
            get(|| async { (StatusCode::FOUND, [(LOCATION, "/mcp")]) }),
        )
        .route(
            "/mcp",
            get(|| async { reply(HTML, PAGE_CACHE, render::mcp_page_html()) }),
        )
        .route(
            "/mcp.md",
            get(|| async { reply(MARKDOWN, FIVE_MINUTES, content::MCP_MARKDOWN) }),
        )
        .route(
            "/llms.txt",
            get(|| async { reply(TEXT, FIVE_MINUTES, content::LLMS_TXT) }),
        )
        .route(
            "/robots.txt",
            get(|| async { reply(TEXT, ONE_HOUR, content::ROBOTS_TXT) }),
        )
        .route("/healthz", get(|| async { reply(TEXT, NO_STORE, "ok\n") }))
        .route(
            "/favicon.svg",
            get(|| async { reply(SVG, ONE_DAY, assets::FAVICON_SVG) }),
        )
        .route(
            "/assets/style.css",
            get(|| async { reply(CSS, ONE_HOUR, assets::STYLE_CSS) }),
        )
        .route(
            "/assets/hanken.woff2",
            get(|| async { reply(WOFF2, ONE_DAY, assets::FONT) }),
        )
        .route("/_trap", get(trap))
        .fallback(not_found)
        .with_state(shield.clone())
        .layer(timeout)
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(shield, shield_middleware))
        .layer(CompressionLayer::new())
}

fn reply(content_type: &'static str, cache: &'static str, body: impl IntoResponse) -> Response {
    ([(CONTENT_TYPE, content_type), (CACHE_CONTROL, cache)], body).into_response()
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, reply(TEXT, NO_STORE, "not found\n")).into_response()
}

/// Flags the client, then answers exactly like any unknown path.
async fn trap(State(shield): State<Arc<Shield>>, request: Request) -> Response {
    // Absent when the router is called without a socket, as in `oneshot` tests.
    let peer_ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    shield.record_honeypot(request.headers(), peer_ip);
    not_found().await
}
