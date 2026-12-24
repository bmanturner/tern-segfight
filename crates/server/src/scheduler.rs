//! Plays matches whenever there is something to play.
//!
//! Everything it needs to know is in the database, so it can stop at any point and go on later. It
//! never holds the database's lock while it simulates.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusqlite::{Connection, TransactionBehavior, params};
use segfight_core::{ENGINE_VERSION, Outcome, Setup, Warrior, assemble};

use crate::clock::Clock;
use crate::db;
use crate::migrations;
use crate::seasons::{self, Season};
use crate::settings::House;
use crate::sign_in;
use crate::table::{Job, Standing, Table, random};

/// Seconds a finished week has for its outstanding matches.
const LAST_MATCHES: i64 = 10 * 60;
/// Matches between two updates of the ratings. On large ladders there are more, so that updates take
/// no more than a tenth of the time.
const BATCH: usize = 100;
/// Matches kept of a warrior whose matches no longer count.
const KEPT: usize = 20;
/// Seconds between two looks for accounts and tokens that have had their time.
const TIDYING: i64 = 60 * 60;
/// How often it looks for something to do while it rests.
const REST: Duration = Duration::from_millis(200);

/// The thread that runs the scheduler.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Running {
    pub fn start(path: PathBuf, clock: Clock, house: House) -> std::io::Result<Running> {
        let stop = Arc::new(AtomicBool::new(false));
        let told = stop.clone();
        let thread = thread::Builder::new()
            .name("scheduler".into())
            .spawn(move || run(&path, &clock, house, &told))?;
        Ok(Running { stop, thread })
    }

    /// Lets the current match end, keeps the results and closes the database.
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        // It catches its own panics.
        let _ = self.thread.join();
    }
}

fn run(path: &Path, clock: &Clock, house: House, stop: &Arc<AtomicBool>) {
    yield_to_requests();
    while !stop.load(Ordering::Relaxed) {
        // After any trouble it starts over from what the database says.
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let mut scheduler = Scheduler::open(path, clock.clone(), house, stop.clone())?;
            while !stop.load(Ordering::Relaxed) {
                if !scheduler.step().map_err(|error| error.to_string())? {
                    thread::sleep(REST);
                }
            }
            Ok(())
        }));
        match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => eprintln!("scheduler: {error}; starting over"),
            Err(_) => eprintln!("scheduler: a match crashed; starting over"),
        }
        for _ in 0..25 {
            if !stop.load(Ordering::Relaxed) {
                thread::sleep(REST);
            }
        }
    }
}

/// Requests share one processor with the matches and go first.
fn yield_to_requests() {
    #[cfg(target_os = "linux")]
    // SAFETY: setpriority touches no memory. On Linux, 0 means the calling thread alone.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 15);
    }
}

/// A season whose standings can still change.
struct Play {
    season: Season,
    /// The warriors on the ladder. Any that no longer assemble are missing from `table`.
    listed: Vec<i64>,
    table: Table,
    /// Matches since the ratings were last worked out.
    unrated: usize,
    /// When it is worth doing again.
    rate_after: Instant,
    /// What the database has for each warrior.
    published: HashMap<i64, Standing>,
}

pub struct Scheduler {
    path: PathBuf,
    conn: Connection,
    clock: Clock,
    house: House,
    stop: Arc<AtomicBool>,
    /// SQLite's counter of changes by other connections, as of when `plays` was last checked.
    seen: Option<i64>,
    /// Changes when somebody deletes matches behind the scheduler's back.
    generation: Option<String>,
    /// When accounts, tokens and old copies of the database were last tidied.
    tidied: i64,
    plays: Vec<Play>,
}

