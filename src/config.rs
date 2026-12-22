//! Runtime configuration, read once from the environment at startup.

use std::{
    env,
    fmt::Display,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    str::FromStr,
};

use crate::shield::ShieldConfig;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub shield: ShieldConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_lookup(|_| None)
    }
}

impl Config {
    /// Read the environment; unset or invalid values fall back to their defaults.
    pub fn from_env() -> Self {
        Self::from_lookup(|name| env::var(name).ok())
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let ip = parse_or(&lookup, "BIND", IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        let port = parse_or(&lookup, "PORT", 8080);
        Self {
            bind: SocketAddr::new(ip, port),
            shield: ShieldConfig {
                trust_proxy: parse_or(&lookup, "TRUST_PROXY", true),
                burst: parse_or(&lookup, "RATE_LIMIT_BURST", 30),
                // Parsed as an integer: `NaN` or `inf` would silently disable the limit.
                per_sec: f64::from(parse_or(&lookup, "RATE_LIMIT_PER_SEC", 5_u32)),
                ..ShieldConfig::default()
            },
        }
    }
}

fn parse_or<T: FromStr + Display>(
    lookup: impl Fn(&str) -> Option<String>,
    name: &str,
    default: T,
) -> T {
    let Some(raw) = lookup(name) else {
        return default;
    };
    raw.trim().parse().unwrap_or_else(|_| {
        tracing::warn!(name, value = %raw, %default, "invalid setting, using default");
        default
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let config = Config::default();
        assert_eq!(config.bind, SocketAddr::from(([0, 0, 0, 0], 8080)));
        assert!(config.shield.trust_proxy);
    }

    #[test]
    fn reads_overrides_and_ignores_invalid_values() {
        let config = Config::from_lookup(|name| {
            let value = match name {
                "BIND" => "::1",
                "PORT" => "not-a-port",
                "TRUST_PROXY" => "false",
                "RATE_LIMIT_BURST" => "7",
                "RATE_LIMIT_PER_SEC" => "NaN",
                _ => return None,
            };
            Some(value.to_owned())
        });
        assert_eq!(config.bind.to_string(), "[::1]:8080");
        assert!(!config.shield.trust_proxy);
        assert_eq!(config.shield.burst, 7);
        assert_eq!(config.shield.per_sec, 5.0);
    }
}
