//! Configuration from the environment (spec 7.7). A missing or wrong value stops the start.

use std::fmt;
use std::net::SocketAddr;
use std::num::{NonZeroU32, NonZeroU64};
use std::path::PathBuf;

use figment::providers::Env;
use figment::{Figment, Provider};
use secrecy::SecretString;
use serde::Deserialize;

pub const ENV_PREFIX: &str = "APP_";

#[derive(Debug, Deserialize)]
pub struct Config {
    /// Address and port to listen on (`APP_BIND`).
    pub bind: SocketAddr,
    /// Directory holding the built front end (`APP_STATIC_DIR`).
    pub static_dir: PathBuf,
    /// The PostgreSQL to use (`APP_DATABASE_URL`). It holds a password: its `Debug` output and
    /// every error message leave the value out.
    pub database_url: SecretString,
    /// How often the feature flags are read again from their table
    /// (`APP_FLAGS_REFRESH_SECONDS`).
    #[serde(default = "default_flags_refresh_seconds")]
    pub flags_refresh_seconds: NonZeroU64,
    /// Connections this instance keeps to the database (`APP_DATABASE_MAX_CONNECTIONS`).
    #[serde(default = "default_database_max_connections")]
    pub database_max_connections: NonZeroU32,
    /// How long a request waits for a connection before it is answered 503
    /// (`APP_DATABASE_WAIT_SECONDS`).
    #[serde(default = "default_database_wait_seconds")]
    pub database_wait_seconds: NonZeroU64,
    /// How long a person's matches stand before a visit to the home screen works them out
    /// again (`APP_MATCHES_FRESH_SECONDS`, 300; 0 is on every visit). The price is that a
    /// newly published role can reach a person that much later; a closed role, their own
    /// answers and what they keep or turn down always show at once.
    #[serde(default = "default_matches_fresh_seconds")]
    pub matches_fresh_seconds: u64,
    /// Sign-ups one network address may make in an hour (`APP_SIGN_UPS_PER_ADDRESS_HOUR`,
    /// 10; 0 is no limit). See `limits` for how the address is told.
    #[serde(default = "default_sign_ups_per_address_hour")]
    pub sign_ups_per_address_hour: usize,
    /// CV uploads, files or pasted text, one address may make in an hour
    /// (`APP_UPLOADS_PER_ADDRESS_HOUR`, 30; 0 is no limit).
    #[serde(default = "default_uploads_per_address_hour")]
    pub uploads_per_address_hour: usize,
    /// The balancers whose `X-Forwarded-For` is believed (`APP_TRUSTED_PROXIES`): addresses
    /// or networks separated by commas. Empty: none, and behind an unnamed balancer nothing is
    /// limited by address.
    #[serde(default)]
    pub trusted_proxies: String,
    #[serde(flatten)]
    pub models: Models,
}

fn default_database_max_connections() -> NonZeroU32 {
    NonZeroU32::new(crate::db::PoolSize::default().connections).expect("the default is not zero")
}

fn default_matches_fresh_seconds() -> u64 {
    300
}

fn default_sign_ups_per_address_hour() -> usize {
    10
}

fn default_uploads_per_address_hour() -> usize {
    30
}

fn default_database_wait_seconds() -> NonZeroU64 {
    NonZeroU64::new(crate::db::PoolSize::default().wait.as_secs()).expect("the default is not zero")
}

impl Config {
    /// The database pool these settings ask for.
    pub fn pool_size(&self) -> crate::db::PoolSize {
        crate::db::PoolSize {
            connections: self.database_max_connections.get(),
            wait: std::time::Duration::from_secs(self.database_wait_seconds.get()),
        }
    }
}

/// The model gateway's settings, shared by `web` and `worker`.
#[derive(Debug, Deserialize)]
pub struct Models {
    /// The model gateway's main route (`APP_ANTHROPIC_API_KEY`). Without it no model is
    /// called and the features that need one say so.
    #[serde(default)]
    pub anthropic_api_key: Option<SecretString>,
    #[serde(default = "default_anthropic_base_url")]
    pub anthropic_base_url: String,
    /// The second route, OpenAI-compatible (spec 6.4, OWNER SET): `APP_MODEL_ROUTE2_URL`,
    /// `APP_MODEL_ROUTE2_KEY`, `APP_MODEL_ROUTE2_PREFIX`.
    #[serde(default)]
    pub model_route2_url: Option<String>,
    #[serde(default)]
    pub model_route2_key: Option<SecretString>,
    #[serde(default)]
    pub model_route2_prefix: String,
    /// Spending ceilings in US dollars (spec 6.5, OWNER SET): `APP_AI_USER_DAILY_USD`,
    /// `APP_AI_PRODUCT_MONTHLY_USD`.
    #[serde(default = "default_user_daily_usd")]
    pub ai_user_daily_usd: f64,
    #[serde(default = "default_product_monthly_usd")]
    pub ai_product_monthly_usd: f64,
}