impl Scheduler {
    pub fn open(
        path: &Path,
        clock: Clock,
        house: House,
        stop: Arc<AtomicBool>,
    ) -> Result<Scheduler, String> {
        let conn = db::open(path)?;
        // A match lost in a power cut is played again, so its transaction need not wait for the
        // disk.
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|error| error.to_string())?;
        Ok(Scheduler {
            path: path.to_owned(),
            conn,
            clock,
            house,
            stop,
            seen: None,
            generation: None,
            tidied: 0,
            plays: Vec::new(),
        })
    }

    /// Does one small piece of work. Says whether there was any.
    pub fn step(&mut self) -> rusqlite::Result<bool> {
        let now = self.clock.now();
        let tidying = now >= self.tidied + TIDYING;
        if tidying {
            // First, since it needs no database and may make the room that the rest is short of.
            migrations::drop_old_copies(&self.path, now);
        }
        if seasons::change_week_if_due(&mut self.conn, self.house, now)? {
            self.seen = None;
        }
        if tidying {
            sign_in::tidy(&self.conn, now)?;
            self.tidied = now;
        }
        self.sync()?;
        let over = self.plays.iter().position(|play| {
            let waiting = play.table.newest_waiting().is_some();
            play.season
                .closed_at
                .is_some_and(|closed| !waiting || now >= closed + LAST_MATCHES)
        });
        if let Some(over) = over {
            self.freeze(over, now)?;
            return Ok(true);
        }
        // A week that is over goes first, then the newest warrior.
        let next = (0..self.plays.len())
            .filter_map(|i| {
                let newest = self.plays[i].table.newest_waiting()?;
                Some((self.plays[i].season.closed_at.is_some(), newest, i))
            })
            .max();
        match next {
            Some((.., i)) => self.play(i).map(|()| true),
            None => self.prune_frozen(),
        }
    }

    /// Notices what requests and admin commands have changed.
    fn sync(&mut self) -> rusqlite::Result<()> {
        let version = data_version(&self.conn)?;
        if self.seen == Some(version) {
            return Ok(());
        }
        let mut before = std::mem::take(&mut self.plays);
        let mut surplus = Vec::new();
        let tx = self.conn.transaction()?;
        let generation = db::get_meta(&tx, "generation")?;
        for season in seasons::unfrozen(&tx)? {
            let listed: Vec<i64> = tx
                .prepare_cached(
                    "SELECT id FROM shown WHERE season_id = ?1 AND active = 1 AND on_ladder = 1
                     ORDER BY id",
                )?
                .query_map([season.id], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let known = before
                .iter()
                .position(|play| play.season.id == season.id)
                .map(|i| before.swap_remove(i));
            let play = match known {
                Some(known) if known.listed == listed && self.generation == generation => {
                    Play { season, ..known }
                }
                known => load(&tx, season, listed, known, &mut surplus)?,
            };
            self.plays.push(play);
        }
        drop(tx);
        self.generation = generation;
        self.seen = Some(version);
        for i in 0..self.plays.len() {
            if self.plays[i].published.is_empty() {
                self.publish(i)?;
            }
        }
        self.delete_matches(&surplus)
    }

    /// Plays the next matches of a season and keeps their results.
    fn play(&mut self, i: usize) -> rusqlite::Result<()> {
        let play = &mut self.plays[i];
        let Some(job) = play.table.next_job() else {
            return Ok(());
        };
        let warriors: Vec<&Warrior> = job
            .fighters
            .iter()
            .map(|&place| &*play.table.entries[place].warrior)
            .collect();
        let mut results = Vec::with_capacity(job.first.len());
        for first in &job.first {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            let mut setup = Setup::random(&play.season.rules, warriors.len(), random());
            setup.first = first.unwrap_or(setup.first);
            let outcome = segfight_core::play(&play.season.rules, &warriors, &setup);
            results.push((setup, outcome));
        }
        if !save(&mut self.conn, play, &job, &results, self.clock.now())? {
            // One of them has just been replaced or hidden. The next step notices.
            return Ok(());
        }
        for (setup, outcome) in &results {
            play.table.add(&job.fighters, setup.first, &outcome.deaths);
        }
        play.unrated += results.len();
        let worth_it = play.unrated >= BATCH && Instant::now() >= play.rate_after;
        if worth_it || play.table.newest_waiting().is_none() {
            self.publish(i)?;
        }
        Ok(())
    }

    /// Works out a season's ratings and writes down those that have changed.
    fn publish(&mut self, i: usize) -> rusqlite::Result<()> {
        let play = &mut self.plays[i];
        let begun = Instant::now();
        play.table.rate();
        play.unrated = 0;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for entry in &play.table.entries {
            let new = entry.standing;
            if play.published.get(&entry.id) == Some(&new) {
                continue;
            }
            // The warrior may just have been deleted.
            tx.prepare_cached(
                "INSERT INTO ratings (warrior_id, rating, wins, losses, ties, to_play)
                 SELECT id, ?2, ?3, ?4, ?5, ?6 FROM warriors WHERE id = ?1
                 ON CONFLICT (warrior_id) DO UPDATE SET rating = excluded.rating,
                     wins = excluded.wins, losses = excluded.losses, ties = excluded.ties,
                     to_play = excluded.to_play",
            )?
            .execute(params![
                entry.id,
                new.rating,
                new.wins,
                new.losses,
                new.ties,
                new.to_play
            ])?;
            play.published.insert(entry.id, new);
        }
        tx.commit()?;
        play.rate_after = Instant::now() + 10 * begun.elapsed();
        Ok(())
    }

    /// Makes the standings of a finished week final.
    fn freeze(&mut self, i: usize, now: i64) -> rusqlite::Result<()> {
        self.publish(i)?;
        let season = self.plays[i].season.id;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if Some(data_version(&tx)?) != self.seen {
            // Somebody changed something since, perhaps who takes part: look again first.
            return Ok(());
        }
        tx.execute(
            "INSERT INTO final_standings (season_id, rank, warrior_id, rating, wins, losses, ties)
             SELECT season_id, rank, warrior_id, rating, wins, losses, ties
             FROM live WHERE season_id = ?1",
            [season],
        )?;
        tx.execute(
            "DELETE FROM ratings WHERE warrior_id IN (SELECT id FROM warriors WHERE season_id = ?1)",
            [season],
        )?;
        tx.execute(
            "UPDATE seasons SET frozen_at = ?2 WHERE id = ?1",
            [season, now],
        )?;
        tx.commit()?;
        self.plays.remove(i);
        Ok(())
    }

    /// Thins out the matches of a finished week. Says whether there was one to do.
    fn prune_frozen(&mut self) -> rusqlite::Result<bool> {
        let season: Option<i64> = self.conn.query_row(
            "SELECT min(id) FROM seasons WHERE frozen_at IS NOT NULL AND pruned = 0",
            [],
            |row| row.get(0),
        )?;
        let Some(season) = season else {
            return Ok(false);
        };
        let mut matches = Vec::new();
        each_match(&self.conn, season, |stored| {
            matches.push((
                stored.id,
                stored.fighters.iter().map(|&(id, _)| id).collect(),
            ));
        })?;
        self.delete_matches(&beyond_newest(&matches))?;
        if !self.stop.load(Ordering::Relaxed) {
            self.conn
                .execute("UPDATE seasons SET pruned = 1 WHERE id = ?1", [season])?;
        }
        Ok(true)
    }

    /// Deletes matches a few at a time, so that nobody waits long for the database. Any it does not
    /// get to are found again after a restart.
    fn delete_matches(&mut self, ids: &[i64]) -> rusqlite::Result<()> {
        for some in ids.chunks(500) {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for id in some {
                tx.prepare_cached("DELETE FROM matches WHERE id = ?1")?
                    .execute([id])?;
            }
            tx.commit()?;
        }
        Ok(())
    }
}

