# DreachDocs

Public documentation server for Dreach, served at [docs.dreach.ai](https://docs.dreach.ai). One Rust binary, no JavaScript, no database, no files read at runtime.

## How it works

- `content/mcp.md` is the source of `/mcp` (HTML) and `/mcp.md` (raw). `/llms.txt` and `/robots.txt` live in `src/content.rs`.
- `src/routes.rs` is the `axum` router. Markdown, CSS and icons are compiled into the binary, so a content change needs a rebuild.
- `src/shield.rs` screens every request: GET and HEAD only, per-IP rate limit, scanner-path and `/_trap` cooldowns, then a User-Agent filter. It also sets the security headers. `/healthz` skips the per-IP and User-Agent checks.

## Run

```bash
cargo run    # http://localhost:8080/mcp
cargo test   # unit tests and tests/e2e.rs
```

Settings come from environment variables and are defined in `src/config.rs`: `PORT`, `BIND`, `TRUST_PROXY`, `RATE_LIMIT_BURST`, `RATE_LIMIT_PER_SEC`. `RUST_LOG` sets the log level.

`TRUST_PROXY` is on by default: the client IP comes from `CF-Connecting-IP`, then `X-Forwarded-For`. The origin must only be reachable through Cloudflare. Otherwise callers can forge their IP and avoid the rate limit.

## Docker

```bash
docker build -t dreach-docs .
docker run --rm -p 8080:8080 dreach-docs
```

The image is distroless and runs as UID 65532. It has no shell, so probe `/healthz` over HTTP.
