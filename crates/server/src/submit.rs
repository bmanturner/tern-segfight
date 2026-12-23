//! Entering a warrior.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::StatusCode;
use rusqlite::{OptionalExtension, Transaction, params};
use segfight_core::{Problem, assemble};
use serde::{Deserialize, Serialize};

use crate::App;
use crate::error::Error;
use crate::names;
use crate::seasons::{self, Season};
use crate::sign_in;
use crate::table;
use crate::views;

/// The longest source the ladder takes, in bytes. Sources are kept for good, so this is less than
/// the assembler would read.
const MAX_SOURCE: usize = 16 * 1024;
const HOUR: i64 = 60 * 60;
/// Warriors a player may enter in an hour, and tries that may fail.
const ENTRIES: u32 = 10;
const FAILURES: usize = 60;

#[derive(Deserialize)]
pub struct Submission {
    ladder: String,
    /// The season the player thinks is running.
    season: Option<String>,
    name: String,
    source: String,
    license: Option<String>,
}

#[derive(Serialize)]
pub struct Entered {
    id: i64,
    name: String,
    ladder: String,
    season: String,
    submitted_at: i64,
    /// The warrior it takes the place of.
    #[serde(skip_serializing_if = "Option::is_none")]
    replaces: Option<i64>,
}

/// Who sent sources that did not assemble, and when, in the last hour.
#[derive(Default)]
pub struct Failures(Mutex<VecDeque<(i64, i64)>>);

impl Failures {
    fn check(&self, player: i64, now: i64) -> Result<(), Error> {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        while list.front().is_some_and(|&(time, _)| time <= now - HOUR) {
            list.pop_front();
        }
        if list.iter().filter(|failure| failure.1 == player).count() < FAILURES {
            Ok(())
        } else {
            Err(Error::too_many(
                "Too many of your warriors did not assemble. Try again in an hour.",
            ))
        }
    }

    fn note(&self, player: i64, now: i64) {
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        list.push_back((now, player));
    }
}

pub fn submit(app: &Arc<App>, token: [u8; 32], wanted: Submission) -> Result<Entered, Error> {
    let (player, season) = app.db.write(|tx, now| {
        let entry = may_enter(tx, app, &token, &wanted, now)?;
        app.failures.check(entry.0, now)?;
        Ok::<_, Error>(entry)
    })?;
    if wanted.license.as_deref() != Some("MIT") {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "license_required",
            "Submitting publishes the source to everyone under the MIT licence. \
             To agree, send \"license\": \"MIT\" with the warrior.",
        ));
    }
    let name = names::check(&wanted.name)
        .map_err(|why| Error::new(StatusCode::BAD_REQUEST, "bad_name", why))?;
    if wanted.source.len() > MAX_SOURCE {
        return Err(too_large());
    }
    let assembled = match names::unseen_in_source(&wanted.source) {
        Some((line, c)) => Err(vec![Problem {
            line,
            message: format!("the invisible character U+{:04X} is not allowed", c as u32),
        }]),
        None => assemble(&wanted.source, &season.rules),
    };
    let warrior = assembled.map_err(|problems| {
        app.failures.note(player, app.clock.now());
        Error {
            problems,
            ..Error::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "does_not_assemble",
                format!(
                    "This warrior does not assemble under the {} rules.",
                    season.rules.name
                ),
            )
        }
    })?;
    app.db.write(|tx, now| {
        // Anything can have happened since: a sign-out, a block, the end of the week.
        let (player, current) = may_enter(tx, app, &token, &wanted, now)?;
        if current.id != season.id {
            return Err(week_over(&season.name, tx)?);
        }
        let replaces: Option<i64> = tx
            .query_row(
                "SELECT id FROM warriors WHERE season_id = ?1 AND player_id = ?2 AND active = 1",
                [season.id, player],
                |row| row.get(0),
            )
            .optional()?;
        tx.execute("UPDATE warriors SET active = 0 WHERE id = ?1", [replaces])?;
        let others = views::count(tx, &season)?;
        tx.execute(
            "INSERT INTO warriors (season_id, player_id, submitted_at, name, strategy, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                season.id,
                player,
                now,
                name,
                warrior.strategy,
                wanted.source
            ],
        )?;
        let id = tx.last_insert_rowid();
        // The scheduler takes over from here.
        tx.execute(
            "INSERT INTO ratings (warrior_id, rating, wins, losses, ties, to_play)
             VALUES (?1, 1500, 0, 0, 0, ?2)",
            params![id, table::ahead(&season.rules, others as usize)],
        )?;
        Ok(Entered {
            id,
            name: name.to_string(),
            ladder: season.ladder.clone(),
            season: season.name.clone(),
            submitted_at: now,
            replaces,
        })
    })
}

pub fn too_large() -> Error {
    Error::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_large",
        format!("The source may have at most {} KB.", MAX_SOURCE / 1024),
    )
}

/// The player and the season the warrior would enter, if it may.
fn may_enter(
    tx: &Transaction,
    app: &App,
    token: &[u8; 32],
    wanted: &Submission,
    now: i64,
) -> Result<(i64, Season), Error> {
    let player = sign_in::player(tx, app, token, now)?.id;
    if !["classic", "experimental", "weekly"].contains(&&*wanted.ladder) {
        return Err(Error::bad_request(
            "The ladder must be classic, experimental or weekly.",
        ));
    }
    let current = seasons::find(tx, &wanted.ladder)?.ok_or_else(Error::internal)?;
    if let Some(name) = &wanted.season
        && *name != current.name
    {
        return Err(match seasons::find(tx, name)? {
            Some(old) if old.ladder == wanted.ladder && old.name == *name => {
                week_over(&old.name, tx)?
            }
            _ => Error::bad_request("The ladder has no such season."),
        });
    }
    // The clock can strike between the check for a due change and now.
    if current.ends_at.is_some_and(|end| end <= now) {
        return Err(week_over(&current.name, tx)?);
    }
    let entries: u32 = tx
        .prepare_cached("SELECT count(*) FROM warriors WHERE player_id = ?1 AND submitted_at > ?2")?
        .query_row([player, now - HOUR], |row| row.get(0))?;
    if entries >= ENTRIES {
        return Err(Error::too_many(format!(
            "You have entered {ENTRIES} warriors within an hour, which is the limit. \
             Try again later."
        )));
    }
    Ok((player, current))
}

fn week_over(name: &str, tx: &Transaction) -> Result<Error, Error> {
    let current = seasons::find(tx, "weekly")?.ok_or_else(Error::internal)?;
    let next = if current.name == name {
        "The next one is about to begin".to_string()
    } else {
        format!(
            "Now it is {} with the rules \"{}\"",
            current.name, current.rules.name
        )
    };
    Ok(Error::new(
        StatusCode::CONFLICT,
        "season_over",
        format!("{name} has ended and takes no more warriors. {next}."),
    ))
}
