//! Seasons: when they open, close and which rules they have.

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use segfight_core::{Rules, rulesets};

use crate::house;
use crate::settings::House;

const WEEK: i64 = 7 * 24 * 60 * 60;
/// 1970-01-05, the first Monday there was.
const A_MONDAY: i64 = 4 * 24 * 60 * 60;

pub struct Season {
    pub id: i64,
    /// `classic`, `experimental` or `week-N`.
    pub name: String,
    pub ladder: String,
    pub rules: Rules,
    pub started_at: i64,
    pub ends_at: Option<i64>,
    pub closed_at: Option<i64>,
    pub frozen: bool,
}

impl Season {
    fn read(row: &Row) -> rusqlite::Result<Season> {
        let rules: String = row.get(3)?;
        Ok(Season {
            id: row.get(0)?,
            name: row.get(1)?,
            ladder: row.get(2)?,
            rules: serde_json::from_str(&rules).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?,
            started_at: row.get(4)?,
            ends_at: row.get(5)?,
            closed_at: row.get(6)?,
            frozen: row.get(7)?,
        })
    }

    /// The view that has its standings.
    pub fn standings(&self) -> &'static str {
        if self.frozen { "final" } else { "live" }
    }
}

/// The seasons for which `condition` holds, oldest first.
fn select(conn: &Connection, condition: &str) -> rusqlite::Result<Vec<Season>> {
    conn.prepare_cached(&format!(
        "SELECT id, name, ladder, rules, started_at, ends_at, closed_at, frozen_at IS NOT NULL
         FROM seasons WHERE {condition} ORDER BY id"
    ))?
    .query_map([], Season::read)?
    .collect()
}

pub fn all(conn: &Connection) -> rusqlite::Result<Vec<Season>> {
    select(conn, "true")
}

/// Seasons that take submissions.
pub fn open(conn: &Connection) -> rusqlite::Result<Vec<Season>> {
    select(conn, "closed_at IS NULL")
}

/// Seasons whose standings can still change.
pub fn unfrozen(conn: &Connection) -> rusqlite::Result<Vec<Season>> {
    select(conn, "frozen_at IS NULL")
}

/// Finds a season by name; `weekly` is the current week.
pub fn find(conn: &Connection, name: &str) -> rusqlite::Result<Option<Season>> {
    conn.prepare_cached(
        "SELECT id, name, ladder, rules, started_at, ends_at, closed_at, frozen_at IS NOT NULL
         FROM seasons
         WHERE name = ?1 OR (?1 = 'weekly' AND ladder = 'weekly' AND closed_at IS NULL)",
    )?
    .query_row([name], Season::read)
    .optional()
}

/// The first Monday 00:00 UTC after `now`.
pub fn next_monday(now: i64) -> i64 {
    A_MONDAY + ((now - A_MONDAY).div_euclid(WEEK) + 1) * WEEK
}

/// Opens the ladders that have no season yet and brings the house warriors up to date.
pub fn start(conn: &mut Connection, house: House, now: i64) -> rusqlite::Result<()> {
    change_week_if_due(conn, house, now)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    open_ladders(&tx, house, now)?;
    tx.commit()
}

/// The same inside the caller's transaction, without looking whether the week is over.
pub fn open_ladders(tx: &Connection, house: House, now: i64) -> rusqlite::Result<()> {
    let opened = open(tx)?;
    let missing = |ladder| !opened.iter().any(|season| season.ladder == ladder);
    if missing("classic") {
        begin(
            tx,
            house,
            "classic",
            "classic",
            rulesets::classic(),
            now,
            None,
        )?;
    }
    if missing("experimental") {
        begin(
            tx,
            house,
            "experimental",
            "experimental",
            rulesets::experimental(),
            now,
            None,
        )?;
    }
    if missing("weekly") {
        let first = &rulesets::weekly()[0];
        begin(
            tx,
            house,
            "week-1",
            "weekly",
            first,
            now,
            Some(next_monday(now)),
        )?;
    }
    for season in opened {
        house::enter(tx, house, season.id, &season.rules, now)?;
    }
    Ok(())
}

fn begin(
    conn: &Connection,
    house: House,
    name: &str,
    ladder: &str,
    rules: &Rules,
    now: i64,
    ends_at: Option<i64>,
) -> rusqlite::Result<()> {
    let text = serde_json::to_string(rules).expect("rules are plain data");
    conn.execute(
        "INSERT INTO seasons (name, ladder, rules, started_at, ends_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, ladder, text, now, ends_at],
    )?;
    house::enter(conn, house, conn.last_insert_rowid(), rules, now)
}

