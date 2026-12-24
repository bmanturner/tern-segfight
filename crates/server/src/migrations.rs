//! Changes to the layout of the database.
//!
//! The layout is what the files in `migrations/` make when they run in order. A new database gets
//! all of them, an old one those it has not had, when the server starts. To change the layout, add
//! `migrations/003-what-it-does.sql` and its name in [`ALL`]. Never change a file that is on main:
//! the live server has run it and will not run it again. `scripts/check.sh` looks out for that.
//!
//! All that is due runs in one transaction, with foreign keys off until the end. For what `ALTER
//! TABLE` cannot do:
//!
//! 1. Drop the views; SQLite renames nothing while a view names a table that is missing.
//! 2. Make a new table, copy the rows, drop the old table, rename the new one.
//! 3. Make the old table's indexes again, which went with it, and the views.
//!
//! Then add rows with new ids, if any, in a file after that one: a table made anew only knows which
//! ids were used before once its file is done.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior, params};

#[derive(Clone, Copy)]
struct Migration {
    name: &'static str,
    sql: &'static str,
}

macro_rules! migrations {
    ($($name:literal),+ $(,)?) => {
        &[$(Migration {
            name: $name,
            sql: include_str!(concat!("../migrations/", $name, ".sql")),
        }),+]
    };
}

/// Each makes the layout with its number out of the one before.
const ALL: &[Migration] = migrations!["002-start"];

/// The layout of the first migration. Nothing older ever held real players.
const FIRST: i64 = 2;

/// The layout this server works with.
pub const LATEST: i64 = latest(ALL);

const fn latest(all: &[Migration]) -> i64 {
    FIRST + all.len() as i64 - 1
}

/// How long the copy from before a migration stays: as long as Fly keeps its snapshots. Players who
/// have deleted their account since are still in it.
const KEEP: i64 = 7 * 24 * 60 * 60;

pub fn version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Brings an old or empty database to the latest layout: completely or not at all. Leaves alone what
/// is newer or not ours.
pub fn upgrade(conn: &mut Connection, path: &Path, now: i64) -> Result<(), String> {
    upgrade_with(ALL, conn, path, now)
}

fn upgrade_with(
    all: &[Migration],
    conn: &mut Connection,
    path: &Path,
    now: i64,
) -> Result<(), String> {
    let broken = |error: rusqlite::Error| format!("cannot upgrade {}: {error}", path.display());
    // SQLite ignores this inside a transaction. With them on, dropping a table to replace it would
    // delete the rows that point at it.
    conn.pragma_update(None, "foreign_keys", false)
        .map_err(broken)?;
    // Set while a migration's own statements run. The hook cannot come and go inside a transaction.
    let confined = Arc::new(AtomicBool::new(false));
    let hook = confined.clone();
    conn.authorizer(Some(move |context: AuthContext| {
        if hook.load(Ordering::Relaxed) {
            allowed(&context)
        } else {
            Authorization::Allow
        }
    }))
    .map_err(broken)?;
    let result = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(broken)
        .and_then(|tx| upgrade_in(tx, all, path, now, &confined));
    conn.authorizer(None::<fn(AuthContext) -> Authorization>)
        .map_err(broken)?;
    conn.pragma_update(None, "foreign_keys", true)
        .map_err(broken)?;
    result
}

