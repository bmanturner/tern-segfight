//! Signing in with GitHub's device flow. The server talks to GitHub; the plugin only ever sees the
//! code to type in, and at the end a game token.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use tokio::sync::Semaphore;

use crate::App;
use crate::error::Error;
use crate::github::{Answer, User};
use crate::keys;
use crate::settings::SignIn;

const HOUR: i64 = 60 * 60 * 1000;
/// Sign-ins started in an hour from one address, and from all together. Those GitHub did not answer
/// count only for the address. No flow lives longer than an hour, so the second number also bounds
/// how many there are.
const STARTS_PER_ADDRESS: usize = 10;
const STARTS: usize = 200;
/// Starts to remember. Beyond this, the oldest that GitHub did not answer are forgotten.
const REMEMBERED: usize = 10_000;
/// Starts GitHub may refuse in a row before it gets a rest, and the shortest and longest rest in
/// milliseconds. Each further refusal doubles it.
const REFUSALS: u32 = 5;
const SHORT_REST: i64 = 30 * 1000;
const LONG_REST: i64 = 10 * 60 * 1000;
/// Requests to GitHub at one time.
const AT_ONCE: usize = 8;

/// Seconds a token lives without being used.
const UNUSED: i64 = 180 * 24 * 60 * 60;
/// Seconds before a deleted account may sign in again. Its warriors stay on the ladders, so without
/// this one person could fill them.
pub const AWAY: i64 = 30 * 24 * 60 * 60;

/// Sign-ins under way, in memory only.
pub struct Flows {
    state: Mutex<State>,
    github: Arc<Semaphore>,
}

#[derive(Default)]
struct State {
    flows: HashMap<String, Flow>,
    /// Sign-ins started in the last hour.
    starts: VecDeque<Start>,
    /// Starts in a row that GitHub refused or did not answer.
    refusals: u32,
    /// GitHub is not asked for new codes until then.
    rest_until: i64,
}

impl State {
    fn check_rest(&self, now: i64) -> Result<(), Error> {
        if now < self.rest_until {
            return Err(Error::github_unavailable());
        }
        Ok(())
    }

    fn refused(&mut self, now: i64) {
        // Of several under way at the same time, only the first counts.
        if now < self.rest_until {
            return;
        }
        self.refusals += 1;
        if let Some(doublings) = self.refusals.checked_sub(REFUSALS) {
            // Five doublings already pass the longest.
            self.rest_until = now + (SHORT_REST << doublings.min(5)).min(LONG_REST);
        }
    }
}

#[derive(Clone, PartialEq)]
struct Start {
    time: i64,
    address: IpAddr,
    /// Whether it counts for everybody, not just for the address.
    counts: bool,
}

/// A start that waits for GitHub's answer. Dropped without one, it no longer counts for everybody.
struct Waiting {
    app: Arc<App>,
    start: Start,
    answered: bool,
}

impl Waiting {
    fn answered(mut self) {
        self.answered = true;
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if !self.answered {
            let mut state = self.app.flows.lock();
            if let Some(start) = state.starts.iter_mut().rfind(|start| **start == self.start) {
                start.counts = false;
            }
        }
    }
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
    Pending {
        interval: i64,
    },
    Denied,
    Expired,
    NotAllowed,
    /// The account was deleted and may sign in again at this time.
    Deleted {
        until: i64,
    },
    Done {
        token: String,
        player: Player,
    },
}

#[derive(Serialize)]
pub struct Player {
    pub id: i64,
    pub name: String,
    /// Test accounts have none.
    #[serde(skip)]
    pub github_id: Option<i64>,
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
    fn admit(&self, address: IpAddr, now: i64) -> Result<Start, Error> {
        let mut state = self.lock();
        state.check_rest(now)?;
        while state
            .starts
            .front()
            .is_some_and(|start| start.time <= now - HOUR)
        {
            state.starts.pop_front();
        }
        state.flows.retain(|_, flow| flow.expires > now);
        let from_here = state
            .starts
            .iter()
            .filter(|start| start.address == address)
            .count();
        let counted = state.starts.iter().filter(|start| start.counts).count();
        if from_here >= STARTS_PER_ADDRESS || counted >= STARTS {
            return Err(Error::too_many(
                "There have been too many sign-ins. Try again in an hour.",
            ));
        }
        if state.starts.len() >= REMEMBERED
            && let Some(oldest) = state.starts.iter().position(|start| !start.counts)
        {
            state.starts.remove(oldest);
        }
        let start = Start {
            time: now,
            address,
            counts: true,
        };
        state.starts.push_back(start.clone());
        Ok(start)
    }
}