/// The `worker` mode: the database, the models, and how often the boards are read
/// (`APP_BOARDS_EVERY_HOURS`, 6 by default) and where the app is for links in email
/// (`APP_PUBLIC_URL`).
#[derive(Debug, Deserialize)]
pub struct WorkerConfig {
    pub database_url: SecretString,
    #[serde(flatten)]
    pub models: Models,
    #[serde(default = "default_boards_every_hours")]
    pub boards_every_hours: NonZeroU64,
    #[serde(default = "default_public_url")]
    pub public_url: String,
    /// The aggregator (objective 18, OWNER SET): `APP_ADZUNA_APP_ID`, `APP_ADZUNA_APP_KEY`.
    #[serde(default)]
    pub adzuna_app_id: Option<String>,
    #[serde(default)]
    pub adzuna_app_key: Option<SecretString>,
}

impl WorkerConfig {
    /// The aggregator's keys, when both are set.
    pub fn adzuna(&self) -> Option<jobs::adzuna::Keys> {
        match (&self.adzuna_app_id, &self.adzuna_app_key) {
            (Some(app_id), Some(app_key)) => Some(jobs::adzuna::Keys {
                app_id: app_id.clone(),
                app_key: app_key.clone(),
            }),
            _ => None,
        }
    }
}

fn default_boards_every_hours() -> NonZeroU64 {
    const DEFAULT: NonZeroU64 = NonZeroU64::new(6).unwrap();
    DEFAULT
}

fn default_public_url() -> String {
    "http://localhost:8080".into()
}

impl WorkerConfig {
    /// The worker's settings from the `APP_` environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(Env::prefixed(ENV_PREFIX))
    }

    /// The same from any provider, so a test need not touch the environment.
    pub fn load(provider: impl Provider) -> Result<Self, ConfigError> {
        Figment::from(provider)
            .extract()
            .map_err(|error| ConfigError(error.to_string()))
    }
}

fn default_anthropic_base_url() -> String {
    "https://api.anthropic.com".into()
}

fn default_user_daily_usd() -> f64 {
    0.50
}

fn default_product_monthly_usd() -> f64 {
    50.0
}

fn default_flags_refresh_seconds() -> NonZeroU64 {
    const DEFAULT: NonZeroU64 = NonZeroU64::new(30).unwrap();
    DEFAULT
}