/// Nobody else can write from before the copy until everything is done.
fn upgrade_in(
    tx: Transaction,
    all: &[Migration],
    path: &Path,
    now: i64,
    confined: &AtomicBool,
) -> Result<(), String> {
    let broken = |error: rusqlite::Error| format!("cannot upgrade {}: {error}", path.display());
    let from = version(&tx).map_err(broken)?;
    let latest = latest(all);
    let had = match from {
        0 if is_empty(&tx).map_err(broken)? => 0,
        FIRST.. => from - FIRST + 1,
        _ => return Ok(()),
    };
    let Some(due) = all.get(had as usize..).filter(|due| !due.is_empty()) else {
        return Ok(());
    };
    let copy = path.with_file_name({
        let mut name = copies(path);
        name.push(format!("{latest:03}"));
        name
    });
    let result = if from == 0 {
        Ok(())
    } else {
        make_copy(path, &copy, now)
            .map_err(|error| format!("cannot copy {} first: {error}", path.display()))
    };
    if let Err(error) = result.and_then(|()| run(due, &tx, latest, confined)) {
        // Nothing has changed, so there is nothing to go back to.
        if from != 0
            && let Err(error) = remove(&copy)
        {
            eprintln!("database: cannot delete {}: {error}", copy.display());
        }
        return Err(error);
    }
    // If this fails, some of it may be on the disk all the same, so the copy stays.
    tx.commit().map_err(broken)?;
    if from != 0 {
        eprintln!(
            "database: went from layout {from} to {latest}; {} is as it was before",
            copy.display()
        );
    }
    Ok(())
}

fn is_empty(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(!conn.prepare("SELECT 1 FROM sqlite_schema")?.exists([])?)
}

fn run(
    due: &[Migration],
    tx: &Transaction,
    latest: i64,
    confined: &AtomicBool,
) -> Result<(), String> {
    let broken = |error: rusqlite::Error| format!("cannot upgrade the database: {error}");
    for Migration { name, sql } in due {
        let used = highest_ids(tx).map_err(broken)?;
        confined.store(true, Ordering::Relaxed);
        let result = tx.execute_batch(sql);
        confined.store(false, Ordering::Relaxed);
        result.map_err(|error| format!("migration {name} failed: {error}"))?;
        keep_highest_ids(tx, &used).map_err(broken)?;
    }
    let loose = tx
        .prepare("PRAGMA foreign_key_check")
        .and_then(|mut check| check.exists([]))
        .map_err(broken)?;
    if loose {
        return Err("after the migrations some rows point at rows that are missing".into());
    }
    tx.pragma_update(None, "user_version", latest)
        .map_err(broken)
}

/// Keeps a migration inside the transaction and away from the connection's settings.
fn allowed(context: &AuthContext) -> Authorization {
    match context.action {
        AuthAction::Transaction { .. }
        | AuthAction::Savepoint { .. }
        | AuthAction::Attach { .. }
        | AuthAction::Detach { .. } => Authorization::Deny,
        // SQLite itself uses this one to add a column with a condition.
        AuthAction::Pragma { pragma_name, .. } if pragma_name != "quick_check" => {
            Authorization::Deny
        }
        _ => Authorization::Allow,
    }
}

/// The highest id each table with AUTOINCREMENT has ever given out. Matches are looked up by theirs,
/// so none may come twice, even if its row is gone.
fn highest_ids(conn: &Connection) -> rusqlite::Result<Vec<(String, i64)>> {
    if !conn
        .prepare("SELECT 1 FROM sqlite_schema WHERE name = 'sqlite_sequence'")?
        .exists([])?
    {
        return Ok(Vec::new());
    }
    conn.prepare("SELECT name, seq FROM sqlite_sequence")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// A table made anew counts from the rows it was given; this puts the numbers back.
fn keep_highest_ids(conn: &Connection, used: &[(String, i64)]) -> rusqlite::Result<()> {
    for (table, id) in used {
        conn.execute(
            "UPDATE sqlite_sequence SET seq = max(seq, ?2) WHERE name = ?1",
            params![table, id],
        )?;
    }
    Ok(())
}

/// What the names of all copies of a database begin with. A number follows.
fn copies(path: &Path) -> OsString {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".before-");
    name
}

/// Copies the database, safely on the disk. One that a crash left behind is worth nothing: the
/// upgrade it was for never happened.
fn make_copy(path: &Path, copy: &Path, now: i64) -> Result<(), String> {
    // The upgrade's own connection cannot do this inside its transaction.
    let conn = read_only(path).map_err(|error| error.to_string())?;
    copy_to(&conn, copy)?;
    File::options()
        .write(true)
        .open(copy)
        .and_then(|file| {
            file.set_modified(UNIX_EPOCH + Duration::from_secs(now.max(0) as u64))?;
            file.sync_all()
        })
        .map_err(|error| error.to_string())
}

