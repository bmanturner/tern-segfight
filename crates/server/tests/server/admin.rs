use std::process::Command;

use serde_json::json;

use super::*;

#[test]
fn clearing_the_test_data() {
    let world = world_at(Clock::system().now());
    for (id, name) in [(1, "anna"), (2, "bob")] {
        let token = world.token(id, name);
        world.enter(&token, "classic", "First", DUD);
        world.enter(&token, "classic", "Second", LOOP);
        world.enter(&token, "weekly", "Weekly", DUD);
    }
    world.admin(&["next-week"]).unwrap();
    let house = |standings: Vec<Value>| -> Vec<Value> {
        standings
            .into_iter()
            .filter(|row| row["house"] == true)
            .map(|r| r["warrior"].clone())
            .collect()
    };
    let mut before = house(world.played("classic"));
    world.admin(&["clear-test-data"]).unwrap_err();
    world.admin(&["clear-test-data", "--yes"]).unwrap();

    // Without a restart the house warriors begin again, among themselves.
    let after = wait_for(|| {
        let now = world.played("classic");
        let matches = |row: &Value| {
            ["wins", "losses", "ties"]
                .iter()
                .map(|key| row[key].as_u64().unwrap())
                .sum::<u64>()
        };
        now.iter()
            .all(|row| matches(row) == (now.len() as u64 - 1) * 10)
            .then_some(now)
    });
    let mut after = house(after);
    before.sort_by_key(Value::as_i64);
    after.sort_by_key(Value::as_i64);
    assert_eq!(after, before);
    let ladders = world.read("/v1/ladders");
    assert_eq!(ladders["past_weeks"].as_array().unwrap().len(), 0);
    // The weeks begin at the beginning.
    let week = &ladders["ladders"][2];
    let first = &segfight_core::rulesets::weekly()[0];
    assert_eq!(
        (&week["id"], &week["rules"]["id"]),
        (&json!("week-1"), &json!(first.id))
    );
    assert!(!world.played("week-1").is_empty());
    let left = "SELECT (SELECT count(*) FROM players) + (SELECT count(*) FROM tokens)
        + (SELECT count(*) FROM warriors WHERE player_id IS NOT NULL OR active = 0)
        + (SELECT count(*) FROM final_standings)";
    assert_eq!(world.sql::<i64>(left), 0);
}

#[test]
fn a_backup_while_matches_run() {
    let world = world();
    for name in ["Anna", "Bob", "Carl", "Dora"] {
        world.enter(&world.test_account(name), "classic", name, LOOP);
    }
    // Copies are sound at any point of it.
    let mut copies = 0;
    while copies == 0
        || world
            .standings("classic")
            .iter()
            .any(|row| row["to_play"] != 0)
    {
        copies += 1;
        let copy = world.path(&format!("copy-{copies}.db"));
        world.admin(&["backup", copy.to_str().unwrap()]).unwrap();
        world.admin(&["check-db", copy.to_str().unwrap()]).unwrap();
    }
    let copy = world.path("copy-1.db");
    let copy = copy.to_str().unwrap();
    assert!(
        world
            .admin(&["backup", copy])
            .unwrap_err()
            .contains("cannot write the copy")
    );
    let before = std::fs::read(copy).unwrap();
    let report = world.admin(&["check-db", copy]).unwrap();
    assert!(
        report.contains("sound") && report.contains("\nplayers\t4\n"),
        "{report}"
    );
    assert!(
        report.contains("classic (Classic)") && report.contains("\tCarl\tCarl\n"),
        "{report}"
    );
    assert_eq!(std::fs::read(copy).unwrap(), before);

    // A copy that lost something is found out.
    let mut damaged = before;
    let half = damaged.len() / 2;
    damaged[half..half + 8192].fill(0x55);
    std::fs::write(world.path("damaged.db"), damaged).unwrap();
    world
        .admin(&["check-db", world.path("damaged.db").to_str().unwrap()])
        .unwrap_err();
    world
        .admin(&["check-db", "/nowhere/at/all.db"])
        .unwrap_err();
}

