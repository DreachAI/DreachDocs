//! Anti-bot and security-hardening layer wrapped around every route.
//!
//! Requests are screened in order: method gate, `/healthz` bypass, per-IP cooldown and token
//! bucket, scanner-path trap, User-Agent filter. Every response leaves with the security headers.

use std::{
    collections::{HashMap, hash_map::RandomState},
    hash::BuildHasher,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

const SHARDS: usize = 64;
const RATE_LIMIT_RETRY_SECS: u64 = 5;
/// Strikes are forgiven after this long without a request. Must exceed the longest cooldown.
const STRIKE_TTL: Duration = Duration::from_secs(3600);

/// Probe markers matched anywhere in the lowercased path.
const TRAP_FRAGMENTS: &[&str] = &[
    "/.env", "/.git", "/wp-", "/xmlrpc", "/cgi-bin", "/boaform", "/vendor/", "..", "%00", "%2e%2e",
    ".php", ".asp", ".jsp", ".sql", ".bak", ".tar", ".zip",
];
/// Probe markers matched only at the start of the lowercased path.
const TRAP_PREFIXES: &[&str] = &["/php", "/actuator", "/config."];
/// Matched as the whole first segment, so a docs page such as `/admin-guide` stays reachable.
const TRAP_ROOTS: &[&str] = &["admin", "administrator"];

/// Wins over `HOSTILE_AGENTS`. Only exempts from the User-Agent filter: the header is trivially
/// spoofed, so these callers are still rate-limited and trapped like everyone else.
const ALLOWED_AGENTS: &[&str] = &[
    "claudebot",
    "claude-user",
    "anthropic",
    "oai-searchbot",
    "chatgpt-user",
    "googlebot",
    "bingbot",
    "duckduckbot",
    "applebot",
    "curl/",
];
const HOSTILE_AGENTS: &[&str] = &[
    "bytespider",
    "petalbot",
    "semrushbot",
    "ahrefsbot",
    "mj12bot",
    "dotbot",
    "blexbot",
    "dataforseobot",
    "scrapy",
    "zgrab",
    "masscan",
    "nikto",
    "sqlmap",
    "nuclei",
    "gobuster",
    "ffuf",
    "dirbuster",
    "wpscan",
    "headlesschrome",
    "phantomjs",
    "censys",
    "shodan",
    "barkrowler",
    "amazonbot",
    "meta-externalagent",
];

const SECURITY_HEADERS: [(HeaderName, HeaderValue); 6] = [
    (
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; style-src 'self'; img-src 'self' data:; font-src 'self'; \
             base-uri 'none'; frame-ancestors 'none'; form-action 'none'; upgrade-insecure-requests",
        ),
    ),
    (
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ),
    (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
    (
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    ),
    (
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(
            "camera=(), microphone=(), geolocation=(), payment=(), usb=(), interest-cohort=()",
        ),
    ),
    (
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=63072000; includeSubDomains; preload"),
    ),
];

#[derive(Debug, Clone)]
pub struct ShieldConfig {
    /// Believe `CF-Connecting-IP` and `X-Forwarded-For`. Only safe when the origin is reachable
    /// solely through a proxy that sets them; otherwise callers can pick their own IP.
    pub trust_proxy: bool,
    pub burst: u32,
    pub per_sec: f64,
    pub max_tracked_ips: usize,
}

impl Default for ShieldConfig {
    fn default() -> Self {
        Self {
            trust_proxy: true,
            burst: 30,
            per_sec: 5.0,
            max_tracked_ips: 65_536,
        }
    }
}

struct Bucket {
    tokens: f64,
    last_seen: Instant,
    strikes: u32,
    blocked_until: Option<Instant>,
}

pub struct Shield {
    config: ShieldConfig,
    /// Randomly seeded, so callers cannot aim their IPs at one shard.
    hasher: RandomState,
    shards: [Mutex<HashMap<IpAddr, Bucket>>; SHARDS],
}

impl Shield {
    pub fn new(config: ShieldConfig) -> Self {
        Self {
            config,
            hasher: RandomState::new(),
            shards: std::array::from_fn(|_| Mutex::default()),
        }
    }

    /// Penalise a caller that followed the hidden `/_trap` link.
    pub fn record_honeypot(&self, headers: &HeaderMap, peer: Option<IpAddr>) {
        self.strike(self.client_ip(headers, peer), Instant::now());
    }

    /// Returns the rejection for a request that must not reach the routes.
    fn screen(&self, req: &Request, now: Instant) -> Option<Response> {
        if req.method() != Method::GET && req.method() != Method::HEAD {
            let mut response = reject(StatusCode::METHOD_NOT_ALLOWED);
            response
                .headers_mut()
                .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
            return Some(response);
        }
        let path = req.uri().path();
        if path == "/healthz" {
            return None;
        }

        let peer = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip());
        let ip = self.client_ip(req.headers(), peer);
        if let Err(retry_after) = self.admit(ip, now) {
            let mut response = reject(StatusCode::TOO_MANY_REQUESTS);
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(retry_after));
            return Some(response);
        }
        if is_scanner_path(path) {
            self.strike(ip, now);
            return Some(reject(StatusCode::NOT_FOUND));
        }
        is_hostile_agent(req.headers()).then(|| reject(StatusCode::FORBIDDEN))
    }

    fn client_ip(&self, headers: &HeaderMap, peer: Option<IpAddr>) -> IpAddr {
        let forwarded = if self.config.trust_proxy {
            forwarded_ip(headers)
        } else {
            None
        };
        forwarded
            .or(peer)
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }

    /// Spend one token, or return how many seconds the caller should wait.
    fn admit(&self, ip: IpAddr, now: Instant) -> Result<(), u64> {
        self.with_bucket(ip, now, |bucket| {
            if let Some(until) = bucket.blocked_until.filter(|until| *until > now) {
                return Err((until - now).as_secs_f64().ceil() as u64);
            }
            if bucket.tokens < 1.0 {
                return Err(RATE_LIMIT_RETRY_SECS);
            }
            bucket.tokens -= 1.0;
            Ok(())
        })
    }

    /// Record a trap hit and start the next, longer cooldown.
    fn strike(&self, ip: IpAddr, now: Instant) {
        let strikes = self.with_bucket(ip, now, |bucket| {
            bucket.strikes = bucket.strikes.saturating_add(1);
            let cooldown = match bucket.strikes {
                1 => 60,
                2 => 300,
                _ => 1800,
            };
            bucket.blocked_until = Some(now + Duration::from_secs(cooldown));
            bucket.strikes
        });
        tracing::warn!(%ip, strikes, "trap hit, caller blocked");
    }

    /// Run `f` on the caller's refilled bucket, evicting the shard's stalest entry to make room.
    fn with_bucket<T>(&self, ip: IpAddr, now: Instant, f: impl FnOnce(&mut Bucket) -> T) -> T {
        let key = bucket_key(ip);
        let burst = f64::from(self.config.burst);
        let shard = &self.shards[self.hasher.hash_one(key) as usize % SHARDS];
        let mut buckets = shard.lock().unwrap_or_else(PoisonError::into_inner);

        let capacity = (self.config.max_tracked_ips / SHARDS).max(1);
        if buckets.len() >= capacity && !buckets.contains_key(&key) {
            let oldest = buckets
                .iter()
                .min_by_key(|(_, bucket)| bucket.last_seen)
                .map(|(ip, _)| *ip);
            if let Some(oldest) = oldest {
                buckets.remove(&oldest);
            }
        }

        let bucket = buckets.entry(key).or_insert(Bucket {
            tokens: burst,
            last_seen: now,
            strikes: 0,
            blocked_until: None,
        });
        let idle = now.saturating_duration_since(bucket.last_seen);
        bucket.tokens = (bucket.tokens + idle.as_secs_f64() * self.config.per_sec).min(burst);
        if idle >= STRIKE_TTL {
            bucket.strikes = 0;
        }
        bucket.last_seen = bucket.last_seen.max(now);
        f(bucket)
    }
}