/// Changes the week if its time is up. Says whether it did.
pub fn change_week_if_due(conn: &mut Connection, house: House, now: i64) -> rusqlite::Result<bool> {
    let due = |conn: &Connection| {
        conn.prepare_cached(
            "SELECT 1 FROM seasons WHERE ladder = 'weekly' AND closed_at IS NULL AND ends_at <= ?1",
        )?
        .exists([now])
    };
    if !due(conn)? {
        return Ok(false);
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Somebody else may have done it while this waited for the lock.
    let changes = due(&tx)?;
    if changes {
        change_week(&tx, house, now)?;
    }
    tx.commit()?;
    Ok(changes)
}

/// Ends the current week and opens the next one, inside the caller's transaction. Returns the new
/// one's name.
pub fn change_week(conn: &Connection, house: House, now: i64) -> rusqlite::Result<String> {
    let old = find(conn, "weekly")?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    conn.execute(
        "UPDATE seasons SET closed_at = ?2 WHERE id = ?1",
        [old.id, now],
    )?;
    let number = old
        .name
        .strip_prefix("week-")
        .and_then(|number| number.parse::<usize>().ok())
        .expect("weeks are called week-N");
    let list = rulesets::weekly();
    // A ruleset that has left the list says nothing about what comes next, so the number does.
    let next = match list.iter().position(|rules| rules.id == old.rules.id) {
        Some(place) => place + 1,
        None => number,
    };
    let name = format!("week-{}", number + 1);
    let rules = &list[next % list.len()];
    begin(
        conn,
        house,
        &name,
        "weekly",
        rules,
        now,
        Some(next_monday(now)),
    )?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mondays() {
        let monday = 1_798_416_000; // 2026-12-28 00:00 UTC
        assert_eq!(next_monday(monday - 1), monday);
        assert_eq!(next_monday(monday), monday + WEEK);
        assert_eq!(next_monday(monday + 1), monday + WEEK);
        assert_eq!(next_monday(monday - WEEK), monday);
    }

    #[test]
    fn weeks_go_through_the_list_and_begin_again() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::upgrade(&mut conn, "".as_ref(), 0).unwrap();
        let monday = 1_798_416_000;
        let mut now = monday - 5 * 24 * 60 * 60; // a Wednesday
        start(&mut conn, &[], now).unwrap();
        let list = rulesets::weekly();
        for number in 1..=2 * list.len() + 1 {
            let week = find(&conn, "weekly").unwrap().unwrap();
            assert_eq!(week.name, format!("week-{number}"));
            assert_eq!(week.rules, list[(number - 1) % list.len()]);
            assert_eq!(week.ends_at, Some(next_monday(now)));
            now = week.ends_at.unwrap();
            assert!(!change_week_if_due(&mut conn, &[], now - 1).unwrap());
            assert!(change_week_if_due(&mut conn, &[], now).unwrap());
            assert!(!change_week_if_due(&mut conn, &[], now).unwrap());
        }
        // Ending a week early leaves the next one short; it still ends on the coming Monday.
        let wednesday = now + 2 * 24 * 60 * 60;
        change_week(&conn, &[], wednesday).unwrap();
        let week = find(&conn, "weekly").unwrap().unwrap();
        assert_eq!(
            (week.started_at, week.ends_at),
            (wednesday, Some(now + WEEK))
        );
    }

    #[test]
    fn a_ruleset_that_left_the_list_does_not_stop_the_weeks() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::upgrade(&mut conn, "".as_ref(), 0).unwrap();
        start(&mut conn, &[], 0).unwrap();
        let gone = Rules {
            id: "gone".into(),
            ..rulesets::classic().clone()
        };
        conn.execute(
            "UPDATE seasons SET rules = ?1 WHERE name = 'week-1'",
            [serde_json::to_string(&gone).unwrap()],
        )
        .unwrap();
        // What a season began with is what it keeps.
        start(&mut conn, &[], 1).unwrap();
        assert_eq!(find(&conn, "weekly").unwrap().unwrap().rules, gone);
        change_week(&conn, &[], 2).unwrap();
        assert_eq!(
            find(&conn, "weekly").unwrap().unwrap().rules,
            rulesets::weekly()[1]
        );
    }
}
