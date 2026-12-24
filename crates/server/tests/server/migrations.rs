use serde_json::json;

use super::*;

const LAYOUT: &str = include_str!("../../migrations/002-start.sql");
const ROWS: &str = include_str!("layout-2.sql");
const ANN: &str = "sgf_c7008949c147045686e1c8c0d79b34cc62cdb7f53ddbce8eac54c3e6fc00c8fa";

/// Every migration there will ever be runs here on a database with something in every table.
#[test]
fn a_database_from_launch_still_works() {
    let mut world = world();
    world.stop();
    std::fs::remove_file(&world.settings.db).unwrap();
    let conn = Connection::open(&world.settings.db).unwrap();
    conn.execute_batch(LAYOUT).unwrap();
    // The rows are in the order of the tables' names, not of who needs whom.
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    conn.execute_batch(&format!("BEGIN; {ROWS} COMMIT;"))
        .unwrap();
    conn.pragma_update(None, "user_version", 2).unwrap();
    drop(conn);
    world.clock.advance(3600);
    world.start();

    let layout: i64 = world.sql("PRAGMA user_version");
    let copy = world.path(&format!("segfight.db.before-{layout:03}"));
    assert_eq!(copy.exists(), layout > 2);
    let report = world
        .admin(&["check-db", world.settings.db.to_str().unwrap()])
        .unwrap();
    assert!(report.contains("\nplayers\t4\n"), "{report}");

    let names = |season: &str| -> Vec<(String, String)> {
        let mut names: Vec<_> = (world.played(season).iter())
            .filter(|row| row["house"] != true)
            .map(|row| {
                let text = |key: &str| row[key].as_str().unwrap().to_string();
                (text("name"), text("player"))
            })
            .collect();
        names.sort();
        names
    };
    let pair = |name: &str, player: &str| (name.to_string(), player.to_string());
    let lizard = pair("Lizard", "deleted player");
    let paper = pair("Paper", "ann");
    let scissors = pair("Scissors", "cleo");
    let stone = pair("Stone", "hidden name");
    assert_eq!(
        names("week-1"),
        [&lizard, &paper, &scissors, &stone].map(Clone::clone)
    );
    assert_eq!(names("week-2"), [pair("Paper 2", "ann")]);
    assert_eq!(names("classic"), [lizard, paper, stone]);

    assert_eq!(world.me(ANN).status, 200);
    world.enter(ANN, "classic", "Paper 3", LOOP);
    assert_eq!(world.sign_in(1, "ann")["status"], "done");
    assert_eq!(world.sign_in(3, "cleo"), json!({"status": "not_allowed"}));
    assert_eq!(world.sign_in(4, "dan")["status"], "deleted");
    world.played("classic");
}