/// Screen the request, then stamp the security headers on whatever response results.
pub async fn shield_middleware(
    State(shield): State<Arc<Shield>>,
    req: Request,
    next: Next,
) -> Response {
    let mut response = match shield.screen(&req, Instant::now()) {
        Some(rejection) => rejection,
        None => next.run(req).await,
    };
    harden(&mut response);
    response
}

fn harden(response: &mut Response) {
    // A 304 refreshes the headers of the cached 200, so `noindex` there would deindex a live page.
    let indexable = matches!(response.status(), StatusCode::OK | StatusCode::NOT_MODIFIED);
    let headers = response.headers_mut();
    // `extend` would append a second value next to one set by a route; `insert` replaces it.
    for (name, value) in SECURITY_HEADERS {
        headers.insert(name, value);
    }
    if !indexable {
        headers.insert(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        );
    }
}

/// `no-store` keeps a CDN from replaying one caller's rejection to everyone else.
fn reject(status: StatusCode) -> Response {
    let body = status.canonical_reason().unwrap_or_default();
    (status, [(header::CACHE_CONTROL, "no-store")], body).into_response()
}

fn forwarded_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let first_ip = |name: &str| {
        headers
            .get_all(name)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .find_map(parse_ip)
    };
    first_ip("cf-connecting-ip").or_else(|| first_ip("x-forwarded-for"))
}