fn data_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "data_version", |row| row.get(0))
}

/// Builds a season's table from its matches. A match counts if this simulator played it and all its
/// warriors are on the ladder; of the others, `surplus` gets those not worth keeping.
fn load(
    conn: &Connection,
    season: Season,
    listed: Vec<i64>,
    before: Option<Play>,
    surplus: &mut Vec<i64>,
) -> rusqlite::Result<Play> {
    let mut warriors = Vec::with_capacity(listed.len());
    for &id in &listed {
        let known = before.as_ref().and_then(|play| {
            let place = play.table.place(id)?;
            Some(play.table.entries[place].warrior.clone())
        });
        let warrior = match known {
            Some(warrior) => warrior,
            None => {
                let source: String = conn
                    .prepare_cached("SELECT source FROM warriors WHERE id = ?1")?
                    .query_row([id], |row| row.get(0))?;
                match assemble(&source, &season.rules) {
                    Ok(warrior) => Arc::new(warrior),
                    Err(_) => {
                        eprintln!("scheduler: warrior {id} no longer assembles and will not play");
                        continue;
                    }
                }
            }
        };
        warriors.push((id, warrior));
    }
    let mut table = Table::new(&season.rules, warriors);
    let mut discounted = Vec::new();
    each_match(conn, season.id, |stored| {
        let places: Vec<usize> = stored
            .fighters
            .iter()
            .filter_map(|&(id, _)| table.place(id))
            .collect();
        let current = stored.engine == ENGINE_VERSION;
        if current && places.len() == stored.fighters.len() {
            let deaths: Vec<u32> = stored.fighters.iter().map(|&(_, death)| death).collect();
            table.add(&places, stored.first, &deaths);
        } else {
            let mut retired = Vec::new();
            if current {
                let all = stored.fighters.iter().map(|&(id, _)| id);
                retired.extend(all.filter(|&id| table.place(id).is_none()));
            }
            discounted.push((stored.id, retired));
        }
    })?;
    surplus.extend(beyond_newest(&discounted));
    Ok(Play {
        season,
        listed,
        table,
        unrated: 0,
        rate_after: Instant::now(),
        published: HashMap::new(),
    })
}

