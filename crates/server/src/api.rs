//! The HTTP endpoints.

use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection, QueryRejection};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::Transaction;
use segfight_core::Record;
use segfight_core::film::Film;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::App;
use crate::error::Error;
use crate::keys;
use crate::page;
use crate::seasons::{self, Season};
use crate::sign_in::{self, Player, Started, Status};
use crate::submit::{self, Entered, Submission};
use crate::views::{self, Ladders, MatchInfo, OwnWarrior, Standing, WarriorInfo};

/// Room for the longest source with every line break and tab escaped, and then some.
const MAX_BODY: usize = 128 * 1024;
/// Longer than GitHub may take for the three requests at the end of a sign-in.
const REQUEST_TIME: Duration = Duration::from_secs(20);
const PUBLIC: HeaderValue = HeaderValue::from_static("public, max-age=5");
const KEPT: HeaderValue = HeaderValue::from_static("public, max-age=3600");
const PRIVATE: HeaderValue = HeaderValue::from_static("no-store");

type Shared = State<Arc<App>>;
type Answer<T> = Result<Json<T>, Error>;

pub fn router(app: Arc<App>) -> Router {
    let public = Router::new()
        .route("/", get(front_page))
        .route("/ladder", get(weekly_page))
        .route("/ladder/{ladder}", get(ladder_page))
        .route(
            "/style.css",
            get(|| async { file("text/css; charset=utf-8", page::STYLE.as_bytes()) }),
        )
        .route(
            "/city.js",
            get(|| async { file("text/javascript; charset=utf-8", page::SCRIPT.as_bytes()) }),
        )
        .route(
            "/anybody.woff2",
            get(|| async { file("font/woff2", page::LETTERING) }),
        )
        .route(
            "/martian-mono.woff2",
            get(|| async { file("font/woff2", page::MONO) }),
        )
        .route(
            "/city.jpg",
            get(|| async { file("image/jpeg", page::STILL) }),
        )
        .route(
            "/card.jpg",
            get(|| async { file("image/jpeg", page::CARD) }),
        )
        .route("/opening", get(|| async { Json(&*page::OPENING) }))
        .route("/opening/film", get(opening_film))
        .route("/v1/ladders", get(ladders))
        .route("/v1/seasons/{id}/standings", get(standings))
        .route("/v1/warriors/{id}", get(warrior))
        .route("/v1/warriors/{id}/matches", get(matches))
        .route("/v1/matches/{id}", get(record))
        .route("/v1/matches/{id}/film", get(film))
        .layer(middleware::from_fn(cache));
    Router::new()
        .merge(public)
        .route("/healthz", get(health))
        .route("/v1/sign-in", post(start_sign_in))
        .route("/v1/sign-in/{flow}", post(poll_sign_in))
        .route("/v1/sign-out", post(sign_out))
        .route("/v1/sign-out/all", post(sign_out_all))
        .route("/v1/me", get(me))
        .route("/v1/me", delete(delete_me))
        .route("/v1/warriors", post(submit))
        .fallback(|| async { Error::not_found("There is nothing at this address.") })
        .method_not_allowed_fallback(|| async {
            Error::new(
                StatusCode::METHOD_NOT_ALLOWED,
                "method_not_allowed",
                "This address does not take that kind of request.",
            )
        })
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn(guard))
        .with_state(app)
}

/// Lets good answers to public reads be reused for a few seconds, unless they say otherwise.
async fn cache(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.status().is_success() {
        response
            .headers_mut()
            .entry(header::CACHE_CONTROL)
            .or_insert(PUBLIC);
    }
    response
}

/// What holds for every request.
async fn guard(request: Request, next: Next) -> Response {
    let mut response = match tokio::time::timeout(REQUEST_TIME, next.run(request)).await {
        Ok(response) => response,
        Err(_) => Error::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "too_slow",
            "That took too long. Try again in a moment.",
        )
        .into_response(),
    };
    let headers = response.headers_mut();
    headers.entry(header::CACHE_CONTROL).or_insert(PRIVATE);
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// Runs work that blocks, such as anything with the database.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Error::internal())?
}

async fn read<T: Send + 'static>(
    app: Arc<App>,
    work: impl FnOnce(&Transaction) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    blocking(move || app.db.read(|tx, _| work(tx))).await
}

async fn health(State(app): Shared) -> Answer<serde_json::Value> {
    read(app, |tx| Ok(tx.query_row("SELECT 1", [], |_| Ok(()))?)).await?;
    Ok(Json(serde_json::json!({ "status": "ok" })))
}

/// The fight a link to the front page leads to.
#[derive(Deserialize)]
struct Watching {
    watch: Option<String>,
}

async fn front_page(
    State(app): Shared,
    query: Result<Query<Watching>, QueryRejection>,
) -> Result<Response, Error> {
    // An address that makes no sense still leads to the front page.
    let watch = query.ok().and_then(|Query(asked)| asked.watch);
    let page = read(app, move |tx| Ok(page::front(tx, watch.as_deref())?)).await?;
    Ok(website(page))
}

