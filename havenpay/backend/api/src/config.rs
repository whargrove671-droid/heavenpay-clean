//! Layered application configuration.
//!
//! Configuration is resolved in order of precedence (highest wins):
//! 1. Environment variables prefixed `HAVENPAY__` (double underscore = nesting)
//! 2. `.env` file (loaded by dotenvy)
//! 3. `config/default.toml` (if present)
//! 4. Hard-coded defaults in this module
//!
//! Secrets (database passwords, API keys) must come from environment variables
//! or a secrets manager — never hard-coded.

use config::{Config, Environment, File};
use serde::Deserialize;

/// Top-level application configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    #[serde(default)]
    #[allow(dead_code)]
    pub redis: RedisConfig,
    pub log: LogConfig,
    pub build: BuildConfig,
    pub webauthn: WebAuthnConfig,
    #[allow(dead_code)]
    pub session: SessionConfig,
    #[serde(default)]
    pub rate_limit: RateLimitConfig,
    #[serde(default)]
    pub ecash: EcashConfig,
    #[serde(default)]
    pub lightning: LightningConfig,
}

/// Lightning Provider configuration (Bitcoin Lightning Gateway/LSP).
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct LightningConfig {
    /// Active Lightning Provider adapter ("alby_hub", "lnbits", "voltage", "mock").
    #[serde(default = "default_lightning_provider")]
    pub provider: String,
    /// Optional API endpoint for gateway or LSP provider.
    #[serde(default)]
    pub api_endpoint: Option<String>,
    /// Optional API key / authentication token for provider.
    #[serde(default)]
    pub api_key: Option<String>,
}

impl Default for LightningConfig {
    fn default() -> Self {
        Self {
            provider: default_lightning_provider(),
            api_endpoint: None,
            api_key: None,
        }
    }
}

fn default_lightning_provider() -> String {
    "alby_hub".to_string()
}

/// Ecash Mint configuration (Cashu protocol).
#[derive(Debug, Clone, Deserialize)]
pub struct EcashConfig {
    #[serde(default = "default_ecash_enabled")]
    pub enabled: bool,
    #[serde(default = "default_ecash_master_seed")]
    pub master_seed: String,
    #[serde(default = "default_ecash_fee_percent")]
    pub fee_percent: u64,
}

impl Default for EcashConfig {
    fn default() -> Self {
        Self {
            enabled: default_ecash_enabled(),
            master_seed: default_ecash_master_seed(),
            fee_percent: default_ecash_fee_percent(),
        }
    }
}

fn default_ecash_enabled() -> bool {
    true
}

fn default_ecash_master_seed() -> String {
    "default_dev_master_seed_change_in_production_0000000000000000".to_string()
}

fn default_ecash_fee_percent() -> u64 {
    1
}

/// Redis connection settings.
#[derive(Debug, Clone, Deserialize)]
pub struct RedisConfig {
    /// Redis connection URL.
    #[serde(default = "default_redis_url")]
    #[allow(dead_code)]
    pub url: String,
}

impl Default for RedisConfig {
    fn default() -> Self {
        Self {
            url: default_redis_url(),
        }
    }
}

fn default_redis_url() -> String {
    "redis://localhost:6379".to_string()
}

/// Rate limiting configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct RateLimitConfig {
    /// Maximum authentication attempts per window (default: 10).
    #[serde(default = "default_rate_limit_max_attempts")]
    pub max_attempts: u32,

    /// Window duration in seconds (default: 300).
    #[serde(default = "default_rate_limit_window_secs")]
    pub window_secs: u64,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            max_attempts: default_rate_limit_max_attempts(),
            window_secs: default_rate_limit_window_secs(),
        }
    }
}

/// HTTP server settings.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    /// Environment (e.g. `development`, `staging`, `production`).
    #[serde(default = "default_environment")]
    pub environment: String,

    /// Bind address (default: `0.0.0.0`).
    #[serde(default = "default_host")]
    pub host: String,

    /// Bind port (default: `3000`).
    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_environment() -> String {
    "development".to_string()
}

/// PostgreSQL connection settings.
#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    /// PostgreSQL connection URL.
    pub url: String,

    /// Maximum number of connections in the pool.
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,

    /// Connection timeout in seconds.
    #[serde(default = "default_connect_timeout_secs")]
    pub connect_timeout_secs: u64,
}

/// Structured logging settings.
#[derive(Debug, Clone, Deserialize)]
pub struct LogConfig {
    /// Log level filter (e.g. `info`, `debug`, `warn`).
    #[serde(default = "default_log_level")]
    pub level: String,

    /// Output format: `json` or `pretty`.
    #[serde(default = "default_log_format")]
    pub format: String,
}

/// Build metadata injected by CI.
#[derive(Debug, Clone, Deserialize)]
pub struct BuildConfig {
    /// Semantic version string.
    #[serde(default = "default_version")]
    pub version: String,

    /// Git commit SHA.
    #[serde(default = "default_sha")]
    pub sha: String,
}
/// WebAuthn / Passkey relying-party settings.
#[derive(Debug, Clone, Deserialize)]
pub struct WebAuthnConfig {
    /// The relying party ID (effective domain, e.g. "havenpay.io").
    #[serde(default = "default_rp_id")]
    pub rp_id: String,

    /// Human-readable relying party name shown by the authenticator.
    #[serde(default = "default_rp_name")]
    pub rp_name: String,

    /// Full origin URL (e.g. "https://havenpay.io").
    #[serde(default = "default_rp_origin")]
    pub rp_origin: String,
}

/// Session configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct SessionConfig {
    /// Session TTL in hours (default: 24).
    #[serde(default = "default_session_ttl_hours")]
    #[allow(dead_code)]
    pub ttl_hours: i64,
}

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    3000
}

fn default_max_connections() -> u32 {
    10
}

fn default_connect_timeout_secs() -> u64 {
    5
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_log_format() -> String {
    "json".to_string()
}

fn default_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn default_sha() -> String {
    "development".to_string()
}

fn default_rp_id() -> String {
    "localhost".to_string()
}

fn default_rp_name() -> String {
    "HavenPay".to_string()
}

fn default_rp_origin() -> String {
    "http://localhost:3000".to_string()
}

fn default_session_ttl_hours() -> i64 {
    24
}

fn default_rate_limit_max_attempts() -> u32 {
    10
}

fn default_rate_limit_window_secs() -> u64 {
    300
}

impl AppConfig {
    /// Load configuration from all sources.
    ///
    /// # Errors
    ///
    /// Returns an error if required values (e.g. `database.url`) are missing
    /// or if deserialization fails.
    pub fn load() -> Result<Self, config::ConfigError> {
        let builder = Config::builder()
            // Layer 1: optional config file
            .add_source(File::with_name("config/default").required(false))
            // Layer 2: environment variables (HAVENPAY__SERVER__PORT = server.port)
            .add_source(
                Environment::with_prefix("HAVENPAY")
                    .separator("__")
                    .try_parsing(true),
            );

        builder.build()?.try_deserialize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        assert_eq!(default_host(), "0.0.0.0");
        assert_eq!(default_port(), 3000);
        assert_eq!(default_max_connections(), 10);
        assert_eq!(default_connect_timeout_secs(), 5);
        assert_eq!(default_log_level(), "info");
        assert_eq!(default_log_format(), "json");
        assert_eq!(default_lightning_provider(), "alby_hub");
    }

    #[test]
    fn build_config_defaults() {
        assert!(!default_version().is_empty());
        assert_eq!(default_sha(), "development");
    }
}