struct Stored {
    id: i64,
    engine: u32,
    first: usize,
    /// Ids and the turns they died in.
    fighters: Vec<(i64, u32)>,
}

/// Goes through a season's matches, oldest first.
fn each_match(
    conn: &Connection,
    season: i64,
    mut work: impl FnMut(&Stored),
) -> rusqlite::Result<()> {
    let mut statement = conn.prepare_cached(
        "SELECT m.id, m.engine, m.first, f.warrior_id, f.death
         FROM matches m CROSS JOIN fighters f ON f.match_id = m.id
         WHERE m.season_id = ?1 ORDER BY m.id, f.slot",
    )?;
    let mut rows = statement.query([season])?;
    let mut stored: Option<Stored> = None;
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        let fighter = (row.get(3)?, row.get(4)?);
        match &mut stored {
            Some(stored) if stored.id == id => stored.fighters.push(fighter),
            _ => {
                if let Some(done) = &stored {
                    work(done);
                }
                stored = Some(Stored {
                    id,
                    engine: row.get(1)?,
                    first: row.get::<_, u32>(2)? as usize,
                    fighters: vec![fighter],
                });
            }
        }
    }
    if let Some(done) = &stored {
        work(done);
    }
    Ok(())
}

/// Of matches given with some of their warriors, oldest first, those that are not among the newest
/// few of any of these warriors.
fn beyond_newest(matches: &[(i64, Vec<i64>)]) -> Vec<i64> {
    let mut seen: HashMap<i64, usize> = HashMap::new();
    let mut surplus = Vec::new();
    for (id, warriors) in matches.iter().rev() {
        let mut keep = false;
        for &warrior in warriors {
            let count = seen.entry(warrior).or_default();
            keep |= *count < KEPT;
            *count += 1;
        }
        if !keep {
            surplus.push(*id);
        }
    }
    surplus
}

