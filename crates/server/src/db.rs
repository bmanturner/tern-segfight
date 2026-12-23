//! The database file.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};

use crate::clock::Clock;
use crate::keys;
use crate::seasons;
use crate::settings::House;

const SCHEMA_VERSION: i64 = 2;

/// Opens the database, creating it if `create` says so.
pub fn open(path: &Path, create: bool) -> Result<Connection, String> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let broken = |error: rusqlite::Error| format!("cannot open {}: {error}", path.display());
    let mut conn = Connection::open_with_flags(path, flags).map_err(broken)?;
    prepare(&mut conn, create).map_err(broken)?;
    match conn.pragma_query_value(None, "user_version", |row| row.get(0)) {
        Ok(SCHEMA_VERSION) => Ok(conn),
        Ok(0) => Err(format!("{} is not a Segfight database", path.display())),
        Ok(_) => Err(format!(
            "{} was made by another version of Segfight",
            path.display()
        )),
        Err(error) => Err(broken(error)),
    }
}

fn prepare(conn: &mut Connection, create: bool) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // Deleted names and ids are overwritten, not just forgotten.
    conn.pragma_update(None, "secure_delete", true)?;
    if create {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            tx.execute_batch(include_str!("schema.sql"))?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
    }
    Ok(())
}

pub fn get_meta(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
        row.get(0)
    })
    .optional()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// Refuses a secret other than the one the server first ran with: it would not recognise anybody
/// who is blocked.
pub fn check_secret(conn: &Connection, secret: &str) -> Result<(), String> {
    match get_meta(conn, "secret") {
        Ok(Some(known)) if known == keys::fingerprint(secret) => Ok(()),
        Ok(_) => Err("SEGFIGHT_SECRET is not the one this database belongs to. \
             Use the one the server was first started with."
            .into()),
        Err(error) => Err(format!("the database failed: {error}")),
    }
}

/// The connection all requests share. The scheduler has its own.
pub struct Db {
    conn: Mutex<Connection>,
    clock: Clock,
    house: House,
}

impl Db {
    pub fn new(conn: Connection, clock: Clock, house: House) -> Db {
        Db {
            conn: Mutex::new(conn),
            clock,
            house,
        }
    }

    /// Runs `work` on one consistent state of the database, given the time.
    pub fn read<T, E: From<rusqlite::Error>>(
        &self,
        work: impl FnOnce(&Transaction, i64) -> Result<T, E>,
    ) -> Result<T, E> {
        self.run(TransactionBehavior::Deferred, work)
    }

    /// The same for changes: all of them happen, or none if `work` fails.
    pub fn write<T, E: From<rusqlite::Error>>(
        &self,
        work: impl FnOnce(&Transaction, i64) -> Result<T, E>,
    ) -> Result<T, E> {
        self.run(TransactionBehavior::Immediate, work)
    }

    fn run<T, E: From<rusqlite::Error>>(
        &self,
        behavior: TransactionBehavior,
        work: impl FnOnce(&Transaction, i64) -> Result<T, E>,
    ) -> Result<T, E> {
        // A panic while it was locked rolled its transaction back, so the connection is still good.
        let mut conn = self.conn.lock().unwrap_or_else(PoisonError::into_inner);
        // Nobody is shown a week that is over, even while the scheduler is busy.
        seasons::change_week_if_due(&mut conn, self.house, self.clock.now())?;
        let tx = conn.transaction_with_behavior(behavior)?;
        let result = work(&tx, self.clock.now())?;
        tx.commit()?;
        Ok(result)
    }
}