pub async fn start(app: Arc<App>, address: IpAddr) -> Result<Started, Error> {
    let waiting = Waiting {
        start: app.flows.admit(address, app.clock.millis())?,
        app: app.clone(),
        answered: false,
    };
    let permit = app
        .flows
        .github
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| Error::internal())?;
    tokio::task::spawn_blocking(move || {
        // GitHub may have begun its rest while this waited its turn.
        app.flows.lock().check_rest(app.clock.millis())?;
        let code = app.github.device_code().map_err(|why| {
            app.flows.lock().refused(app.clock.millis());
            Error::github(why)
        })?;
        app.flows.lock().refusals = 0;
        waiting.answered();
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
    if !may_sign_in(app, user.id) {
        return Ok(Status::NotAllowed);
    }
    tidy(tx, now)?;
    let key = keys::github_key(&app.settings.secret, user.id);
    let kept: Option<(bool, Option<i64>)> = tx
        .query_row(
            "SELECT blocked, deleted_at FROM players
             WHERE github_key = ?2 OR (github_id = ?1 AND blocked = 1)",
            params![user.id, key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match kept {
        Some((false, Some(deleted_at))) => {
            return Ok(Status::Deleted {
                until: deleted_at + AWAY,
            });
        }
        Some(_) => return Ok(Status::NotAllowed),
        None => {}
    }
    // Only the numeric id says who it is: logins can change hands.
    let name = shown_login(&user.login);
    let id = tx.query_row(
        "INSERT INTO players (github_id, name, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (github_id) DO UPDATE SET name = excluded.name
         RETURNING id",
        params![user.id, name, now],
        |row| row.get(0),
    )?;
    // Whoever had this login before has another by now. GitHub ignores case in logins.
    tx.execute(
        "UPDATE players SET name = 'renamed player'
         WHERE name = ?1 COLLATE NOCASE AND id <> ?2 AND github_id IS NOT NULL",
        params![name, id],
    )?;
    Ok(Status::Done {
        token: issue_token(tx, id, now)?,
        player: Player {
            id,
            name,
            github_id: Some(user.id),
        },
    })
}

fn may_sign_in(app: &App, github_id: i64) -> bool {
    match &app.settings.sign_in {
        SignIn::Open => true,
        SignIn::Limited(allowed) => allowed.contains(&github_id),
    }
}

/// House warriors belong to "Segfight", so nobody else is called just that.
fn shown_login(login: &str) -> String {
    if login.eq_ignore_ascii_case("Segfight") {
        "Segfight (GitHub)".into()
    } else {
        login.into()
    }
}

/// Makes a game token, of which only the hash stays here.
pub fn issue_token(tx: &Transaction, player: i64, now: i64) -> rusqlite::Result<String> {
    let token = keys::new_token();
    tx.execute(
        "INSERT INTO tokens (hash, player_id, used_at) VALUES (?1, ?2, ?3)",
        params![keys::token_hash(&token), player, now],
    )?;
    Ok(token)
}

/// Whom a game token belongs to. Notes that it was used, so this needs a transaction that writes.
pub fn player(tx: &Transaction, app: &App, hash: &[u8; 32], now: i64) -> Result<Player, Error> {
    let player = tx
        .prepare_cached(
            "SELECT p.id, p.name, p.github_id FROM tokens t JOIN players p ON p.id = t.player_id
             WHERE t.hash = ?1 AND t.used_at > ?2 AND p.blocked = 0 AND p.deleted_at IS NULL",
        )?
        .query_row(params![hash, now - UNUSED], |row| {
            Ok(Player {
                id: row.get(0)?,
                name: row.get(1)?,
                github_id: row.get(2)?,
            })
        })
        .optional()?
        .filter(|player| match player.github_id {
            Some(id) => may_sign_in(app, id),
            // A test account.
            None => app.settings.sign_in != SignIn::Open,
        })
        .ok_or_else(signed_out)?;
    tx.prepare_cached("UPDATE tokens SET used_at = ?2 WHERE hash = ?1 AND used_at <= ?2 - 3600")?
        .execute(params![hash, now])?;
    Ok(player)
}

/// How many tokens a player has besides this one.
pub fn others(tx: &Transaction, player: i64, hash: &[u8; 32], now: i64) -> rusqlite::Result<u32> {
    tx.query_row(
        "SELECT count(*) FROM tokens WHERE player_id = ?1 AND hash <> ?2 AND used_at > ?3",
        params![player, hash, now - UNUSED],
        |row| row.get(0),
    )
}

pub fn signed_out() -> Error {
    Error::new(
        axum::http::StatusCode::UNAUTHORIZED,
        "signed_out",
        "You are not signed in, or not any more. Sign in again.",
    )
}

/// Deletes an account. Its warriors stay, without a name. `key` recognises its GitHub account until
/// it may come back.
pub fn delete_account(
    tx: &Transaction,
    player: i64,
    key: Option<[u8; 32]>,
    now: i64,
) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM tokens WHERE player_id = ?1", [player])?;
    tx.execute(
        "UPDATE players SET github_id = NULL, name = '', deleted_at = ?2, github_key = ?3
         WHERE id = ?1",
        params![player, now, key],
    )?;
    Ok(())
}

/// Erases what has had its time: keys of deleted accounts that may come back, and unused tokens.
pub fn tidy(conn: &Connection, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE players SET github_key = NULL
         WHERE github_key IS NOT NULL AND blocked = 0 AND deleted_at <= ?1",
        [now - AWAY],
    )?;
    conn.execute("DELETE FROM tokens WHERE used_at <= ?1", [now - UNUSED])?;
    Ok(())
}