async fn weekly_page(app: Shared) -> Result<Response, Error> {
    ladder_page(app, Path(String::from("weekly"))).await
}

async fn ladder_page(State(app): Shared, Path(ladder): Path<String>) -> Result<Response, Error> {
    let html = read(app, move |tx| Ok(page::ladder(tx, &ladder)?)).await?;
    let html = html.ok_or_else(|| Error::not_found("There is no such ladder."))?;
    Ok(website(html))
}

fn website(html: String) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; font-src 'self'; \
             img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'none'",
        ),
        (header::REFERRER_POLICY, "same-origin"),
    ];
    (headers, html).into_response()
}

/// A file of the website. The page asks for a new address when one that matters has changed.
fn file(kind: &'static str, body: &'static [u8]) -> impl IntoResponse {
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(kind)),
        (header::CACHE_CONTROL, KEPT),
    ];
    (headers, body)
}

async fn opening_film() -> Result<Response, Error> {
    let film = blocking(|| Ok(&*page::OPENING_FILM)).await?;
    Ok(([(header::CACHE_CONTROL, KEPT)], Json(film)).into_response())
}

async fn ladders(State(app): Shared) -> Answer<Ladders> {
    Ok(Json(read(app, |tx| Ok(views::ladders(tx)?)).await?))
}

#[derive(Deserialize)]
struct Part {
    limit: Option<u32>,
    #[serde(default)]
    offset: u32,
}

impl Part {
    fn limit(&self, usual: u32) -> u32 {
        self.limit.unwrap_or(usual).clamp(1, 100)
    }
}

fn part(query: Result<Query<Part>, QueryRejection>) -> Result<Part, Error> {
    query
        .map(|Query(part)| part)
        .map_err(|_| Error::bad_request("The limit and offset must be whole numbers."))
}

#[derive(Serialize)]
struct Standings {
    season: String,
    r#final: bool,
    total: u32,
    offset: u32,
    standings: Vec<Standing>,
}

async fn standings(
    State(app): Shared,
    Path(name): Path<String>,
    query: Result<Query<Part>, QueryRejection>,
) -> Answer<Standings> {
    let part = part(query)?;
    let answer = read(app, move |tx| {
        let season: Season = seasons::find(tx, &name)?
            .ok_or_else(|| Error::not_found("There is no such season."))?;
        Ok(Standings {
            r#final: season.frozen,
            total: views::count(tx, &season)?,
            offset: part.offset,
            standings: views::standings(tx, &season, part.limit(50), part.offset)?,
            season: season.name,
        })
    });
    Ok(Json(answer.await?))
}

fn no_warrior() -> Error {
    Error::not_found("There is no such warrior.")
}

async fn warrior(State(app): Shared, id: Result<Path<i64>, PathRejection>) -> Answer<WarriorInfo> {
    let Path(id) = id.map_err(|_| no_warrior())?;
    read(app, move |tx| {
        views::warrior(tx, id)?.ok_or_else(no_warrior)
    })
    .await
    .map(Json)
}

#[derive(Serialize)]
struct Matches {
    matches: Vec<MatchInfo>,
}

async fn matches(
    State(app): Shared,
    id: Result<Path<i64>, PathRejection>,
    query: Result<Query<Part>, QueryRejection>,
) -> Answer<Matches> {
    let Path(id) = id.map_err(|_| no_warrior())?;
    let part = part(query)?;
    let matches = read(app, move |tx| {
        let visible = tx
            .prepare_cached("SELECT 1 FROM warriors WHERE id = ?1 AND hidden = 0")?
            .exists([id])?;
        if !visible {
            return Err(no_warrior());
        }
        Ok(views::matches(tx, id, part.limit(20), part.offset)?)
    });
    Ok(Json(Matches {
        matches: matches.await?,
    }))
}

async fn record(State(app): Shared, id: Result<Path<i64>, PathRejection>) -> Answer<Record> {
    let missing = || Error::not_found("There is no such match, or it is no longer kept.");
    let Path(id) = id.map_err(|_| missing())?;
    read(app, move |tx| views::record(tx, id)?.ok_or_else(missing))
        .await
        .map(Json)
}

/// A match ready to be watched, for the website. It never changes, so it may be kept.
async fn film(State(app): Shared, id: Result<Path<i64>, PathRejection>) -> Result<Response, Error> {
    let Json(record) = record(State(app), id).await?;
    let film = blocking(move || Film::of(&record).map_err(|_| Error::internal())).await?;
    Ok(([(header::CACHE_CONTROL, KEPT)], Json(film)).into_response())
}

/// Where a request comes from, as far as limits are concerned.
fn client(app: &App, headers: &HeaderMap, socket: SocketAddr) -> IpAddr {
    let told = headers
        .get("fly-client-ip")
        .filter(|_| app.settings.behind_fly);
    let address = told
        .and_then(|value| value.to_str().ok()?.parse::<IpAddr>().ok())
        .unwrap_or(socket.ip());
    match address.to_canonical() {
        // One customer can have all addresses that share the first 48 bits.
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() >> 80 << 80).into(),
        v4 => v4,
    }
}

