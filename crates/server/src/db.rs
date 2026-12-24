//! The database file.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};

use crate::clock::Clock;
use crate::keys;
use crate::migrations;
use crate::seasons;
use crate::settings::House;

/// Opens the server's database: makes it if there is none, goes back to a
/// copy if an admin wants that, and brings an old one up to date.
pub fn open_or_create(path: &Path, now: i64) -> Result<Connection, String> {
    migrations::take_restored(path)?;
    let mut conn = connect(path, true)?;
    migrations::upgrade(&mut conn, path, now)?;
    check(conn, path)
}

/// Opens a database that is there and up to date.
pub fn open(path: &Path) -> Result<Connection, String> {
    check(connect(path, false)?, path)
}

fn check(conn: Connection, path: &Path) -> Result<Connection, String> {
    let path = path.display();
    match migrations::version(&conn) {
        Ok(migrations::LATEST) => Ok(conn),
        Ok(0) => Err(format!("{path} is not a Segfight database")),
        Ok(version) if version > migrations::LATEST => Err(format!(
            "{path} belongs to a newer version of Segfight (layout {version}, not {})",
            migrations::LATEST
        )),
        Ok(version) => Err(format!(
            "{path} is from an older version of Segfight (layout {version}, not {}); \
             the server upgrades it when it starts",
            migrations::LATEST
        )),
        Err(error) => Err(format!("cannot open {path}: {error}")),
    }
}

/// Opens the file, whatever is in it.
pub fn connect(path: &Path, create: bool) -> Result<Connection, String> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let open = || -> rusqlite::Result<Connection> {
        let conn = Connection::open_with_flags(path, flags)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        // Deleted names and ids are overwritten, not just forgotten.
        conn.pragma_update(None, "secure_delete", true)?;
        Ok(conn)
    };
    open().map_err(|error| format!("cannot open {}: {error}", path.display()))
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
