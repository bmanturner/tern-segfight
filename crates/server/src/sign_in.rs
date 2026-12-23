//! Signing in with GitHub's device flow. The server talks to GitHub; the plugin only ever sees the
//! code to type in, and at the end a game token.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;
use tokio::sync::Semaphore;

use crate::App;
use crate::error::Error;
use crate::github::{Answer, User};
use crate::keys;
use crate::settings::SignIn;

const HOUR: i64 = 60 * 60 * 1000;
/// Sign-ins started in an hour from one address, and from all together. No flow lives longer than an
/// hour, so the second number also bounds how many there are.
const STARTS_PER_ADDRESS: usize = 10;
const STARTS: usize = 200;
/// Requests to GitHub at one time.
const AT_ONCE: usize = 8;

/// Sign-ins under way, in memory only.
pub struct Flows {
    state: Mutex<State>,
    github: Arc<Semaphore>,
}

#[derive(Default)]
struct State {
    flows: HashMap<String, Flow>,
    /// When and from where sign-ins were started in the last hour.
    starts: VecDeque<(i64, IpAddr)>,
}

/// Times are in milliseconds.
struct Flow {
    device_code: String,
    interval: i64,
    next_poll: i64,
    expires: i64,
    /// A request is asking GitHub right now.
    asking: bool,
}

