//! Static files compiled into the binary.

pub const STYLE_CSS: &str = include_str!("../assets/style.css");
pub const FAVICON_SVG: &str = include_str!("../assets/favicon.svg");
pub const FONT: &[u8] = include_bytes!("../assets/hanken-grotesk-latin-var.woff2");
