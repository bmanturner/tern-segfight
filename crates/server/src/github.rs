//! The three requests of GitHub's device flow. All of them block.
//!
//! Failures are described by fixed texts, so nothing GitHub sent and no code or token can end up in
//! the log.

use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use ureq::{Agent, Body, http::Response};

/// Public by design; the device flow needs no client secret.
const CLIENT_ID: &str = "Ov23linv0w8Eofr0lKfq";
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct GitHub {
    agent: Agent,
    url: String,
    api_url: String,
}

#[derive(Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: i64,
    #[serde(default = "usual_interval")]
    pub interval: i64,
}

fn usual_interval() -> i64 {
    5
}

pub enum Answer {
    /// The person agreed; this is a GitHub token.
    Token(String),
    Pending,
    /// Asked too often. GitHub may say what interval it wants from now on.
    SlowDown(Option<i64>),
    Denied,
    Expired,
}

#[derive(Deserialize)]
pub struct User {
    pub id: i64,
    pub login: String,
}

/// What went wrong, without any detail that could be secret.
pub type Failure = &'static str;

impl GitHub {
    pub fn new(url: String, api_url: String) -> GitHub {
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent("segfight-server")
            .build();
        GitHub {
            agent: config.into(),
            url,
            api_url,
        }
    }

    pub fn device_code(&self) -> Result<DeviceCode, Failure> {
        let answer = self
            .agent
            .post(format!("{}/login/device/code", self.url))
            .header("Accept", "application/json")
            .send_form([("client_id", CLIENT_ID)]);
        let code: DeviceCode = read(answer)?;
        let plain = |text: &str, most: usize, extra: &[u8]| {
            (1..=most).contains(&text.len())
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
        };
        // The player is told to open this address, so it has to be a page of GitHub's.
        let page = code.verification_uri.strip_prefix(&self.url);
        let good = page.is_some_and(|page| page.starts_with('/') && plain(page, 100, b"/-_"))
            && plain(&code.user_code, 20, b"-")
            && plain(&code.device_code, 200, b"-_")
            && (1..=3600).contains(&code.expires_in)
            && (1..=60).contains(&code.interval);
        if good {
            Ok(code)
        } else {
            Err("the device code made no sense")
        }
    }

    /// Asks whether the person has entered the code yet.
    pub fn poll(&self, device_code: &str) -> Result<Answer, Failure> {
        #[derive(Deserialize)]
        struct Raw {
            access_token: Option<String>,
            error: Option<String>,
            interval: Option<i64>,
        }
        let answer = self
            .agent
            .post(format!("{}/login/oauth/access_token", self.url))
            .header("Accept", "application/json")
            .send_form([
                ("client_id", CLIENT_ID),
                ("device_code", device_code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ]);
        let raw: Raw = read(answer)?;
        match (raw.access_token, raw.error.as_deref()) {
            (Some(token), None)
                if !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                Ok(Answer::Token(token))
            }
            (None, Some("authorization_pending")) => Ok(Answer::Pending),
            (None, Some("slow_down")) => Ok(Answer::SlowDown(raw.interval)),
            (None, Some("access_denied")) => Ok(Answer::Denied),
            (None, Some("expired_token" | "incorrect_device_code")) => Ok(Answer::Expired),
            _ => Err("the answer to a poll made no sense"),
        }
    }

    /// Whose token this is.
    pub fn user(&self, token: &str) -> Result<User, Failure> {
        let answer = self
            .agent
            .get(format!("{}/user", self.api_url))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"))
            .call();
        let user: User = read(answer)?;
        let good = user.id > 0
            && (1..=100).contains(&user.login.len())
            && user
                .login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
        if good {
            Ok(user)
        } else {
            Err("the user made no sense")
        }
    }
}

fn read<T: DeserializeOwned>(answer: Result<Response<Body>, ureq::Error>) -> Result<T, Failure> {
    let mut answer = answer.map_err(|_| "no answer")?;
    if !answer.status().is_success() {
        return Err("it answered with an error");
    }
    let body = answer
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
        .map_err(|_| "the answer broke off or was too long")?;
    serde_json::from_slice(&body).map_err(|_| "the answer was not what was expected")
}