#[derive(Debug)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "configuration ({ENV_PREFIX}* in the environment): {}",
            self.0
        )
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// The web server's settings from the `APP_` environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(Env::prefixed(ENV_PREFIX))
    }

    /// Only the database URL, for the `migrate` mode: it needs no address and no front end.
    pub fn database_url_from_env() -> Result<SecretString, ConfigError> {
        Self::database_url(Env::prefixed(ENV_PREFIX))
    }

    /// Only the database's address, for the modes that need nothing else (`migrate`, `companies`).
    pub fn database_url(provider: impl Provider) -> Result<SecretString, ConfigError> {
        Figment::from(provider)
            .extract_inner("database_url")
            .map_err(|error| ConfigError(error.to_string()))
    }

    /// The same from any provider, so a test need not touch the environment.
    pub fn load(provider: impl Provider) -> Result<Self, ConfigError> {
        let config: Self = Figment::from(provider)
            .extract()
            .map_err(|error| ConfigError(error.to_string()))?;
        let index = config.static_dir.join("index.html");
        if !index.is_file() {
            return Err(ConfigError(format!(
                "static_dir: there is no {}",
                index.display()
            )));
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::static_dir;
    use figment::providers::Serialized;
    use figment::value::Value;
    use secrecy::ExposeSecret;

    const URL: &str = "postgres://app:seeded-pass@db.internal:5432/app";

    /// The pairs as the environment would give them: figment reads `30` as a number.
    fn values(pairs: &[(&str, &str)]) -> impl Provider {
        let map: std::collections::BTreeMap<String, Value> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.parse().unwrap()))
            .collect();
        Serialized::defaults(map)
    }

    /// A complete configuration with `change` laid over it; an empty value removes the key.
    fn load(name: &str, change: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let dir = static_dir(name);
        let mut pairs = vec![
            ("bind", "127.0.0.1:8080"),
            ("static_dir", dir.to_str().unwrap()),
            ("database_url", URL),
        ];
        for (key, value) in change {
            pairs.retain(|(existing, _)| existing != key);
            if !value.is_empty() {
                pairs.push((key, value));
            }
        }
        Config::load(values(&pairs))
    }

    #[test]
    fn config_loads_its_values_and_the_default_refresh_time() {
        let config = load("config-loads", &[]).unwrap();
        assert_eq!(config.bind, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(config.static_dir, static_dir("config-loads"));
        assert_eq!(config.database_url.expose_secret(), URL);
        assert_eq!(config.flags_refresh_seconds.get(), 30);
        assert_eq!(config.matches_fresh_seconds, 300);

        let config = load("config-refresh", &[("flags_refresh_seconds", "5")]).unwrap();
        assert_eq!(config.flags_refresh_seconds.get(), 5);
    }

    #[test]
    fn config_sizes_the_database_pool_with_defaults_and_refuses_zero() {
        let config = load("config-pool", &[]).unwrap();
        assert_eq!(config.pool_size(), crate::db::PoolSize::default());
        assert_eq!(config.pool_size().connections, 20);
        assert_eq!(config.pool_size().wait.as_secs(), 5);
        let config = load(
            "config-pool-set",
            &[
                ("database_max_connections", "40"),
                ("database_wait_seconds", "2"),
            ],
        )
        .unwrap();
        assert_eq!(config.pool_size().connections, 40);
        assert_eq!(config.pool_size().wait.as_secs(), 2);
        for setting in ["database_max_connections", "database_wait_seconds"] {
            let error = load("config-pool-zero", &[(setting, "0")]).unwrap_err();
            assert!(error.to_string().contains(setting), "{error}");
        }
    }

    #[test]
    fn config_missing_value_is_an_error_that_names_the_key() {
        for key in ["bind", "static_dir", "database_url"] {
            let error = load("config-missing", &[(key, "")])
                .unwrap_err()
                .to_string();
            assert!(error.contains(&format!("`{key}`")), "{error}");
            assert!(error.contains("APP_"), "{error}");
            assert!(!error.contains("seeded-pass"), "{error}");
        }
        let error = Config::database_url(values(&[("bind", "127.0.0.1:8080")])).unwrap_err();
        assert!(error.to_string().contains("`database_url`"), "{error}");
    }

    #[test]
    fn config_never_shows_the_database_url() {
        let config = load("config-secret", &[]).unwrap();
        let shown = format!("{config:?}");
        assert!(shown.contains("database_url"), "{shown}");
        for part in ["seeded-pass", "db.internal", "postgres://"] {
            assert!(!shown.contains(part), "{shown}");
        }
        // Another value is wrong: its message must not bring the URL along.
        for change in [("bind", "nowhere"), ("flags_refresh_seconds", "0")] {
            let error = load("config-secret", &[change]).unwrap_err().to_string();
            assert!(!error.contains("seeded-pass"), "{error}");
        }
        let url = Config::database_url(values(&[("database_url", URL)])).unwrap();
        assert_eq!(url.expose_secret(), URL);
        assert!(!format!("{url:?}").contains("seeded-pass"));
    }

    #[test]
    fn config_unparsable_address_is_an_error() {
        let error = load("config-address", &[("bind", "not an address")]).unwrap_err();
        assert!(error.to_string().contains("bind"), "{error}");
    }

    #[test]
    fn config_refresh_time_of_zero_or_not_a_number_is_an_error() {
        for value in ["0", "-1", "soon"] {
            let error =
                load("config-refresh-wrong", &[("flags_refresh_seconds", value)]).unwrap_err();
            assert!(
                error.to_string().contains("flags_refresh_seconds"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn config_static_dir_without_index_html_is_an_error() {
        let dir = static_dir("config-no-index");
        std::fs::remove_file(dir.join("index.html")).unwrap();
        let error = Config::load(values(&[
            ("bind", "127.0.0.1:8080"),
            ("static_dir", dir.to_str().unwrap()),
            ("database_url", URL),
        ]))
        .unwrap_err();
        assert!(error.to_string().contains("index.html"), "{error}");
    }
}
