//! A GitHub that does what a test tells it to.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// An answer to one request: status and body.
pub type Answer = (u16, String);

#[derive(Default)]
pub struct State {
    /// What to answer to requests for a device code, instead of a proper one.
    pub device_code: Option<Answer>,
    /// What to answer to polls, in turn. With none left, the player has not entered the code.
    pub polls: VecDeque<Answer>,
    /// What `/user` says to the bearer of each token.
    pub users: HashMap<String, Answer>,
    /// How long a poll takes.
    pub delay: Duration,
    pub polled: usize,
    asking: usize,
    /// The most polls there were at one time.
    pub at_once: usize,
    /// Requests for a device code.
    pub codes: usize,
}

pub struct GitHub {
    pub url: String,
    pub state: Arc<Mutex<State>>,
}

impl GitHub {
    pub fn start() -> GitHub {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let github = GitHub {
            url: url.clone(),
            state: state.clone(),
        };
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (state, url) = (state.clone(), url.clone());
                thread::spawn(move || serve(stream.unwrap(), &state, &url));
            }
        });
        github
    }

    /// The next poll finds that this person has agreed.
    pub fn grant(&self, id: i64, login: &str) {
        let mut state = self.state.lock().unwrap();
        let token = format!("gho_{id}_{}", state.users.len());
        let user = format!(r#"{{"login":"{login}","id":{id},"name":null,"type":"User"}}"#);
        state.users.insert(token.clone(), (200, user));
        let grant = format!(r#"{{"access_token":"{token}","token_type":"bearer","scope":""}}"#);
        state.polls.push_back((200, grant));
    }

    /// The next poll gets this error.
    pub fn refuse(&self, error: &str) {
        self.say(
            200,
            &format!(r#"{{"error":"{error}","error_description":"Because."}}"#),
        );
    }

    /// The next poll gets exactly this.
    pub fn say(&self, status: u16, body: &str) {
        self.state
            .lock()
            .unwrap()
            .polls
            .push_back((status, body.into()));
    }

    pub fn polled(&self) -> usize {
        self.state.lock().unwrap().polled
    }
}

fn serve(stream: TcpStream, state: &Mutex<State>, url: &str) {
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let (mut length, mut bearer) = (0, String::new());
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).unwrap();
        let Some((name, value)) = header.trim().split_once(':') else {
            break;
        };
        match &*name.to_ascii_lowercase() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => bearer = value.trim().trim_start_matches("Bearer ").into(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let mut request = line.split(' ');
    let (status, answer) = match (request.next().unwrap(), request.next().unwrap()) {
        ("POST", "/login/device/code") => {
            // Nothing else, and above all no scopes.
            assert_eq!(body, "client_id=Ov23linv0w8Eofr0lKfq");
            let mut state = state.lock().unwrap();
            state.codes += 1;
            let code = state.codes;
            state.device_code.clone().unwrap_or_else(|| {
                let answer = format!(
                    r#"{{"device_code":"devicecode{code}","user_code":"WDJB-{code:04}",
                    "verification_uri":"{url}/login/device","expires_in":900,"interval":5}}"#
                );
                (200, answer)
            })
        }
        ("POST", "/login/oauth/access_token") => {
            assert!(body.contains("device_code=devicecode"));
            assert!(
                body.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code")
            );
            let (delay, answer) = {
                let mut state = state.lock().unwrap();
                state.polled += 1;
                state.asking += 1;
                state.at_once = state.at_once.max(state.asking);
                (state.delay, state.polls.pop_front())
            };
            thread::sleep(delay);
            state.lock().unwrap().asking -= 1;
            answer.unwrap_or((200, r#"{"error":"authorization_pending"}"#.into()))
        }
        ("GET", "/user") => state
            .lock()
            .unwrap()
            .users
            .get(&bearer)
            .cloned()
            .unwrap_or((401, "{}".into())),
        other => panic!("GitHub has no {other:?}"),
    };
    let _ = write!(
        &stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
}
