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

use tokio::net::TcpListener;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use clock::Clock;
use db::Db;
use github::GitHub;
use settings::{Settings, SignIn};
use sign_in::Flows;
use submit::Failures;

/// How long requests under way may take to end when the server stops.
const LAST_REQUESTS: Duration = Duration::from_secs(5);

/// What every request can use.
struct App {
    db: Db,
    clock: Clock,
    settings: Settings,
    github: GitHub,
    flows: Flows,
    failures: Failures,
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

impl Server {
    pub fn start(settings: Settings, clock: Clock) -> Result<Server, String> {
        let mut conn = db::open(&settings.db, true)?;
        let sign_in = if settings.sign_in == SignIn::Open {
            "open"
        } else {
            "limited"
        };
        db::set_meta(&conn, "sign_in", sign_in)
            .and_then(|()| seasons::start(&mut conn, clock.now()))
            .map_err(|error| format!("cannot prepare the database: {error}"))?;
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
        let scheduler = scheduler::Running::start(settings.db.clone(), clock.clone())
            .map_err(|error| format!("cannot start the scheduler: {error}"))?;
        let app = Arc::new(App {
            db: Db::new(conn, clock.clone()),
            clock,
            github: GitHub::new(settings.github_url.clone(), settings.github_api_url.clone()),
            flows: Flows::new(),
            failures: Failures::default(),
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
