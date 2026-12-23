use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Who may sign in with GitHub.
#[derive(Clone, PartialEq, Eq)]
pub enum SignIn {
    Open,
    /// Only these numeric GitHub ids; test accounts work too.
    Limited(Vec<i64>),
}

/// Sources of house warriors.
pub type House = &'static [&'static str];

/// What the environment says. It has no `Debug` on purpose, since it holds the secret.
#[derive(Clone)]
pub struct Settings {
    pub db: PathBuf,
    pub listen: SocketAddr,
    pub secret: String,
    pub github_url: String,
    pub github_api_url: String,
    pub sign_in: SignIn,
    /// Every request comes through Fly's proxy, so `Fly-Client-IP` can be believed.
    pub behind_fly: bool,
    /// Not from the environment; tests bring their own.
    pub house: House,
}

impl Settings {
    pub fn from_env() -> Result<Settings, String> {
        let listen = text("SEGFIGHT_LISTEN").unwrap_or_else(|| "127.0.0.1:8080".into());
        let url = |name, real: &str| {
            let url = text(name).unwrap_or_else(|| real.into());
            url.trim_end_matches('/').to_string()
        };
        Ok(Settings {
            db: db_from_env()?,
            listen: listen
                .parse()
                .map_err(|_| "SEGFIGHT_LISTEN must be an address and port, like 0.0.0.0:8080")?,
            secret: secret_from_env()?,
            github_url: url("SEGFIGHT_GITHUB_URL", "https://github.com"),
            github_api_url: url("SEGFIGHT_GITHUB_API_URL", "https://api.github.com"),
            sign_in: sign_in_from_env()?,
            behind_fly: match text("SEGFIGHT_BEHIND_FLY").as_deref() {
                None | Some("false") => false,
                Some("true") => true,
                Some(_) => return Err("SEGFIGHT_BEHIND_FLY must be true or false".into()),
            },
            house: segfight_core::house::SOURCES,
        })
    }
}

fn text(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

pub fn db_from_env() -> Result<PathBuf, String> {
    text("SEGFIGHT_DB")
        .map(PathBuf::from)
        .ok_or_else(|| "SEGFIGHT_DB must say where the database is".into())
}

pub fn secret_from_env() -> Result<String, String> {
    text("SEGFIGHT_SECRET")
        .filter(|secret| secret.len() >= 32)
        .ok_or_else(|| "SEGFIGHT_SECRET must be set to at least 32 random characters".into())
}

pub fn sign_in_from_env() -> Result<SignIn, String> {
    match text("SEGFIGHT_SIGN_IN").as_deref() {
        Some("open") => Ok(SignIn::Open),
        None | Some("limited") => text("SEGFIGHT_ALLOWED_GITHUB_IDS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(|id| id.parse().ok().filter(|&id| id > 0))
            .collect::<Option<Vec<i64>>>()
            .map(SignIn::Limited)
            .ok_or_else(|| {
                "SEGFIGHT_ALLOWED_GITHUB_IDS must be numeric ids with commas between them".into()
            }),
        Some(_) => Err("SEGFIGHT_SIGN_IN must be limited or open".into()),
    }
}
