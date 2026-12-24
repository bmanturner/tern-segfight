//! Commands for whoever runs the server. They work on the database directly, also while the server
//! runs, which notices by itself.

use std::io::Write;
use std::path::{Path, PathBuf};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

use crate::clock::Clock;
use crate::db;
use crate::keys;
use crate::migrations;
use crate::names;
use crate::seasons;
use crate::settings::{House, SignIn, db_from_env, secret_from_env, sign_in_from_env};
use crate::sign_in::{delete_account, issue_token};
use crate::table::random;
use crate::views;

pub const USAGE: &str = "\
segfight-server serve
segfight-server admin test-account NAME          make a test account and print its token
segfight-server admin list players|warriors|seasons
segfight-server admin hide-name PLAYER_ID        show \"hidden name\" instead; undo with show-name
segfight-server admin hide-warrior WARRIOR_ID    take a warrior out of sight; undo with show-warrior
segfight-server admin block PLAYER_ID            keep a player out; undo with unblock
segfight-server admin delete-account PLAYER_ID --yes
segfight-server admin let-back PLAYER_ID         let a deleted player sign in before the 30 days end
segfight-server admin next-week                  end the current week now
segfight-server admin clear-test-data --yes      delete all players and start again at week 1
segfight-server admin backup PATH                copy the database, also while the server runs
segfight-server admin check-db PATH              examine a copy without changing it
segfight-server admin restore NUMBER --yes       go back to the copy from before that migration at the next start
";

type Outcome = Result<(), String>;

/// Where commands work. A setting that is missing or wrong matters only to commands that need it.
pub struct Place {
    pub db: Result<PathBuf, String>,
    pub secret: Result<String, String>,
    pub sign_in: Result<SignIn, String>,
    pub house: House,
}

impl Place {
    pub fn from_env() -> Place {
        Place {
            db: db_from_env(),
            secret: secret_from_env(),
            sign_in: sign_in_from_env(),
            house: segfight_core::house::SOURCES,
        }
    }
}

/// Runs one command. What it has to say goes to `out`.
pub fn run(args: &[&str], place: &Place, clock: &Clock, out: &mut dyn Write) -> Outcome {
    if let ["check-db", path] = args {
        return check_db(Path::new(path), out).map_err(|error| error.to_string())?;
    }
    if let ["restore", number, "--yes"] = args {
        let secret = place.secret.as_ref().map_err(String::clone)?;
        migrations::restore(place.db.as_ref().map_err(String::clone)?, number, |conn| {
            find_damage(conn).map_err(|error| error.to_string())??;
            db::check_secret(conn, secret)
        })?;
        return say(
            out,
            format_args!("When the server next starts, everything since that copy is gone."),
        );
    }
    let mut conn = db::open(place.db.as_ref().map_err(String::clone)?)?;
    if let ["backup", path] = args {
        return conn
            .execute("VACUUM INTO ?1", [path])
            .map(|_| ())
            .map_err(|error| format!("cannot write the copy: {error}"));
    }
    let database = |error: rusqlite::Error| format!("the database failed: {error}");
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(database)?;
    command(&tx, args, place, clock.now(), out)?;
    tx.commit().map_err(database)
}

