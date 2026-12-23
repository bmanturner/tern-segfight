//! What the public endpoints show, read from the database.

use rusqlite::{Connection, OptionalExtension, Row, params};
use segfight_core::{Fighter, Outcome, RECORD_VERSION, Record, Rules, Setup};
use serde::Serialize;

use crate::seasons::{self, Season};

#[derive(Serialize)]
pub struct SeasonInfo {
    id: String,
    ladder: String,
    rules: Rules,
    started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    ends_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_at: Option<i64>,
    /// Whether the standings can no longer change.
    r#final: bool,
    warriors: u32,
}

#[derive(Serialize)]
pub struct Ladders {
    /// The current season of each ladder.
    ladders: Vec<SeasonInfo>,
    /// Newest first.
    past_weeks: Vec<SeasonInfo>,
}

pub fn ladders(conn: &Connection) -> rusqlite::Result<Ladders> {
    let mut ladders = Vec::new();
    let mut past_weeks = Vec::new();
    for season in seasons::all(conn)? {
        let warriors = count(conn, &season)?;
        let list = if season.closed_at.is_none() {
            &mut ladders
        } else {
            &mut past_weeks
        };
        list.push(SeasonInfo {
            r#final: season.frozen,
            ends_at: season.ends_at.filter(|_| season.closed_at.is_none()),
            ended_at: season.closed_at,
            id: season.name,
            ladder: season.ladder,
            rules: season.rules,
            started_at: season.started_at,
            warriors,
        });
    }
    past_weeks.reverse();
    Ok(Ladders {
        ladders,
        past_weeks,
    })
}

/// Warriors in a season's standings.
pub fn count(conn: &Connection, season: &Season) -> rusqlite::Result<u32> {
    let sql = if season.frozen {
        "SELECT count(*) FROM final WHERE season_id = ?1"
    } else {
        "SELECT count(*) FROM shown WHERE season_id = ?1 AND active = 1 AND on_ladder = 1"
    };
    conn.prepare_cached(sql)?
        .query_row([season.id], |row| row.get(0))
}

#[derive(Serialize)]
pub struct Score {
    pub rank: u32,
    pub rating: i64,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    /// Matches it still has ahead.
    pub to_play: u32,
}

#[derive(Serialize)]
pub struct Standing {
    pub warrior: i64,
    pub name: String,
    pub player: String,
    pub house: bool,
    #[serde(flatten)]
    pub score: Score,
}

const STANDING: &str = "warrior_id, name, player, house, rank, rating, wins, losses, ties, to_play";

fn standing(row: &Row) -> rusqlite::Result<Standing> {
    Ok(Standing {
        warrior: row.get(0)?,
        name: row.get(1)?,
        player: row.get(2)?,
        house: row.get(3)?,
        score: Score {
            rank: row.get(4)?,
            rating: row.get::<_, f64>(5)?.round() as i64,
            wins: row.get(6)?,
            losses: row.get(7)?,
            ties: row.get(8)?,
            to_play: row.get(9)?,
        },
    })
}

pub fn standings(
    conn: &Connection,
    season: &Season,
    limit: u32,
    offset: u32,
) -> rusqlite::Result<Vec<Standing>> {
    let view = season.standings();
    conn.prepare_cached(&format!(
        "SELECT {STANDING} FROM {view} WHERE season_id = ?1 ORDER BY rank LIMIT ?2 OFFSET ?3"
    ))?
    .query_map([season.id, limit.into(), offset.into()], standing)?
    .collect()
}

#[derive(Serialize)]
pub struct WarriorInfo {
    id: i64,
    name: String,
    player: String,
    house: bool,
    season: String,
    ladder: String,
    submitted_at: i64,
    /// Whether it takes part, or took part to the end.
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    standing: Option<Score>,
    #[serde(skip_serializing_if = "String::is_empty")]
    strategy: String,
    license: &'static str,
    source: String,
}

/// A warrior that is not hidden.
pub fn warrior(conn: &Connection, id: i64) -> rusqlite::Result<Option<WarriorInfo>> {
    let found = conn
        .prepare_cached(
            "SELECT s.name, s.player, s.house, s.submitted_at, s.active, t.name, w.strategy, w.source
             FROM shown s JOIN warriors w ON w.id = s.id JOIN seasons t ON t.id = s.season_id
             WHERE s.id = ?1 AND s.hidden = 0",
        )?
        .query_row([id], |row| {
            Ok(WarriorInfo {
                id,
                name: row.get(0)?,
                player: row.get(1)?,
                house: row.get(2)?,
                submitted_at: row.get(3)?,
                active: row.get(4)?,
                season: row.get(5)?,
                ladder: String::new(),
                standing: None,
                strategy: row.get(6)?,
                license: "MIT",
                source: row.get(7)?,
            })
        })
        .optional()?;
    let Some(mut warrior) = found else {
        return Ok(None);
    };
    let season =
        seasons::find(conn, &warrior.season)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    warrior.standing = conn
        .prepare_cached(&format!(
            "SELECT {STANDING} FROM {} WHERE season_id = ?1 AND warrior_id = ?2",
            season.standings()
        ))?
        .query_row([season.id, id], standing)
        .optional()?
        .map(|standing| standing.score);
    warrior.ladder = season.ladder;
    Ok(Some(warrior))
}

#[derive(Serialize)]
pub struct MatchInfo {
    pub id: i64,
    played_at: i64,
    turns: u32,
    result: &'static str,
    /// The turn it died in.
    #[serde(skip_serializing_if = "Option::is_none")]
    died: Option<u32>,
    opponents: Vec<Opponent>,
}