/// Writes down matches, all or none. Refuses if one of the warriors has left the ladder meanwhile.
fn save(
    conn: &mut Connection,
    play: &Play,
    job: &Job,
    results: &[(Setup, Outcome)],
    now: i64,
) -> rusqlite::Result<bool> {
    let ids: Vec<i64> = job
        .fighters
        .iter()
        .map(|&place| play.table.entries[place].id)
        .collect();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for id in &ids {
        if !tx
            .prepare_cached("SELECT 1 FROM shown WHERE id = ?1 AND on_ladder = 1")?
            .exists([id])?
        {
            return Ok(false);
        }
    }
    for (setup, outcome) in results {
        let fingerprint = u64::from_str_radix(&outcome.fingerprint, 16)
            .expect("a fingerprint is 16 hexadecimal digits");
        tx.prepare_cached(
            "INSERT INTO matches (season_id, engine, first, turns, fingerprint, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute(params![
            play.season.id,
            ENGINE_VERSION,
            setup.first as u32,
            outcome.turns,
            fingerprint as i64,
            now
        ])?;
        let id = tx.last_insert_rowid();
        for (slot, warrior) in ids.iter().enumerate() {
            tx.prepare_cached(
                "INSERT INTO fighters (match_id, slot, warrior_id, position, death)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![
                id,
                slot as u32,
                warrior,
                setup.positions[slot],
                outcome.deaths[slot]
            ])?;
        }
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    const DUD: &str = "dat 0, 0";
    const LOOP: &str = "jmp 0";
    const NOW: i64 = 1_798_027_200;

    struct World {
        dir: TempDir,
        clock: Clock,
        conn: Connection,
    }

    /// A database whose weekly ladder has these warriors, one player each.
    fn world(sources: &[&str]) -> World {
        let dir = TempDir::new().unwrap();
        let mut conn = db::open_or_create(&dir.path().join("t.db"), NOW).unwrap();
        seasons::start(&mut conn, &[], NOW).unwrap();
        let world = World {
            dir,
            clock: Clock::set_to(NOW),
            conn,
        };
        for source in sources {
            world
                .conn
                .execute("INSERT INTO players (name, created_at) VALUES ('x', 0)", [])
                .unwrap();
            world.enter(world.conn.last_insert_rowid(), source);
        }
        world
    }

    impl World {
        fn scheduler(&self) -> Scheduler {
            let path = self.dir.path().join("t.db");
            Scheduler::open(&path, self.clock.clone(), &[], Arc::default()).unwrap()
        }

        fn enter(&self, player: i64, source: &str) -> i64 {
            let week = seasons::find(&self.conn, "weekly").unwrap().unwrap().id;
            self.conn
                .execute(
                    "UPDATE warriors SET active = 0 WHERE season_id = ?1 AND player_id = ?2",
                    [week, player],
                )
                .unwrap();
            self.conn
                .execute(
                    "INSERT INTO warriors (season_id, player_id, submitted_at, name, strategy, source)
                     VALUES (?1, ?2, ?3, 'x', '', ?4)",
                    params![week, player, NOW, source],
                )
                .unwrap();
            self.conn.last_insert_rowid()
        }

        fn number(&self, sql: &str) -> i64 {
            self.conn.query_row(sql, [], |row| row.get(0)).unwrap()
        }

        /// Everything the standings of week 1 say, as text.
        fn standings(&self, view: &str) -> String {
            let sql = format!(
                "SELECT group_concat(concat_ws(' ', rank, warrior_id, rating, wins, losses, ties),
                     '; ' ORDER BY rank)
                 FROM {view} WHERE season_id = 3"
            );
            self.conn.query_row(&sql, [], |row| row.get(0)).unwrap()
        }
    }

    fn finish(scheduler: &mut Scheduler) {
        while scheduler.step().unwrap() {}
    }

    #[test]
    fn a_crash_after_any_step_loses_and_repeats_nothing() {
        let world = world(&[DUD, DUD, LOOP, LOOP]);
        loop {
            // Each time it is dropped without a goodbye.
            let mut scheduler = world.scheduler();
            if !scheduler.step().unwrap() {
                break;
            }
        }
        assert_eq!(world.number("SELECT count(*) FROM matches"), 6 * 10);
        let pairs = "SELECT count(*) FROM (SELECT min(warrior_id) a, max(warrior_id) b, match_id
            FROM fighters GROUP BY match_id) GROUP BY a, b";
        assert_eq!(world.number(pairs), 10);
        assert_eq!(
            world.number("SELECT count(*) FROM live WHERE season_id = 3 AND to_play = 0"),
            4
        );
    }

    #[test]
    fn standings_are_what_the_active_warriors_did() {
        let world = world(&[DUD, LOOP, LOOP]);
        let mut scheduler = world.scheduler();
        finish(&mut scheduler);
        let first = world.standings("live");
        // Somebody comes, plays, and is replaced by a second one that leaves too.
        world
            .conn
            .execute("INSERT INTO players (name, created_at) VALUES ('y', 0)", [])
            .unwrap();
        let visitor = world.conn.last_insert_rowid();
        let one = world.enter(visitor, LOOP);
        finish(&mut scheduler);
        assert_ne!(world.standings("live"), first);
        let two = world.enter(visitor, DUD);
        finish(&mut scheduler);
        world
            .conn
            .execute("UPDATE warriors SET active = 0 WHERE id = ?1", [two])
            .unwrap();
        finish(&mut scheduler);
        assert_eq!(world.standings("live"), first);
        // Of the replaced ones only the newest matches are kept.
        for id in [one, two] {
            let kept = format!("SELECT count(*) FROM fighters WHERE warrior_id = {id}");
            assert_eq!(world.number(&kept), KEPT as i64);
        }
        // A scheduler that knows nothing comes to the same.
        world.conn.execute("DELETE FROM ratings", []).unwrap();
        finish(&mut world.scheduler());
        assert_eq!(world.standings("live"), first);
    }

    #[test]
    fn a_week_is_final_ten_minutes_after_its_end() {
        let mut world = world(&[DUD, DUD, DUD, LOOP, LOOP]);
        let mut scheduler = world.scheduler();
        scheduler.step().unwrap();
        world.clock.advance(5 * 24 * 60 * 60);
        // The change, and one pair of the old week.
        scheduler.step().unwrap();
        assert_eq!(
            world.number("SELECT closed_at IS NOT NULL FROM seasons WHERE id = 3"),
            1
        );
        assert_eq!(
            world.number("SELECT count(*) FROM matches WHERE season_id = 3"),
            20
        );
        world.clock.advance(LAST_MATCHES - 1);
        scheduler.step().unwrap();
        assert_eq!(
            world.number("SELECT count(*) FROM matches WHERE season_id = 3"),
            30
        );
        assert_eq!(world.number("SELECT count(*) FROM final_standings"), 0);
        // Time is up, though there is more to play.
        world.clock.advance(1);
        scheduler.step().unwrap();
        let last = world.standings("final");
        assert_eq!(last.split(';').count(), 5);
        assert_eq!(
            world.number("SELECT sum(wins + losses + ties) FROM final_standings"),
            60
        );

        // Whatever happens later.
        world.enter(1, LOOP);
        world
            .conn
            .execute("UPDATE players SET blocked = 1 WHERE id = 2", [])
            .unwrap();
        finish(&mut scheduler);
        seasons::start(&mut world.conn, &[], world.clock.now()).unwrap();
        finish(&mut world.scheduler());
        assert_eq!(world.standings("final"), last);
        assert_eq!(
            world.number("SELECT count(*) FROM matches WHERE season_id = 3"),
            30
        );
    }

    #[test]
    fn finished_weeks_keep_the_newest_matches_of_each_warrior() {
        let world = world(&[DUD, DUD, DUD, DUD, DUD, LOOP]);
        let mut scheduler = world.scheduler();
        finish(&mut scheduler);
        assert_eq!(
            world.number("SELECT count(*) FROM matches WHERE season_id = 3"),
            15 * 10
        );
        world.clock.advance(5 * 24 * 60 * 60);
        finish(&mut scheduler);
        assert_eq!(world.number("SELECT pruned FROM seasons WHERE id = 3"), 1);
        let matches = world.number("SELECT count(*) FROM matches WHERE season_id = 3");
        assert!((60..=120).contains(&matches), "{matches}");
        let fewest = "SELECT min(n) FROM (SELECT count(*) n FROM fighters GROUP BY warrior_id
            HAVING warrior_id IN (SELECT id FROM warriors WHERE season_id = 3 AND active = 1))";
        assert_eq!(world.number(fewest), KEPT as i64);
    }

    #[test]
    fn matches_of_another_simulator_are_played_again() {
        let world = world(&[DUD, LOOP, LOOP]);
        finish(&mut world.scheduler());
        let first = world.standings("live");
        world
            .conn
            .execute("UPDATE matches SET engine = engine + 1", [])
            .unwrap();
        finish(&mut world.scheduler());
        assert_eq!(world.standings("live"), first);
        let old = format!("SELECT count(*) FROM matches WHERE engine <> {ENGINE_VERSION}");
        assert_eq!(
            (
                world.number(&old),
                world.number("SELECT count(*) FROM matches")
            ),
            (0, 30)
        );
    }

    #[test]
    fn old_copies_of_the_database_go() {
        let world = world(&[]);
        let copy = world.dir.path().join("t.db.before-002");
        std::fs::write(&copy, "").unwrap();
        let mut scheduler = world.scheduler();
        world.clock.advance(-NOW);
        scheduler.step().unwrap();
        assert!(copy.exists());
        world.clock.advance(NOW * 10);
        scheduler.step().unwrap();
        assert!(!copy.exists());
    }
}
