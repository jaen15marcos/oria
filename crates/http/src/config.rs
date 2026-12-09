//! Configuration from the environment (spec 7.7). A missing or wrong value stops the start.

use std::fmt;
use std::net::SocketAddr;
use std::num::NonZeroU64;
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
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(Env::prefixed(ENV_PREFIX))
    }

    /// Only the database URL, for the `migrate` mode: it needs no address and no front end.
    pub fn database_url_from_env() -> Result<SecretString, ConfigError> {
        Self::database_url(Env::prefixed(ENV_PREFIX))
    }

    pub fn database_url(provider: impl Provider) -> Result<SecretString, ConfigError> {
        Figment::from(provider)
            .extract_inner("database_url")
            .map_err(|error| ConfigError(error.to_string()))
    }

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

        let config = load("config-refresh", &[("flags_refresh_seconds", "5")]).unwrap();
        assert_eq!(config.flags_refresh_seconds.get(), 5);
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