#[derive(Serialize)]
struct Opponent {
    warrior: i64,
    name: String,
    player: String,
    house: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    died: Option<u32>,
}

/// A warrior's matches, newest first, leaving out those with a hidden warrior.
pub fn matches(
    conn: &Connection,
    warrior: i64,
    limit: u32,
    offset: u32,
) -> rusqlite::Result<Vec<MatchInfo>> {
    let mut infos: Vec<MatchInfo> = conn
        .prepare_cached(
            "SELECT m.id, m.played_at, m.turns, f.death
             FROM fighters f JOIN matches m ON m.id = f.match_id
             WHERE f.warrior_id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM fighters o JOIN warriors w ON w.id = o.warrior_id
                 WHERE o.match_id = f.match_id AND w.hidden = 1)
             ORDER BY f.match_id DESC LIMIT ?2 OFFSET ?3",
        )?
        .query_map([warrior, limit.into(), offset.into()], |row| {
            Ok(MatchInfo {
                id: row.get(0)?,
                played_at: row.get(1)?,
                turns: row.get(2)?,
                result: "",
                died: survived_or(row.get(3)?),
                opponents: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut opponents = conn.prepare_cached(
        "SELECT s.id, s.name, s.player, s.house, f.death
         FROM fighters f JOIN shown s ON s.id = f.warrior_id
         WHERE f.match_id = ?1 AND f.warrior_id <> ?2 ORDER BY f.slot",
    )?;
    for info in &mut infos {
        info.opponents = opponents
            .query_map([info.id, warrior], |row| {
                Ok(Opponent {
                    warrior: row.get(0)?,
                    name: row.get(1)?,
                    player: row.get(2)?,
                    house: row.get(3)?,
                    died: survived_or(row.get(4)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        let rivals_dead = info
            .opponents
            .iter()
            .all(|opponent| opponent.died.is_some());
        info.result = match (info.died, rivals_dead) {
            (Some(_), _) => "loss",
            (None, true) => "win",
            (None, false) => "tie",
        };
    }
    Ok(infos)
}

fn survived_or(death: u32) -> Option<u32> {
    (death > 0).then_some(death)
}

/// Everything needed to play a match again, unless one of its warriors is hidden.
pub fn record(conn: &Connection, id: i64) -> rusqlite::Result<Option<Record>> {
    let found = conn
        .prepare_cached(
            "SELECT m.engine, m.first, m.turns, m.fingerprint, s.name
             FROM matches m JOIN seasons s ON s.id = m.season_id WHERE m.id = ?1",
        )?
        .query_row([id], |row| {
            let season: String = row.get(4)?;
            let first = row.get::<_, u32>(1)? as usize;
            Ok((
                row.get(0)?,
                first,
                row.get(2)?,
                row.get::<_, i64>(3)?,
                season,
            ))
        })
        .optional()?;
    let Some((engine, first, turns, fingerprint, season)) = found else {
        return Ok(None);
    };
    let season = seasons::find(conn, &season)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let mut statement = conn.prepare_cached(
        "SELECT s.name, s.player, w.source, f.position, f.death, s.hidden
         FROM fighters f JOIN shown s ON s.id = f.warrior_id JOIN warriors w ON w.id = s.id
         WHERE f.match_id = ?1 ORDER BY f.slot",
    )?;
    let mut rows = statement.query(params![id])?;
    let (mut fighters, mut positions, mut deaths) = (Vec::new(), Vec::new(), Vec::new());
    while let Some(row) = rows.next()? {
        if row.get(5)? {
            return Ok(None);
        }
        fighters.push(Fighter {
            name: row.get(0)?,
            player: row.get(1)?,
            source: row.get(2)?,
        });
        positions.push(row.get(3)?);
        deaths.push(row.get::<_, u32>(4)?);
    }
    let mut alive = (0..deaths.len()).filter(|&slot| deaths[slot] == 0);
    let winner = alive.next().filter(|_| alive.next().is_none());
    Ok(Some(Record {
        version: RECORD_VERSION,
        engine,
        rules: season.rules,
        fighters,
        setup: Setup { positions, first },
        outcome: Outcome {
            turns,
            winner,
            deaths,
            fingerprint: format!("{:016x}", fingerprint as u64),
        },
    }))
}

#[derive(Serialize)]
pub struct OwnWarrior {
    ladder: String,
    season: String,
    id: i64,
    name: String,
    submitted_at: i64,
    /// Set if an administrator has hidden it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    standing: Option<Score>,
}

/// The warriors a player has on the ladders now.
pub fn own_warriors(conn: &Connection, player: i64) -> rusqlite::Result<Vec<OwnWarrior>> {
    let mut own = Vec::new();
    for season in seasons::open(conn)? {
        let warrior = conn
            .prepare_cached(
                "SELECT id, name, submitted_at, hidden FROM warriors
                 WHERE season_id = ?1 AND player_id = ?2 AND active = 1",
            )?
            .query_row([season.id, player], |row| {
                Ok(OwnWarrior {
                    ladder: season.ladder.clone(),
                    season: season.name.clone(),
                    id: row.get(0)?,
                    name: row.get(1)?,
                    submitted_at: row.get(2)?,
                    hidden: row.get(3)?,
                    standing: None,
                })
            })
            .optional()?;
        let Some(mut warrior) = warrior else {
            continue;
        };
        warrior.standing = conn
            .prepare_cached(&format!(
                "SELECT {STANDING} FROM live WHERE season_id = ?1 AND warrior_id = ?2"
            ))?
            .query_row([season.id, warrior.id], standing)
            .optional()?
            .map(|standing| standing.score);
        own.push(warrior);
    }
    Ok(own)
}
