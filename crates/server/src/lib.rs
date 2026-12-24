//! The online ladder: sign-in, submissions, matches and standings, in one process with one SQLite
//! file.

pub mod admin;
mod api;
pub mod clock;
mod db;
mod error;
mod github;
mod house;
mod keys;
mod migrations;
mod names;
mod page;
mod rating;
mod scheduler;
mod seasons;
pub mod settings;
mod sign_in;
mod submit;
mod table;
mod views;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::Connection;
use tokio::net::TcpListener;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::JoinHandle;

use clock::Clock;
use db::Db;
use github::GitHub;
use settings::{Settings, SignIn};
use sign_in::Flows;
use submit::Failures;

/// How long requests under way may take to end when the server stops.
const LAST_REQUESTS: Duration = Duration::from_secs(5);

/// Submissions handled at one time. A hostile source can cost the assembler many megabytes.
const ASSEMBLING: usize = 2;

/// What every request can use.
struct App {
    db: Db,
    clock: Clock,
    settings: Settings,
    github: GitHub,
    flows: Flows,
    failures: Failures,
    /// Lets a few submissions assemble at a time; the others wait without holding a thread.
    assembling: Arc<Semaphore>,
}

/// A running server.
pub struct Server {
    /// Where it listens.
    pub address: SocketAddr,
    runtime: Runtime,
    requests: JoinHandle<std::io::Result<()>>,
    stop: oneshot::Sender<()>,
    scheduler: scheduler::Running,
}

/// Brings the database in line with the settings and the time.
fn prepare(conn: &mut Connection, settings: &Settings, now: i64) -> Result<(), String> {
    let broken = |error| format!("cannot prepare the database: {error}");
    if db::get_meta(conn, "secret").map_err(broken)?.is_none() {
        db::set_meta(conn, "secret", &keys::fingerprint(&settings.secret)).map_err(broken)?;
    }
    db::check_secret(conn, &settings.secret)?;
    let open = settings.sign_in == SignIn::Open;
    db::set_meta(conn, "sign_in", if open { "open" } else { "limited" }).map_err(broken)?;
    if open {
        conn.execute(
            "UPDATE warriors SET active = 0
             WHERE active = 1 AND player_id IN (SELECT id FROM players WHERE test = 1)
                 AND season_id IN (SELECT id FROM seasons WHERE frozen_at IS NULL)",
            [],
        )
        .map_err(broken)?;
    }
    seasons::start(conn, settings.house, now).map_err(broken)
}

impl Server {
    pub fn start(settings: Settings, clock: Clock) -> Result<Server, String> {
        let mut conn = db::open_or_create(&settings.db, clock.now())?;
        prepare(&mut conn, &settings, clock.now())?;
        let runtime = Builder::new_multi_thread()
            .max_blocking_threads(32)
            .enable_all()
            .build()
            .map_err(|error| format!("cannot start: {error}"))?;
        let cannot_listen = |error| format!("cannot listen on {}: {error}", settings.listen);
        let listener = runtime
            .block_on(TcpListener::bind(settings.listen))
            .map_err(cannot_listen)?;
        let address = listener.local_addr().map_err(cannot_listen)?;
        let scheduler =
            scheduler::Running::start(settings.db.clone(), clock.clone(), settings.house)
                .map_err(|error| format!("cannot start the scheduler: {error}"))?;
        let app = Arc::new(App {
            db: Db::new(conn, clock.clone(), settings.house),
            clock,
            github: GitHub::new(settings.github_url.clone(), settings.github_api_url.clone()),
            flows: Flows::new(),
            failures: Failures::default(),
            assembling: Arc::new(Semaphore::new(ASSEMBLING)),
            settings,
        });
        let service = api::router(app).into_make_service_with_connect_info::<SocketAddr>();
        let (stop, stopped) = oneshot::channel();
        let requests = runtime.spawn(
            axum::serve(listener, service)
                .with_graceful_shutdown(async { drop(stopped.await) })
                .into_future(),
        );
        Ok(Server {
            address,
            runtime,
            requests,
            stop,
            scheduler,
        })
    }

    /// Runs until the process is told to stop, then stops cleanly.
    pub fn run(self) -> Result<(), String> {
        self.runtime
            .block_on(async {
                use tokio::signal::unix::{SignalKind, signal};
                let mut terminate = signal(SignalKind::terminate())?;
                let mut interrupt = signal(SignalKind::interrupt())?;
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = interrupt.recv() => {}
                }
                Ok(())
            })
            .map_err(|error: std::io::Error| format!("cannot wait for signals: {error}"))?;
        self.stop();
        Ok(())
    }

    /// Finishes the requests and the match under way and closes the database.
    pub fn stop(self) {
        let _ = self.stop.send(());
        let _ = self
            .runtime
            .block_on(async { tokio::time::timeout(LAST_REQUESTS, self.requests).await });
        self.scheduler.stop();
        // Dropping the last connection moves everything into the main database file.
        self.runtime.shutdown_timeout(LAST_REQUESTS);
    }
}
