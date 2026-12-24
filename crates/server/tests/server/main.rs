//! Drives the real server over HTTP, with a fake GitHub and a clock that the tests move.

mod admin;
mod github;
mod migrations;
mod play;
mod sign_in;
mod submit;
mod weeks;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags};
use segfight_server::Server;
use segfight_server::admin::Place;
use segfight_server::clock::Clock;
use segfight_server::settings::{Settings, SignIn};
use serde_json::{Value, json};
use tempfile::TempDir;

use github::GitHub;

const SECRET: &str = "a secret that is long enough for a test";
pub const DAY: i64 = 24 * 60 * 60;
/// Wednesday 2026-12-23 12:00 UTC.
pub const WEDNESDAY: i64 = 1_798_027_200;
pub const MONDAY: i64 = 1_798_416_000;

/// House warriors whose matches are short: two that stop by themselves after a while, and one that
/// does not.
const HOUSE: &[&str] = &[
    ";name Walker\nmov 0, 1",
    ";name Candle\ndjn 0, #200\ndat 0, 0",
    ";name Match\ndjn 0, #20\ndat 0, 0",
];

/// Loses to anything that lives longer than a turn.
pub const DUD: &str = "dat 0, 0";
/// Never dies by itself and harms nobody.
pub const LOOP: &str = ";strategy Waits.\njmp 0";

pub struct World {
    dir: TempDir,
    pub github: GitHub,
    pub clock: Clock,
    pub settings: Settings,
    server: Option<Server>,
    addresses: AtomicU32,
}

/// A server with sign-in limited to GitHub users 1 to 9.
pub fn world() -> World {
    world_at(WEDNESDAY)
}

pub fn world_at(now: i64) -> World {
    let dir = TempDir::new().unwrap();
    let github = GitHub::start();
    let settings = Settings {
        db: dir.path().join("segfight.db"),
        listen: "127.0.0.1:0".parse().unwrap(),
        secret: SECRET.into(),
        github_url: github.url.clone(),
        github_api_url: github.url.clone(),
        sign_in: SignIn::Limited((1..10).collect()),
        behind_fly: true,
        house: HOUSE,
    };
    let mut world = World {
        dir,
        github,
        clock: Clock::set_to(now),
        settings,
        server: None,
        addresses: AtomicU32::new(1),
    };
    world.start();
    world
}

impl World {
    pub fn start(&mut self) {
        assert!(self.server.is_none());
        self.server = Some(Server::start(self.settings.clone(), self.clock.clone()).unwrap());
    }

    pub fn stop(&mut self) {
        self.server.take().unwrap().stop();
    }