/// Refuses requests a web page makes, since visitors would use up the sign-ins without knowing.
/// Browsers always send one of these headers with a POST; the plugin sends neither.
fn refuse_browsers(headers: &HeaderMap) -> Result<(), Error> {
    let site = headers.get("sec-fetch-site");
    if headers.contains_key(header::ORIGIN) || site.is_some_and(|site| site != "none") {
        return Err(Error::new(
            StatusCode::FORBIDDEN,
            "not_from_browsers",
            "Sign in from the Segfight plugin, not from a web page.",
        ));
    }
    Ok(())
}

async fn start_sign_in(
    State(app): Shared,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Answer<Started> {
    refuse_browsers(&headers)?;
    let address = client(&app, &headers, socket);
    sign_in::start(app, address).await.map(Json)
}

async fn poll_sign_in(
    State(app): Shared,
    Path(flow): Path<String>,
    headers: HeaderMap,
) -> Answer<Status> {
    refuse_browsers(&headers)?;
    sign_in::poll(app, flow).await.map(Json)
}

/// The hash of the game token a request carries.
fn token(headers: &HeaderMap) -> Result<[u8; 32], Error> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(keys::token_hash)
        .ok_or_else(sign_in::signed_out)
}

/// Reads a JSON body.
fn body<T: DeserializeOwned>(bytes: Result<Bytes, BytesRejection>) -> Result<T, Error> {
    let bytes = bytes.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            submit::too_large()
        } else {
            Error::bad_request("The request broke off.")
        }
    })?;
    serde_json::from_slice(&bytes).map_err(|error| {
        Error::bad_request(format!("The request is not what it should be: {error}."))
    })
}

#[derive(Serialize)]
struct Nothing {}

async fn sign_out(State(app): Shared, headers: HeaderMap) -> Answer<Nothing> {
    let token = token(&headers)?;
    blocking(move || {
        app.db.write(|tx, now| {
            sign_in::player(tx, &app, &token, now)?;
            tx.execute("DELETE FROM tokens WHERE hash = ?1", [token])?;
            Ok(Json(Nothing {}))
        })
    })
    .await
}

async fn sign_out_all(State(app): Shared, headers: HeaderMap) -> Answer<Nothing> {
    let token = token(&headers)?;
    blocking(move || {
        app.db.write(|tx, now| {
            let player = sign_in::player(tx, &app, &token, now)?;
            tx.execute("DELETE FROM tokens WHERE player_id = ?1", [player.id])?;
            Ok(Json(Nothing {}))
        })
    })
    .await
}

#[derive(Serialize)]
struct Me {
    player: Player,
    /// Other tokens of the player that still work.
    other_sign_ins: u32,
    warriors: Vec<OwnWarrior>,
}

async fn me(State(app): Shared, headers: HeaderMap) -> Answer<Me> {
    let token = token(&headers)?;
    blocking(move || {
        app.db.write(|tx, now| {
            let player = sign_in::player(tx, &app, &token, now)?;
            let warriors = views::own_warriors(tx, player.id)?;
            Ok(Json(Me {
                other_sign_ins: sign_in::others(tx, player.id, &token, now)?,
                player,
                warriors,
            }))
        })
    })
    .await
}

#[derive(Deserialize)]
struct Confirmation {
    confirm: String,
}

#[derive(Serialize)]
struct Deleted {
    /// When the GitHub account may sign in again. Test accounts have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    until: Option<i64>,
}

async fn delete_me(
    State(app): Shared,
    headers: HeaderMap,
    bytes: Result<Bytes, BytesRejection>,
) -> Answer<Deleted> {
    let token = token(&headers)?;
    let confirmed = body::<Confirmation>(bytes).is_ok_and(|body| body.confirm == "delete");
    blocking(move || {
        app.db.write(|tx, now| {
            let player = sign_in::player(tx, &app, &token, now)?;
            if !confirmed {
                return Err(Error::bad_request(
                    "To delete the account, send \"confirm\": \"delete\".",
                ));
            }
            let secret = &app.settings.secret;
            let key = player.github_id.map(|id| keys::github_key(secret, id));
            sign_in::delete_account(tx, player.id, key, now)?;
            Ok(Json(Deleted {
                until: key.map(|_| now + sign_in::AWAY),
            }))
        })
    })
    .await
}

async fn submit(
    State(app): Shared,
    headers: HeaderMap,
    bytes: Result<Bytes, BytesRejection>,
) -> Result<(StatusCode, Json<Entered>), Error> {
    let token = token(&headers)?;
    let wanted: Submission = body(bytes)?;
    let turn = app
        .assembling
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| Error::internal())?;
    let entered = blocking(move || {
        let entered = submit::submit(&app, token, wanted);
        drop(turn);
        entered
    });
    let entered = entered.await?;
    Ok((StatusCode::CREATED, Json(entered)))
}