fn read_only(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    Ok(conn)
}

/// Writes all of a database to a new file, in the place of any that is there.
fn copy_to(conn: &Connection, copy: &Path) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    remove(copy).map_err(text)?;
    conn.execute("VACUUM INTO ?1", [copy.to_string_lossy()])
        .map_err(|error| error.to_string())?;
    File::open(copy)
        .and_then(|file| file.sync_all())
        .and_then(|()| sync_folder(copy))
        .map_err(text)
}

fn sync_folder(file: &Path) -> io::Result<()> {
    File::open(folder(file))?.sync_all()
}

/// The file beside the database that takes its place when the server starts.
fn waiting(path: &Path, more: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".restore");
    name.push(more);
    path.with_file_name(name)
}

/// Has the server go back to the copy from before a migration when it next starts. Not now: what the
/// running server has in its memory belongs to the database it has open.
pub fn restore(
    path: &Path,
    number: &str,
    check: impl FnOnce(&Connection) -> Result<(), String>,
) -> Result<(), String> {
    let mut name = copies(path);
    name.push(number);
    let copy = path.with_file_name(name);
    let broken = |error: rusqlite::Error| format!("cannot use {}: {error}", copy.display());
    let conn = read_only(&copy).map_err(broken)?;
    if !(FIRST..=LATEST).contains(&version(&conn).map_err(broken)?) {
        return Err(format!("this server cannot use {}", copy.display()));
    }
    check(&conn)?;
    let part = waiting(path, ".part");
    copy_to(&conn, &part)
        .and_then(|()| {
            fs::rename(&part, waiting(path, ""))
                .and_then(|()| sync_folder(path))
                .map_err(|error| error.to_string())
        })
        .inspect_err(|_| drop(remove(&part)))
}

/// Puts the database that is waiting, if any, in the place of the other. Nobody may have it open.
pub fn take_restored(path: &Path) -> Result<(), String> {
    let restored = waiting(path, "");
    let swap = || -> io::Result<bool> {
        // Of a restore that was cut short.
        remove(&waiting(path, ".part"))?;
        if !restored.try_exists()? {
            return Ok(false);
        }
        // What is there now goes only for something whole.
        let whole = read_only(&restored).and_then(|conn| {
            conn.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
        });
        if !whole.is_ok_and(|answer| answer == "ok") {
            eprintln!("database: the copy that was waiting is damaged, so nothing changes");
            remove(&restored)?;
            return Ok(false);
        }
        // These belong to the database that goes. If this ends half way, the next start does it all.
        for more in ["-wal", "-shm"] {
            let mut name = path.file_name().unwrap_or_default().to_owned();
            name.push(more);
            remove(&path.with_file_name(name))?;
        }
        sync_folder(path)?;
        fs::rename(&restored, path)?;
        sync_folder(path)?;
        Ok(true)
    };
    if swap().map_err(|error| format!("cannot restore {}: {error}", path.display()))? {
        eprintln!("database: went back to the copy that was waiting");
    }
    Ok(())
}

fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn folder(path: &Path) -> &Path {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Deletes copies that have been kept long enough.
pub fn drop_old_copies(path: &Path, now: i64) {
    let old = |copy: &PathBuf| {
        let made = fs::metadata(copy).and_then(|data| data.modified());
        made.is_ok_and(|made| {
            let made = made.duration_since(UNIX_EPOCH).unwrap_or_default();
            made.as_secs() as i64 <= now - KEEP
        })
    };
    for copy in all_copies(path).into_iter().filter(old) {
        if let Err(error) = remove(&copy) {
            eprintln!("database: cannot delete {}: {error}", copy.display());
        }
    }
}

fn all_copies(path: &Path) -> Vec<PathBuf> {
    let prefix = copies(path);
    let is_copy = |entry: &fs::DirEntry| {
        entry
            .file_name()
            .as_encoded_bytes()
            .strip_prefix(prefix.as_encoded_bytes())
            .is_some_and(|number| !number.is_empty() && number.iter().all(u8::is_ascii_digit))
    };
    fs::read_dir(folder(path))
        .into_iter()
        .flatten()
        .flatten()
        .filter(is_copy)
        .map(|entry| entry.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::db;

    const NOW: i64 = 1_798_027_200;

    #[test]
    fn every_file_is_used_and_has_the_right_number() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
        let mut files: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        let used: Vec<String> = ALL
            .iter()
            .map(|migration| format!("{}.sql", migration.name))
            .collect();
        assert_eq!(files, used);
        for (number, migration) in (FIRST..).zip(ALL) {
            assert!(migration.name.starts_with(&format!("{number:03}-")));
        }
    }

    const START: Migration = Migration {
        name: "002-start",
        sql: "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL) STRICT;
              CREATE TABLE pets (
                  name TEXT NOT NULL,
                  owner INTEGER NOT NULL REFERENCES people (id) ON DELETE CASCADE
              ) STRICT;
              CREATE VIEW owned AS
                  SELECT p.name AS pet, o.name AS owner FROM pets p JOIN people o ON o.id = p.owner;",
    };
    /// Replaces a table that others point at, in the way described at the top.
    const REPLACE: Migration = Migration {
        name: "003-replace",
        sql: "DROP VIEW owned;
              CREATE TABLE people_new (
                  id INTEGER PRIMARY KEY,
                  name TEXT NOT NULL CHECK (name <> ''),
                  town TEXT NOT NULL
              ) STRICT;
              INSERT INTO people_new SELECT id, name, 'Bath' FROM people;
              DROP TABLE people;
              ALTER TABLE people_new RENAME TO people;
              CREATE VIEW owned AS
                  SELECT p.name AS pet, o.name AS owner, o.town FROM pets p JOIN people o ON o.id = p.owner;",
    };
    const ADD: Migration = Migration {
        name: "004-add",
        sql: "ALTER TABLE pets ADD COLUMN age INTEGER NOT NULL DEFAULT 1;",
    };

    /// A folder with a database of the first layout and two pets.
    fn old() -> (TempDir, PathBuf, Connection) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("t.db");
        let mut conn = db::connect(&path, true).unwrap();
        upgrade_with(&[START], &mut conn, &path, NOW).unwrap();
        conn.execute_batch(
            "INSERT INTO people VALUES (7, 'Ann');
             INSERT INTO pets VALUES ('Rex', 7), ('Tom', 7);",
        )
        .unwrap();
        (dir, path, conn)
    }

    fn files(dir: &TempDir) -> Vec<String> {
        let mut files: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.ends_with("-wal") && !name.ends_with("-shm"))
            .collect();
        files.sort();
        files
    }

    fn number(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn an_old_database_gets_what_it_has_not_had() {
        let (dir, path, mut conn) = old();
        assert_eq!(files(&dir), ["t.db"]);
        upgrade_with(&[START, REPLACE, ADD], &mut conn, &path, NOW).unwrap();
        assert_eq!(version(&conn).unwrap(), 4);
        // Replacing the owners did not take their pets away.
        let pets = "SELECT count(*) FROM owned JOIN pets ON name = pet
                    WHERE owned.owner = 'Ann' AND town = 'Bath' AND age = 1";
        assert_eq!(number(&conn, pets), 2);
        // Foreign keys work again.
        assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
        conn.execute("INSERT INTO pets VALUES ('Stray', 8, 1)", [])
            .unwrap_err();

        assert_eq!(files(&dir), ["t.db", "t.db.before-004"]);
        let copy = Connection::open(dir.path().join("t.db.before-004")).unwrap();
        assert_eq!(version(&copy).unwrap(), 2);
        assert_eq!(number(&copy, "SELECT count(*) FROM owned"), 2);

        // A new database ends up the same.
        let new = dir.path().join("new.db");
        let mut new_conn = db::connect(&new, true).unwrap();
        upgrade_with(&[START, REPLACE, ADD], &mut new_conn, &new, NOW).unwrap();
        let layout = |conn: &Connection| -> Vec<String> {
            conn.prepare("SELECT coalesce(sql, name) FROM sqlite_schema ORDER BY name")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(layout(&conn), layout(&new_conn));

        // The second start has nothing to do.
        fs::remove_file(dir.path().join("t.db.before-004")).unwrap();
        upgrade_with(&[START, REPLACE, ADD], &mut conn, &path, NOW).unwrap();
        assert_eq!(files(&dir), ["new.db", "t.db"]);
    }

    /// The layout and all the pets, as text.
    fn everything(conn: &Connection) -> Vec<String> {
        [
            "SELECT coalesce(sql, name) FROM sqlite_schema ORDER BY name",
            "SELECT name || owner FROM pets",
        ]
        .iter()
        .flat_map(|sql| {
            let mut statement = conn.prepare(sql).unwrap();
            let rows = statement.query_map([], |row| row.get(0)).unwrap();
            rows.collect::<Result<Vec<_>, _>>().unwrap()
        })
        .collect()
    }

    #[test]
    fn a_failed_upgrade_changes_nothing() {
        for (sql, why) in [
            ("ALTER TABLE nowhere ADD COLUMN x;", "no such table"),
            ("DELETE FROM people;", "point at rows that are missing"),
            ("COMMIT;", "not authorized"),
            ("END; BEGIN;", "not authorized"),
            ("ROLLBACK;", "not authorized"),
            ("SAVEPOINT x;", "not authorized"),
            ("ATTACH ':memory:' AS x;", "not authorized"),
            ("PRAGMA synchronous = OFF;", "not authorized"),
        ] {
            let (dir, path, mut conn) = old();
            let before = everything(&conn);
            let bad = Migration {
                name: "004-bad",
                sql,
            };
            let error = upgrade_with(&[START, REPLACE, bad], &mut conn, &path, NOW).unwrap_err();
            assert!(error.contains(why), "{error}");
            assert_eq!(version(&conn).unwrap(), 2);
            assert_eq!(everything(&conn), before, "{sql}");
            assert_eq!(number(&conn, "PRAGMA foreign_keys"), 1);
            assert_eq!(files(&dir), ["t.db"]);
        }
    }

    #[test]
    fn a_condition_can_come_with_a_new_column() {
        let (_dir, path, mut conn) = old();
        let add = Migration {
            name: "003-add",
            sql: "ALTER TABLE pets ADD COLUMN legs INTEGER NOT NULL DEFAULT 4 CHECK (legs >= 0);",
        };
        upgrade_with(&[START, add], &mut conn, &path, NOW).unwrap();
        assert_eq!(number(&conn, "SELECT sum(legs) FROM pets"), 8);
    }

    #[test]
    fn without_a_copy_there_is_no_upgrade() {
        let (dir, path, mut conn) = old();
        let before = everything(&conn);
        // Something that cannot be deleted is in the way.
        fs::create_dir_all(dir.path().join("t.db.before-003/x")).unwrap();
        let error = upgrade_with(&[START, REPLACE], &mut conn, &path, NOW).unwrap_err();
        assert!(error.contains("cannot copy"), "{error}");
        assert_eq!(everything(&conn), before);
    }

    #[test]
    fn a_table_made_anew_goes_on_counting() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("t.db");
        let mut conn = db::connect(&path, true).unwrap();
        let start = Migration {
            name: "002-start",
            sql: "CREATE TABLE a (id INTEGER PRIMARY KEY AUTOINCREMENT, x);
                  CREATE TABLE b (id INTEGER PRIMARY KEY AUTOINCREMENT, x);
                  CREATE TABLE c (id INTEGER PRIMARY KEY AUTOINCREMENT, x);
                  INSERT INTO a (x) VALUES (1), (2), (3); DELETE FROM a WHERE id > 1;
                  INSERT INTO b (x) VALUES (1), (2); DELETE FROM b;
                  INSERT INTO c (x) VALUES (1);",
        };
        let anew = Migration {
            name: "003-anew",
            sql: "CREATE TABLE n (id INTEGER PRIMARY KEY AUTOINCREMENT, x);
                  INSERT INTO n SELECT * FROM a; DROP TABLE a; ALTER TABLE n RENAME TO a;
                  CREATE TABLE n (id INTEGER PRIMARY KEY AUTOINCREMENT, x);
                  INSERT INTO n SELECT * FROM b; DROP TABLE b; ALTER TABLE n RENAME TO b;
                  DROP TABLE c;",
        };
        let add = Migration {
            name: "004-add",
            sql: "INSERT INTO a (x) VALUES (9); INSERT INTO b (x) VALUES (9);",
        };
        upgrade_with(&[start], &mut conn, &path, NOW).unwrap();
        upgrade_with(&[start, anew, add], &mut conn, &path, NOW).unwrap();
        assert_eq!(number(&conn, "SELECT max(id) FROM a"), 4);
        assert_eq!(number(&conn, "SELECT max(id) FROM b"), 3);
        assert_eq!(number(&conn, "SELECT count(*) FROM sqlite_sequence"), 2);
    }

    #[test]
    fn a_crash_between_copy_and_upgrade_is_no_obstacle() {
        let (dir, path, mut conn) = old();
        fs::write(dir.path().join("t.db.before-003"), "half a cop").unwrap();
        upgrade_with(&[START, REPLACE], &mut conn, &path, NOW).unwrap();
        let copy = Connection::open(dir.path().join("t.db.before-003")).unwrap();
        assert_eq!(number(&copy, "SELECT count(*) FROM owned"), 2);
    }

    #[test]
    fn a_damaged_copy_does_not_take_the_place_of_the_database() {
        let (dir, path, conn) = old();
        drop(conn);
        for more in ["", ".part"] {
            fs::write(waiting(&path, more), "half a cop").unwrap();
        }
        take_restored(&path).unwrap();
        assert_eq!(files(&dir), ["t.db"]);
        let conn = db::connect(&path, false).unwrap();
        assert_eq!(number(&conn, "SELECT count(*) FROM owned"), 2);
    }

    #[test]
    fn copies_go_after_a_week() {
        let (dir, path, mut conn) = old();
        upgrade_with(&[START, REPLACE], &mut conn, &path, NOW).unwrap();
        // Neither somebody's own copy nor one that cannot be deleted is in the way.
        fs::write(dir.path().join("t.db.before-lunch"), "").unwrap();
        fs::create_dir(dir.path().join("t.db.before-001")).unwrap();
        drop_old_copies(&path, NOW + KEEP - 1);
        assert!(files(&dir).contains(&"t.db.before-003".to_string()));
        // By then the clock of this computer, which made the others, is far behind.
        drop_old_copies(&path, NOW + KEEP * 1000);
        assert_eq!(
            files(&dir),
            ["t.db", "t.db.before-001", "t.db.before-lunch"]
        );
    }

    #[test]
    fn a_newer_database_is_refused_and_an_older_one_waits_for_the_server() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("t.db");
        drop(db::open_or_create(&path, NOW).unwrap());
        for (version, why) in [
            (LATEST + 1, "newer version"),
            (1, "older version"),
            (0, "not a Segfight database"),
        ] {
            let conn = db::connect(&path, false).unwrap();
            conn.pragma_update(None, "user_version", version).unwrap();
            drop(conn);
            let error = db::open(&path).unwrap_err();
            assert!(error.contains(why), "{error}");
            let error = db::open_or_create(&path, NOW).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }
}