#[derive(Serialize)]
pub struct Started {
    flow: String,
    user_code: String,
    verification_uri: String,
    expires_in: i64,
    interval: i64,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Status {
    Pending { interval: i64 },
    Denied,
    Expired,
    NotAllowed,
    Done { token: String, player: Player },
}

#[derive(Serialize)]
pub struct Player {
    pub id: i64,
    pub name: String,
}

impl Flows {
    pub fn new() -> Flows {
        Flows {
            state: Mutex::default(),
            github: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that `address` starts a sign-in, unless there have been too many.
    fn admit(&self, address: IpAddr, now: i64) -> Result<(), Error> {
        let mut state = self.lock();
        while state
            .starts
            .front()
            .is_some_and(|&(time, _)| time <= now - HOUR)
        {
            state.starts.pop_front();
        }
        state.flows.retain(|_, flow| flow.expires > now);
        let from_here = state
            .starts
            .iter()
            .filter(|start| start.1 == address)
            .count();
        if from_here >= STARTS_PER_ADDRESS || state.starts.len() >= STARTS {
            return Err(Error::too_many(
                "There have been too many sign-ins. Try again in an hour.",
            ));
        }
        state.starts.push_back((now, address));
        Ok(())
    }
}

pub async fn start(app: Arc<App>, address: IpAddr) -> Result<Started, Error> {
    app.flows.admit(address, app.clock.millis())?;
    let permit = app
        .flows
        .github
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| Error::internal())?;
    tokio::task::spawn_blocking(move || {
        let code = app.github.device_code().map_err(Error::github)?;
        drop(permit);
        let now = app.clock.millis();
        let flow = keys::random_id();
        app.flows.lock().flows.insert(
            flow.clone(),
            Flow {
                device_code: code.device_code,
                interval: code.interval,
                next_poll: now + code.interval * 1000,
                expires: now + code.expires_in * 1000,
                asking: false,
            },
        );
        Ok(Started {
            flow,
            user_code: code.user_code,
            verification_uri: code.verification_uri,
            expires_in: code.expires_in,
            interval: code.interval,
        })
    })
    .await
    .map_err(|_| Error::internal())?
}

/// Says how a sign-in is going, asking GitHub if it is time to.
pub async fn poll(app: Arc<App>, id: String) -> Result<Status, Error> {
    let permit = app.flows.github.clone().try_acquire_owned();
    let device_code = {
        let mut state = app.flows.lock();
        let now = app.clock.millis();
        // Unknown flows count as expired: after a restart the player just starts again.
        let Some(flow) = state.flows.get_mut(&id) else {
            return Ok(Status::Expired);
        };
        if now >= flow.expires {
            state.flows.remove(&id);
            return Ok(Status::Expired);
        }
        if flow.asking || now < flow.next_poll || permit.is_err() {
            return Ok(Status::Pending {
                interval: flow.interval,
            });
        }
        flow.asking = true;
        flow.device_code.clone()
    };
    // From here on it runs to its end even if the plugin hangs up.
    tokio::task::spawn_blocking(move || {
        let answer = app.github.poll(&device_code);
        let token = {
            let mut state = app.flows.lock();
            // It may have expired meanwhile and been cleared away.
            let Some(flow) = state.flows.get_mut(&id) else {
                return Ok(Status::Expired);
            };
            let end = match answer {
                Ok(Answer::Token(token)) => Ok(token),
                Ok(Answer::Denied) => Err(Status::Denied),
                Ok(Answer::Expired) => Err(Status::Expired),
                Ok(Answer::Pending | Answer::SlowDown(_)) | Err(_) => {
                    match answer {
                        Ok(Answer::SlowDown(wanted)) => {
                            // Five seconds more is the rule; a clamp keeps nonsense out.
                            flow.interval =
                                wanted.unwrap_or(0).max(flow.interval + 5).min(HOUR / 1000);
                        }
                        // GitHub may recover before the code runs out.
                        Err(why) => eprintln!("GitHub: {why}"),
                        _ => {}
                    }
                    flow.asking = false;
                    flow.next_poll = app.clock.millis() + flow.interval * 1000;
                    return Ok(Status::Pending {
                        interval: flow.interval,
                    });
                }
            };
            state.flows.remove(&id);
            match end {
                Ok(token) => token,
                Err(status) => return Ok(status),
            }
        };
        // The code is used up, so this is the only chance to learn who it is.
        let user = app.github.user(&token).or_else(|_| app.github.user(&token));
        drop(token);
        drop(permit);
        let user = user.map_err(Error::github)?;
        app.db.write(|tx, now| admit_user(tx, &app, &user, now))
    })
    .await
    .map_err(|_| Error::internal())?
}

/// Creates or updates the account and makes a game token, if this person may sign in.
fn admit_user(tx: &Transaction, app: &App, user: &User, now: i64) -> Result<Status, Error> {
    if let SignIn::Limited(allowed) = &app.settings.sign_in
        && !allowed.contains(&user.id)
    {
        return Ok(Status::NotAllowed);
    }
    let key = keys::blocked_key(&app.settings.secret, user.id);
    let blocked = tx
        .prepare(
            "SELECT 1 FROM players WHERE blocked = 1 AND (github_id = ?1 OR blocked_key = ?2)",
        )?
        .exists(params![user.id, key])?;
    if blocked {
        return Ok(Status::NotAllowed);
    }
    // Only the numeric id says who it is: logins can change hands.
    let id = tx.query_row(
        "INSERT INTO players (github_id, name, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (github_id) DO UPDATE SET name = excluded.name
         RETURNING id",
        params![user.id, user.login, now],
        |row| row.get(0),
    )?;
    Ok(Status::Done {
        token: issue_token(tx, id, now)?,
        player: Player {
            id,
            name: user.login.clone(),
        },
    })
}

/// Makes a game token, of which only the hash stays here.
pub fn issue_token(tx: &Transaction, player: i64, now: i64) -> rusqlite::Result<String> {
    let token = keys::new_token();
    tx.execute(
        "INSERT INTO tokens (hash, player_id, created_at) VALUES (?1, ?2, ?3)",
        params![keys::token_hash(&token), player, now],
    )?;
    Ok(token)
}

/// Whom a game token belongs to.
pub fn player(tx: &Transaction, app: &App, hash: &[u8; 32]) -> Result<Player, Error> {
    let open = app.settings.sign_in == SignIn::Open;
    tx.prepare_cached(
        "SELECT p.id, p.name FROM tokens t JOIN players p ON p.id = t.player_id
         WHERE t.hash = ?1 AND p.blocked = 0 AND p.deleted_at IS NULL AND NOT (p.test = 1 AND ?2)",
    )?
    .query_row(params![hash, open], |row| {
        Ok(Player {
            id: row.get(0)?,
            name: row.get(1)?,
        })
    })
    .optional()?
    .ok_or_else(signed_out)
}

pub fn signed_out() -> Error {
    Error::new(
        axum::http::StatusCode::UNAUTHORIZED,
        "signed_out",
        "You are not signed in, or not any more. Sign in again.",
    )
}

/// Deletes an account. Its warriors stay, without a name.
pub fn delete_account(
    tx: &Transaction,
    player: i64,
    now: i64,
    blocked_key: Option<[u8; 32]>,
) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM tokens WHERE player_id = ?1", [player])?;
    tx.execute(
        "UPDATE players SET github_id = NULL, name = '', deleted_at = ?2, blocked_key = ?3
         WHERE id = ?1",
        params![player, now, blocked_key],
    )?;
    Ok(())
}