#[test]
fn the_server_goes_back_to_a_copy_when_it_starts() {
    let mut world = world();
    let anna = world.token(1, "anna");
    let copy = world.path("segfight.db.before-002");
    world.admin(&["backup", copy.to_str().unwrap()]).unwrap();
    let bob = world.token(2, "bob");
    world.enter(&bob, "classic", "Late", LOOP);

    let mut damaged = std::fs::read(&copy).unwrap();
    let half = damaged.len() / 2;
    damaged[half..half + 8192].fill(0x55);
    std::fs::write(world.path("segfight.db.before-003"), damaged).unwrap();
    world.admin(&["restore", "002"]).unwrap_err();
    world.admin(&["restore", "003", "--yes"]).unwrap_err();
    world.admin(&["restore", "004", "--yes"]).unwrap_err();
    let other = "another secret of more than 32 letters";
    (world.admin_with(&["restore", "002", "--yes"], SignIn::Open, other)).unwrap_err();
    world.restart();
    assert_eq!(world.me(&bob).status, 200);

    world.admin(&["restore", "002", "--yes"]).unwrap();
    // It is on its way, whatever becomes of the copy.
    std::fs::remove_file(copy).unwrap();
    assert_eq!(world.me(&bob).status, 200);
    world.restart();
    assert_eq!(world.me(&anna).status, 200);
    world.me(&bob).fails(401, "signed_out");
    world.enter(&anna, "classic", "Paper", LOOP);
    assert_eq!(world.played("classic").len(), HOUSE.len() + 1);
    // Only once.
    world.restart();
    assert_eq!(world.played("classic").len(), HOUSE.len() + 1);
    let db = world.settings.db.to_str().unwrap();
    world.admin(&["check-db", db]).unwrap();
}

#[test]
fn lists() {
    let world = world();
    world.enter(&world.token(1, "octocat"), "classic", "Paper", DUD);
    let players = world.admin(&["list", "players"]).unwrap();
    assert_eq!(players, "id\tname\tgithub id\tmarks\n1\toctocat\t1\t\n");
    world.admin(&["block", "1"]).unwrap();
    assert!(
        world
            .admin(&["list", "players"])
            .unwrap()
            .ends_with("\tblocked\n")
    );
    assert!(
        world
            .admin(&["list", "warriors"])
            .unwrap()
            .contains("\tclassic\t1\tPaper\t\n")
    );
    assert!(
        world
            .admin(&["list", "seasons"])
            .unwrap()
            .contains("week-1\t")
    );
    assert!(
        world
            .admin(&["dance"])
            .unwrap_err()
            .contains("admin next-week")
    );
}

#[test]
fn the_commands_take_their_settings_from_the_environment() {
    let world = world();
    let run = |args: &[&str], settings: &[(&str, &str)]| {
        Command::new(env!("CARGO_BIN_EXE_segfight-server"))
            .env_clear()
            .envs(settings.iter().copied())
            .args(args)
            .output()
            .unwrap()
    };
    let db = ("SEGFIGHT_DB", world.settings.db.to_str().unwrap());
    let account = ["admin", "test-account", "Anna"];
    let made = run(&account, &[db]);
    assert!(made.status.success());
    let token = String::from_utf8(made.stdout).unwrap();
    assert_eq!(world.me(token.trim()).json["player"]["name"], "Anna");
    for (settings, complaint) in [
        (vec![], "SEGFIGHT_DB must"),
        (
            vec![db, ("SEGFIGHT_SIGN_IN", "open")],
            "while sign-in is limited",
        ),
        (
            vec![db, ("SEGFIGHT_SIGN_IN", "ajar")],
            "SEGFIGHT_SIGN_IN must",
        ),
    ] {
        let failed = run(&account, &settings);
        assert_eq!(failed.status.code(), Some(1));
        assert!(
            String::from_utf8(failed.stderr)
                .unwrap()
                .contains(complaint)
        );
    }
    let failed = run(&["serve"], &[db]);
    assert!(
        String::from_utf8(failed.stderr)
            .unwrap()
            .contains("SEGFIGHT_SECRET must")
    );
}