/// A command inside one transaction: it happens whole or not at all.
fn command(
    tx: &Transaction,
    args: &[&str],
    place: &Place,
    now: i64,
    out: &mut dyn Write,
) -> Outcome {
    match args {
        ["test-account", name] => {
            refuse_if_open(tx, place)?;
            let name = names::check(name)?;
            say(
                out,
                format_args!("{}", test_account(tx, name, now).map_err(text)?),
            )
        }
        ["hide-name", id] => change(
            tx,
            "UPDATE players SET name_hidden = 1 WHERE id = ?1",
            id,
            "player",
        ),
        ["show-name", id] => change(
            tx,
            "UPDATE players SET name_hidden = 0 WHERE id = ?1",
            id,
            "player",
        ),
        ["let-back", id] => let_back(tx, id),
        ["hide-warrior", id] => change(
            tx,
            "UPDATE warriors SET hidden = 1 WHERE id = ?1",
            id,
            "warrior",
        ),
        ["show-warrior", id] => change(
            tx,
            "UPDATE warriors SET hidden = 0 WHERE id = ?1",
            id,
            "warrior",
        ),
        ["block", id] => {
            change(
                tx,
                "UPDATE players SET blocked = 1 WHERE id = ?1",
                id,
                "player",
            )?;
            tx.execute("DELETE FROM tokens WHERE player_id = ?1", [id])
                .map_err(text)?;
            let gone: bool = tx
                .query_row(
                    "SELECT deleted_at IS NOT NULL AND github_key IS NULL AND test = 0 FROM players WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(text)?;
            if gone {
                say(
                    out,
                    format_args!(
                        "The warriors are off the ladders. This account was deleted more than 30 \
                         days ago, so its GitHub account is unknown and can sign in again."
                    ),
                )?;
            }
            Ok(())
        }
        ["unblock", id] => change(
            tx,
            "UPDATE players SET blocked = 0 WHERE id = ?1",
            id,
            "player",
        ),
        ["delete-account", id, "--yes"] => {
            let (id, github_id): (i64, Option<i64>) = tx
                .query_row(
                    "SELECT id, github_id FROM players WHERE id = ?1 AND deleted_at IS NULL",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(text)?
                .ok_or_else(|| format!("there is no player {id}"))?;
            let key = match github_id {
                Some(github_id) => {
                    let secret = place.secret.as_ref().map_err(String::clone)?;
                    db::check_secret(tx, secret)?;
                    Some(keys::github_key(secret, github_id))
                }
                None => None,
            };
            delete_account(tx, id, key, now).map_err(text)
        }
        ["next-week"] => {
            let name = seasons::change_week(tx, place.house, now).map_err(text)?;
            say(out, format_args!("{name} has begun."))
        }
        ["clear-test-data", "--yes"] => {
            refuse_if_open(tx, place)?;
            clear_test_data(tx, place.house, now).map_err(text)
        }
        ["list", "players"] => list(
            tx,
            "SELECT 'id', 'name', 'github id', 'marks' UNION ALL
             SELECT * FROM (SELECT id, name, coalesce(github_id, '-'),
                 concat_ws(',', iif(test, 'test', NULL), iif(blocked, 'blocked', NULL),
                     iif(name_hidden, 'name hidden', NULL), iif(deleted_at, 'deleted', NULL))
             FROM players ORDER BY id)",
            out,
        ),
        ["list", "warriors"] => list(
            tx,
            "SELECT 'id', 'season', 'player id', 'name', 'marks' UNION ALL
             SELECT * FROM (SELECT w.id, s.name, coalesce(w.player_id, 'house'), w.name,
                 concat_ws(',', iif(w.active, NULL, 'replaced'), iif(w.hidden, 'hidden', NULL))
             FROM warriors w JOIN seasons s ON s.id = w.season_id ORDER BY w.id)",
            out,
        ),
        ["list", "seasons"] => list(
            tx,
            "SELECT 'id', 'rules', 'started', 'ends', 'state' UNION ALL
             SELECT * FROM (SELECT name, rules ->> 'id', datetime(started_at, 'unixepoch'),
                 coalesce(datetime(ends_at, 'unixepoch'), 'never'),
                 iif(frozen_at, 'final', iif(closed_at, 'last matches', 'open'))
             FROM seasons ORDER BY id)",
            out,
        ),
        ["delete-account", _] | ["clear-test-data"] | ["restore", _] => {
            Err("this cannot be undone; add --yes if you mean it".into())
        }
        _ => Err(format!("the commands are:\n{USAGE}")),
    }
}

fn text(error: rusqlite::Error) -> String {
    format!("the database failed: {error}")
}

fn say(out: &mut dyn Write, line: std::fmt::Arguments) -> Outcome {
    writeln!(out, "{line}").map_err(|error| error.to_string())
}

/// Refuses if either this command's environment or the running server says sign-in is open.
fn refuse_if_open(tx: &Transaction, place: &Place) -> Outcome {
    let open = db::get_meta(tx, "sign_in").map_err(text)?.as_deref() != Some("limited");
    if open || *place.sign_in.as_ref().map_err(String::clone)? == SignIn::Open {
        return Err("this works only while sign-in is limited".into());
    }
    Ok(())
}

fn test_account(tx: &Transaction, name: &str, now: i64) -> rusqlite::Result<String> {
    tx.execute(
        "INSERT INTO players (name, test, created_at) VALUES (?1, 1, ?2)",
        params![name, now],
    )?;
    issue_token(tx, tx.last_insert_rowid(), now)
}

/// Ends the time a deleted player has to wait before signing in again.
fn let_back(tx: &Transaction, id: &str) -> Outcome {
    let (blocked, waiting) = tx
        .query_row(
            "SELECT blocked, github_key IS NOT NULL FROM players WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(text)?
        .ok_or_else(|| format!("there is no player {id}"))?;
    match (blocked, waiting) {
        (true, _) => Err(format!("player {id} is blocked; unblock them first")),
        (false, false) => Err(format!("player {id} is not waiting to come back")),
        (false, true) => change(
            tx,
            "UPDATE players SET github_key = NULL WHERE id = ?1",
            id,
            "player",
        ),
    }
}

/// Runs an update that must hit one row.
fn change(tx: &Transaction, sql: &str, id: &str, what: &str) -> Outcome {
    match tx.execute(sql, [id]).map_err(text)? {
        0 => Err(format!("there is no {what} {id}")),
        _ => Ok(()),
    }
}

fn clear_test_data(tx: &Transaction, house: House, now: i64) -> rusqlite::Result<()> {
    tx.execute_batch(
        "DELETE FROM final_standings;
         DELETE FROM matches;
         DELETE FROM ratings;
         DELETE FROM warriors WHERE player_id IS NOT NULL OR active = 0
             OR season_id IN (SELECT id FROM seasons WHERE ladder = 'weekly');
         DELETE FROM players;
         DELETE FROM seasons WHERE ladder = 'weekly';",
    )?;
    // The weeks begin again at the first.
    seasons::open_ladders(tx, house, now)?;
    // Tells the scheduler that matches it remembers are gone.
    db::set_meta(tx, "generation", &format!("{:016x}", random()))
}

/// Prints a query's rows, with tabs between the columns.
fn list(conn: &Connection, sql: &str, out: &mut dyn Write) -> Outcome {
    let mut statement = conn.prepare(sql).map_err(text)?;
    let columns = statement.column_count();
    let mut rows = statement.query([]).map_err(text)?;
    while let Some(row) = rows.next().map_err(text)? {
        let cells: Result<Vec<String>, _> = (0..columns)
            .map(|i| {
                row.get_ref(i).map(|cell| match cell {
                    rusqlite::types::ValueRef::Integer(number) => number.to_string(),
                    other => other.as_str().unwrap_or_default().to_string(),
                })
            })
            .collect();
        say(out, format_args!("{}", cells.map_err(text)?.join("\t")))?;
    }
    Ok(())
}

fn find_damage(conn: &Connection) -> rusqlite::Result<Outcome> {
    let problems: Vec<String> = conn
        .prepare("PRAGMA integrity_check")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    if problems != ["ok"] {
        return Ok(Err(format!(
            "the database is damaged:\n{}",
            problems.join("\n")
        )));
    }
    if conn.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Ok(Err(
            "the database is damaged: some rows point at rows that are missing".into(),
        ));
    }
    Ok(Ok(()))
}

fn check_db(path: &Path, out: &mut dyn Write) -> rusqlite::Result<Outcome> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if let Err(damage) = find_damage(&conn)? {
        return Ok(Err(damage));
    }
    let mut report = String::from("The database is sound.\n");
    for table in [
        "players",
        "tokens",
        "seasons",
        "warriors",
        "matches",
        "final_standings",
    ] {
        let rows: i64 = conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })?;
        report += &format!("{table}\t{rows}\n");
    }
    for season in seasons::open(&conn)? {
        report += &format!("\n{} ({})\n", season.name, season.rules.name);
        for row in views::standings(&conn, &season, 20, 0)? {
            report += &format!(
                "{}\t{}\t{}\t{}\n",
                row.score.rank, row.score.rating, row.name, row.player
            );
        }
    }
    Ok(out
        .write_all(report.as_bytes())
        .map_err(|error| error.to_string()))
}
