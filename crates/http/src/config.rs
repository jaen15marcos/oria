//! Configuration from the environment (spec 7.7). A missing or wrong value stops the start.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use figment::providers::Env;
use figment::{Figment, Provider};
use serde::Deserialize;

pub const ENV_PREFIX: &str = "APP_";

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Config {
    /// Address and port to listen on (`APP_BIND`).
    pub bind: SocketAddr,
    /// Directory holding the built front end (`APP_STATIC_DIR`).
    pub static_dir: PathBuf,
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

    fn values(pairs: &[(&str, &str)]) -> impl Provider {
        let map: std::collections::BTreeMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Serialized::defaults(map)
    }

    #[test]
    fn config_loads_bind_and_static_dir() {
        let dir = static_dir("config-loads");
        let config = Config::load(values(&[
            ("bind", "127.0.0.1:8080"),
            ("static_dir", dir.to_str().unwrap()),
        ]))
        .unwrap();
        assert_eq!(config.bind, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(config.static_dir, dir);
    }

    #[test]
    fn config_missing_value_is_an_error_that_names_the_key() {
        let dir = static_dir("config-missing");
        let error = Config::load(values(&[("static_dir", dir.to_str().unwrap())])).unwrap_err();
        assert!(error.to_string().contains("`bind`"), "{error}");
        assert!(error.to_string().contains("APP_"), "{error}");

        let error = Config::load(values(&[("bind", "127.0.0.1:8080")])).unwrap_err();
        assert!(error.to_string().contains("`static_dir`"), "{error}");
    }

    #[test]
    fn config_unparsable_address_is_an_error() {
        let dir = static_dir("config-address");
        let error = Config::load(values(&[
            ("bind", "not an address"),
            ("static_dir", dir.to_str().unwrap()),
        ]))
        .unwrap_err();
        assert!(error.to_string().contains("bind"), "{error}");
    }

    #[test]
    fn config_static_dir_without_index_html_is_an_error() {
        let dir = static_dir("config-no-index");
        std::fs::remove_file(dir.join("index.html")).unwrap();
        let error = Config::load(values(&[
            ("bind", "127.0.0.1:8080"),
            ("static_dir", dir.to_str().unwrap()),
        ]))
        .unwrap_err();
        assert!(error.to_string().contains("index.html"), "{error}");
    }
}
