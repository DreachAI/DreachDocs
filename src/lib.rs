pub mod assets;
pub mod config;
pub mod content;
pub mod render;
pub mod routes;
pub mod shield;

use axum::Router;
use config::Config;
use shield::Shield;
use std::sync::Arc;

/// Build the complete Axum application router with anti-bot shield & security headers.
pub fn app(config: Config) -> Router {
    let shield = Arc::new(Shield::new(config.shield.clone()));
    routes::router(shield)
}