/// Accepts a bare IP or the `ip:port` form some Azure proxies emit.
fn parse_ip(raw: &str) -> Option<IpAddr> {
    let raw = raw.trim();
    raw.parse()
        .ok()
        .or_else(|| raw.parse::<SocketAddr>().ok().map(|addr| addr.ip()))
}

/// One IPv6 subscriber owns a whole /64, so track that rather than each rotating address.
fn bucket_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & (!0 << 64))),
        v4 => v4,
    }
}

fn is_scanner_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    TRAP_FRAGMENTS.iter().any(|needle| path.contains(needle))
        || TRAP_PREFIXES.iter().any(|prefix| path.starts_with(prefix))
        || path
            .split('/')
            .nth(1)
            .is_some_and(|root| TRAP_ROOTS.contains(&root))
}

/// A missing or blank User-Agent counts as hostile.
fn is_hostile_agent(headers: &HeaderMap) -> bool {
    let agent = headers
        .get(header::USER_AGENT)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).to_ascii_lowercase())
        .unwrap_or_default();
    let matches_any = |needles: &[&str]| needles.iter().any(|needle| agent.contains(needle));
    agent.trim().is_empty() || (!matches_any(ALLOWED_AGENTS) && matches_any(HOSTILE_AGENTS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, middleware::from_fn_with_state, routing::get};
    use tower::ServiceExt;

    const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                           (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

    fn ip(raw: &str) -> IpAddr {
        raw.parse().unwrap()
    }

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    fn shield(burst: u32, per_sec: f64) -> Shield {
        Shield::new(ShieldConfig {
            burst,
            per_sec,
            ..ShieldConfig::default()
        })
    }

    fn app(shield: Arc<Shield>) -> Router {
        Router::new()
            .route(
                "/",
                get(|| async { ([(header::X_FRAME_OPTIONS, "SAMEORIGIN")], "home") }),
            )
            .route("/healthz", get(|| async { "ok" }))
            .route("/cached", get(|| async { StatusCode::NOT_MODIFIED }))
            .layer(from_fn_with_state(shield, shield_middleware))
    }

    async fn send(app: &Router, method: Method, path: &str, agent: Option<&str>) -> Response {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(agent) = agent {
            req = req.header(header::USER_AGENT, agent);
        }
        let req = req.body(Body::empty()).unwrap();
        app.clone().oneshot(req).await.unwrap()
    }

    #[test]
    fn client_ip_prefers_cloudflare_then_forwarded_then_peer_then_localhost() {
        let trusting = shield(1, 0.0);
        let peer = Some(ip("10.0.0.1"));
        let both = headers(&[
            ("cf-connecting-ip", "203.0.113.7"),
            ("x-forwarded-for", "198.51.100.1"),
        ]);
        assert_eq!(trusting.client_ip(&both, peer), ip("203.0.113.7"));

        let forwarded = headers(&[
            ("cf-connecting-ip", "garbage"),
            ("x-forwarded-for", "unknown, 198.51.100.1, 10.0.0.9"),
        ]);
        assert_eq!(trusting.client_ip(&forwarded, peer), ip("198.51.100.1"));

        let with_port = headers(&[("x-forwarded-for", "198.51.100.2:4711")]);
        assert_eq!(trusting.client_ip(&with_port, peer), ip("198.51.100.2"));

        assert_eq!(trusting.client_ip(&HeaderMap::new(), peer), ip("10.0.0.1"));
        assert_eq!(trusting.client_ip(&HeaderMap::new(), None), ip("127.0.0.1"));

        let direct = Shield::new(ShieldConfig {
            trust_proxy: false,
            ..ShieldConfig::default()
        });
        assert_eq!(direct.client_ip(&both, peer), ip("10.0.0.1"));
    }

    #[test]
    fn bucket_key_groups_ipv6_by_64_and_unwraps_mapped_ipv4() {
        assert_eq!(bucket_key(ip("2001:db8:1:2:aaaa::1")), ip("2001:db8:1:2::"));
        assert_ne!(bucket_key(ip("2001:db8:1:3::1")), ip("2001:db8:1:2::"));
        assert_eq!(bucket_key(ip("::ffff:192.0.2.1")), ip("192.0.2.1"));
    }

    #[test]
    fn scanner_paths_are_detected_and_docs_paths_are_not() {
        for path in [
            "/.env",
            "/api/.ENV.local",
            "/.git/config",
            "/wp-login",
            "/blog/wp-includes/x.xml",
            "/phpmyadmin",
            "/xmlrpc",
            "/admin",
            "/admin/login",
            "/administrator/",
            "/actuator/env",
            "/cgi-bin/luci",
            "/boaform/x",
            "/vendor/phpunit",
            "/config.json",
            "/a/../b",
            "/a%00",
            "/%2E%2e/etc/passwd",
            "/index.php",
            "/x.aspx",
            "/x.jsp",
            "/dump.sql",
            "/site.bak",
            "/site.tar.gz",
            "/site.zip",
        ] {
            assert!(is_scanner_path(path), "{path} should be trapped");
        }
        for path in [
            "/",
            "/healthz",
            "/robots.txt",
            "/sitemap.xml",
            "/llms.txt",
            "/style.css",
            "/favicon.svg",
            "/.well-known/security.txt",
            "/docs/connect-claude",
            "/admin-guide",
            "/docs/admin",
            "/docs/configuration",
            "/_trap",
        ] {
            assert!(!is_scanner_path(path), "{path} should be reachable");
        }
    }

    #[test]
    fn hostile_agents_are_blocked_and_allowlisted_agents_never_are() {
        assert!(is_hostile_agent(&HeaderMap::new()));
        let hostile = |agent: &str| {
            let mut map = HeaderMap::new();
            map.insert(header::USER_AGENT, HeaderValue::from_str(agent).unwrap());
            is_hostile_agent(&map)
        };
        assert!(hostile("") && hostile("   "));
        for agent in HOSTILE_AGENTS {
            let agent = format!("Mozilla/5.0 (compatible; {}/1.0)", agent.to_uppercase());
            assert!(hostile(&agent), "{agent} should be blocked");
        }
        for agent in [
            BROWSER,
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
            "Mozilla/5.0 (compatible; ClaudeBot/1.0; +claudebot@anthropic.com)",
            "Mozilla/5.0 (compatible; Claude-User/1.0)",
            "Anthropic/1.0",
            "OAI-SearchBot/1.0",
            "Mozilla/5.0 (compatible; ChatGPT-User/1.0)",
            "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
            "Mozilla/5.0 (compatible; bingbot/2.0)",
            "DuckDuckBot/1.1",
            "Mozilla/5.0 (Macintosh) (Applebot/0.1)",
            "curl/8.5.0",
            "Mozilla/5.0 HeadlessChrome/143.0 (compatible; Claude-User/1.0)",
        ] {
            assert!(!hostile(agent), "{agent} should be allowed");
        }
    }

    #[test]
    fn token_bucket_exhausts_refills_and_is_per_ip() {
        let shield = shield(2, 1.0);
        let start = Instant::now();
        let caller = ip("192.0.2.1");
        assert_eq!(shield.admit(caller, start), Ok(()));
        assert_eq!(shield.admit(caller, start), Ok(()));
        assert_eq!(shield.admit(caller, start), Err(RATE_LIMIT_RETRY_SECS));
        assert_eq!(shield.admit(ip("192.0.2.2"), start), Ok(()));

        let half = start + Duration::from_millis(500);
        assert_eq!(shield.admit(caller, half), Err(RATE_LIMIT_RETRY_SECS));
        assert_eq!(shield.admit(caller, start + Duration::from_secs(1)), Ok(()));

        // A long idle period refills to the burst, not beyond it.
        let later = start + Duration::from_secs(600);
        assert_eq!(shield.admit(caller, later), Ok(()));
        assert_eq!(shield.admit(caller, later), Ok(()));
        assert_eq!(shield.admit(caller, later), Err(RATE_LIMIT_RETRY_SECS));
    }

    #[test]
    fn strikes_escalate_expire_and_are_forgiven() {
        let shield = shield(100, 1.0);
        let caller = ip("192.0.2.1");
        let mut now = Instant::now();
        for cooldown in [60, 300, 1800, 1800] {
            shield.strike(caller, now);
            assert_eq!(shield.admit(caller, now), Err(cooldown));
            now += Duration::from_secs(cooldown);
            assert_eq!(shield.admit(caller, now), Ok(()));
        }
        now += STRIKE_TTL;
        shield.strike(caller, now);
        assert_eq!(shield.admit(caller, now), Err(60));
    }

    #[test]
    fn full_shards_evict_their_stalest_entry() {
        let shield = Shield::new(ShieldConfig {
            max_tracked_ips: SHARDS * 2,
            ..ShieldConfig::default()
        });
        let start = Instant::now();
        for n in 0..5_000_u32 {
            let caller = IpAddr::V4(Ipv4Addr::from_bits(n));
            let _ = shield.admit(caller, start + Duration::from_millis(n.into()));
            let index = shield.hasher.hash_one(caller) as usize % SHARDS;
            let shard = shield.shards[index].lock().unwrap();
            assert!(shard.len() <= 2 && shard.contains_key(&caller));
        }

        // With one shared shard, touching the older entry makes the other one the victim.
        let same_shard: Vec<IpAddr> = (0..)
            .map(|n| IpAddr::V4(Ipv4Addr::from_bits(0x0A00_0000 + n)))
            .filter(|ip| (shield.hasher.hash_one(ip) as usize).is_multiple_of(SHARDS))
            .take(3)
            .collect();
        let at = |secs| start + Duration::from_secs(secs);
        for (caller, secs) in [(0, 10), (1, 11), (0, 12), (2, 13)] {
            let _ = shield.admit(same_shard[caller], at(secs));
        }
        let shard = shield.shards[0].lock().unwrap();
        assert!(shard.contains_key(&same_shard[0]) && shard.contains_key(&same_shard[2]));
        assert!(!shard.contains_key(&same_shard[1]));
    }

    #[tokio::test]
    async fn honeypot_blocks_only_the_caller_that_hit_it() {
        let shield = Arc::new(shield(30, 5.0));
        let app = app(shield.clone());
        shield.record_honeypot(&headers(&[("cf-connecting-ip", "203.0.113.7")]), None);
        assert_eq!(
            send(&app, Method::GET, "/", Some(BROWSER)).await.status(),
            200
        );

        let req = Request::builder()
            .uri("/")
            .header(header::USER_AGENT, BROWSER)
            .header("cf-connecting-ip", "203.0.113.7")
            .body(Body::empty())
            .unwrap();
        let blocked = app.oneshot(req).await.unwrap();
        assert_eq!(blocked.status(), 429);
        assert_eq!(blocked.headers()[header::RETRY_AFTER], "60");
        assert_eq!(blocked.headers()[header::CACHE_CONTROL], "no-store");
    }

    #[tokio::test]
    async fn socket_peers_are_limited_separately() {
        let app = app(Arc::new(shield(1, 0.0)));
        for (peer, status) in [
            ("192.0.2.1:1", 200),
            ("192.0.2.1:2", 429),
            ("192.0.2.2:1", 200),
        ] {
            let mut req = Request::builder()
                .uri("/")
                .header(header::USER_AGENT, BROWSER)
                .body(Body::empty())
                .unwrap();
            req.extensions_mut()
                .insert(ConnectInfo::<SocketAddr>(peer.parse().unwrap()));
            assert_eq!(app.clone().oneshot(req).await.unwrap().status(), status);
        }
    }

    #[tokio::test]
    async fn scanner_path_is_rejected_then_blocks_the_caller() {
        let app = app(Arc::new(shield(30, 5.0)));
        assert_eq!(
            send(&app, Method::GET, "/.env", Some(BROWSER))
                .await
                .status(),
            404
        );
        assert_eq!(
            send(&app, Method::GET, "/", Some(BROWSER)).await.status(),
            429
        );
        assert_eq!(
            send(&app, Method::GET, "/healthz", None).await.status(),
            200
        );
    }

    #[tokio::test]
    async fn rate_limit_spares_health_probes() {
        let app = app(Arc::new(shield(1, 0.0)));
        assert_eq!(
            send(&app, Method::GET, "/", Some(BROWSER)).await.status(),
            200
        );
        let limited = send(&app, Method::GET, "/", Some(BROWSER)).await;
        assert_eq!(limited.status(), 429);
        assert_eq!(limited.headers()[header::RETRY_AFTER], "5");
        for _ in 0..50 {
            assert_eq!(
                send(&app, Method::GET, "/healthz", None).await.status(),
                200
            );
        }
    }

    #[tokio::test]
    async fn only_get_and_head_are_allowed() {
        let app = app(Arc::new(shield(30, 5.0)));
        assert_eq!(
            send(&app, Method::HEAD, "/", Some(BROWSER)).await.status(),
            200
        );
        for method in [
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::TRACE,
        ] {
            let response = send(&app, method, "/", Some(BROWSER)).await;
            assert_eq!(response.status(), 405);
            assert_eq!(response.headers()[header::ALLOW], "GET, HEAD");
        }
    }

    #[tokio::test]
    async fn every_response_is_hardened_and_only_errors_are_noindex() {
        let app = app(Arc::new(shield(30, 5.0)));
        for (method, path, agent, status) in [
            (Method::GET, "/", Some(BROWSER), 200),
            (Method::GET, "/healthz", None, 200),
            (Method::GET, "/cached", Some(BROWSER), 304),
            (Method::GET, "/missing", Some(BROWSER), 404),
            (Method::POST, "/", Some(BROWSER), 405),
            (Method::GET, "/", None, 403),
            (Method::GET, "/.git/HEAD", Some(BROWSER), 404),
            (Method::GET, "/", Some(BROWSER), 429),
        ] {
            let response = send(&app, method, path, agent).await;
            assert_eq!(response.status(), status, "{path}");
            for (name, value) in SECURITY_HEADERS {
                let sent: Vec<_> = response.headers().get_all(&name).iter().collect();
                assert_eq!(sent, [&value], "{path} {name}");
            }
            let noindex = response.headers().contains_key("x-robots-tag");
            assert_eq!(noindex, status >= 400, "{path}");
        }
    }
}