    pub fn restart(&mut self) {
        self.stop();
        self.start();
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn address(&self) -> SocketAddr {
        self.server.as_ref().unwrap().address
    }

    /// Sends a request. `from` is the address Fly would report.
    pub fn send(&self, method: &str, path: &str, token: &str, from: &str, body: &str) -> Reply {
        let bearer = format!("Bearer {token}");
        let mut headers = Vec::new();
        if !token.is_empty() {
            headers.push(("Authorization", &*bearer));
        }
        if !from.is_empty() {
            headers.push(("Fly-Client-IP", from));
        }
        self.send_with(method, path, &headers, body)
    }

    pub fn send_with(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Reply {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("http://{}{path}", self.address()));
        for &(name, value) in headers {
            request = request.header(name, value);
        }
        let request = request.body(body.to_string()).unwrap();
        let mut answer = agent
            .configure_request(request)
            .allow_non_standard_methods(true)
            .build();
        *answer.version_mut() = ureq::http::Version::HTTP_11;
        let mut answer = agent.run(answer).unwrap();
        let headers = answer.headers().clone();
        let body = answer.body_mut().read_to_vec().unwrap();
        let text = String::from_utf8_lossy(&body).into_owned();
        let is_json = headers["content-type"] == "application/json";
        let json = if is_json {
            serde_json::from_str(&text).unwrap()
        } else {
            Value::Null
        };
        assert!(!is_json || !has_null(&json), "{path} contains null: {text}");
        Reply {
            status: answer.status().as_u16(),
            json,
            text,
            headers,
        }
    }

    pub fn get(&self, path: &str) -> Reply {
        self.send("GET", path, "", "", "")
    }

    /// A public read that must work.
    pub fn read(&self, path: &str) -> Value {
        let reply = self.get(path);
        assert_eq!(reply.status, 200, "{path}: {}", reply.text);
        assert_eq!(
            reply.headers["cache-control"], "public, max-age=5",
            "{path}"
        );
        reply.json
    }

    pub fn post(&self, path: &str, token: &str, body: Value) -> Reply {
        self.send("POST", path, token, "", &body.to_string())
    }

    pub fn me(&self, token: &str) -> Reply {
        self.send("GET", "/v1/me", token, "", "")
    }

    /// Starts a sign-in from an address of its own and returns the flow.
    pub fn start_sign_in(&self) -> String {
        let n = self.addresses.fetch_add(1, Ordering::Relaxed);
        let from = format!("10.0.{}.{}", n / 256, n % 256);
        let reply = self.send("POST", "/v1/sign-in", "", &from, "");
        assert_eq!(reply.status, 200, "{}", reply.text);
        reply.json["flow"].as_str().unwrap().into()
    }

    pub fn poll(&self, flow: &str) -> Reply {
        self.send("POST", &format!("/v1/sign-in/{flow}"), "", "", "")
    }

    /// A whole sign-in, up to its last answer.
    pub fn sign_in(&self, id: i64, login: &str) -> Value {
        let flow = self.start_sign_in();
        self.github.grant(id, login);
        self.clock.advance(5);
        let reply = self.poll(&flow);
        assert_eq!(reply.status, 200, "{}", reply.text);
        reply.json
    }

    /// The token of somebody who signs in.
    pub fn token(&self, id: i64, login: &str) -> String {
        self.sign_in(id, login)["token"].as_str().unwrap().into()
    }

    pub fn test_account(&self, name: &str) -> String {
        self.admin(&["test-account", name]).unwrap().trim().into()
    }

    pub fn submit(&self, token: &str, ladder: &str, name: &str, source: &str) -> Reply {
        let body = json!({"ladder": ladder, "name": name, "source": source, "license": "MIT"});
        self.post("/v1/warriors", token, body)
    }

    /// Submits something that must be accepted and returns its id.
    pub fn enter(&self, token: &str, ladder: &str, name: &str, source: &str) -> i64 {
        let reply = self.submit(token, ladder, name, source);
        assert_eq!(reply.status, 201, "{}", reply.text);
        reply.json["id"].as_i64().unwrap()
    }

    pub fn standings(&self, season: &str) -> Vec<Value> {
        let page = self.read(&format!("/v1/seasons/{season}/standings?limit=100"));
        page["standings"].as_array().unwrap().clone()
    }

    /// Waits until a season has nothing left to play, and returns the standings.
    pub fn played(&self, season: &str) -> Vec<Value> {
        wait_for(|| {
            let standings = self.standings(season);
            standings
                .iter()
                .all(|row| row["to_play"] == 0)
                .then_some(standings)
        })
    }

    /// Runs an admin command beside the server, with a connection of its own.
    pub fn admin(&self, args: &[&str]) -> Result<String, String> {
        self.admin_with(args, SignIn::Limited(Vec::new()), SECRET)
    }

    pub fn admin_with(
        &self,
        args: &[&str],
        sign_in: SignIn,
        secret: &str,
    ) -> Result<String, String> {
        let place = Place {
            db: Ok(self.settings.db.clone()),
            secret: Ok(secret.into()),
            sign_in: Ok(sign_in),
            house: HOUSE,
        };
        let mut out = Vec::new();
        segfight_server::admin::run(args, &place, &self.clock, &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    /// Looks into the database, behind the server's back.
    pub fn sql<T: rusqlite::types::FromSql>(&self, query: &str) -> T {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        let conn = Connection::open_with_flags(&self.settings.db, flags).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        conn.query_row(query, [], |row| row.get(0)).unwrap()
    }

    /// The public id of the player with this name.
    pub fn player_id(&self, name: &str) -> String {
        let id: i64 = self.sql(&format!("SELECT id FROM players WHERE name = '{name}'"));
        id.to_string()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(server) = self.server.take() {
            server.stop();
        }
    }
}

pub struct Reply {
    pub status: u16,
    pub json: Value,
    pub text: String,
    pub headers: ureq::http::HeaderMap,
}

impl Reply {
    /// Checks that this is an error a player can be shown.
    pub fn fails(&self, status: u16, code: &str) {
        assert_eq!(self.status, status, "{}", self.text);
        assert_eq!(self.json["error"]["code"], code, "{}", self.text);
        assert!(
            self.json["error"]["message"]
                .as_str()
                .unwrap()
                .ends_with('.'),
            "{}",
            self.text
        );
        assert_eq!(self.headers["cache-control"], "no-store");
    }
}

fn has_null(json: &Value) -> bool {
    match json {
        Value::Null => true,
        Value::Array(list) => list.iter().any(has_null),
        Value::Object(map) => map.values().any(has_null),
        _ => false,
    }
}

/// Waits for something the scheduler does in its own time.
pub fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(
            begun.elapsed() < Duration::from_secs(60),
            "it never happened"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// The row of one warrior.
pub fn row(standings: &[Value], id: i64) -> &Value {
    standings
        .iter()
        .find(|row| row["warrior"] == id)
        .expect("the warrior is in the standings")
}

pub fn is_listed(standings: &[Value], id: i64) -> bool {
    standings.iter().any(|row| row["warrior"] == id)
}
