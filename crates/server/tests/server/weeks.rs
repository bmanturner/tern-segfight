use segfight_core::rulesets;
use serde_json::json;

use super::*;

fn ladders(world: &World) -> Value {
    world.read("/v1/ladders")
}

/// The current week and the number of past ones.
fn week(world: &World) -> (String, String, i64, usize) {
    let all = ladders(world);
    let weekly = &all["ladders"][2];
    assert_eq!(weekly["ladder"], "weekly");
    (
        weekly["id"].as_str().unwrap().into(),
        weekly["rules"]["id"].as_str().unwrap().into(),
        weekly["ends_at"].as_i64().unwrap(),
        all["past_weeks"].as_array().unwrap().len(),
    )
}

/// How many matches a row of the standings counts.
fn played(row: &Value) -> i64 {
    ["wins", "losses", "ties"]
        .iter()
        .map(|key| row[key].as_i64().unwrap())
        .sum()
}

/// Waits for a week to become final and returns its standings.
fn frozen(world: &World, season: &str) -> Value {
    let path = format!("/v1/seasons/{season}/standings");
    wait_for(|| Some(world.read(&path)).filter(|page| page["final"] == true))
}

#[test]
fn the_clock_changes_the_week() {
    let world = world();
    let token = world.token(1, "octocat");
    let all = ladders(&world);
    let ids: Vec<_> = all["ladders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["id"])
        .collect();
    assert_eq!(ids, ["classic", "experimental", "week-1"]);
    assert!(all["ladders"][0].get("ends_at").is_none());
    let rules = rulesets::weekly();
    assert_eq!(
        week(&world),
        ("week-1".into(), rules[0].id.clone(), MONDAY, 0)
    );
    assert_eq!(
        all["ladders"][2]["rules"],
        serde_json::to_value(&rules[0]).unwrap()
    );

    // The last second still counts.
    world.clock.advance(MONDAY - 1 - world.clock.now());
    let body = |season: &str| {
        json!({"ladder": "weekly", "season": season, "name": "Late", "source": LOOP,
            "license": "MIT"})
    };
    let reply = world.post("/v1/warriors", &token, body("week-1"));
    assert_eq!(
        (reply.status, &reply.json["season"]),
        (201, &json!("week-1"))
    );
    let late = reply.json["id"].as_i64().unwrap();
    let rival = world.enter(&world.test_account("Rival"), "weekly", "Dud", DUD);

    world.clock.advance(1);
    let reply = world.post("/v1/warriors", &token, body("week-1"));
    reply.fails(409, "season_over");
    assert!(reply.text.contains("week-1 has ended") && reply.text.contains("week-2"));
    world
        .post("/v1/warriors", &token, body("week-7"))
        .fails(400, "bad_request");
    world
        .post("/v1/warriors", &token, body("classic"))
        .fails(400, "bad_request");
    assert_eq!(
        week(&world),
        ("week-2".into(), rules[1].id.clone(), MONDAY + 7 * DAY, 1)
    );
    let next = world.enter(&token, "weekly", "Next", DUD);

    // The outstanding matches of the old week are still played, and then nothing changes any more.
    let last = frozen(&world, "week-1");
    let rows = last["standings"].as_array().unwrap();
    // It outlives the rival and the two house warriors that stop by themselves.
    assert_eq!(row(rows, late)["wins"], 30);
    assert_eq!(row(rows, rival)["losses"], (rows.len() - 1) * 10);
    assert!(is_listed(&world.standings("weekly"), next) && !is_listed(rows, next));
    assert_eq!(world.read(&format!("/v1/warriors/{late}"))["standing"], {
        let mut score = row(rows, late).clone();
        for key in ["warrior", "name", "player", "house"] {
            score.as_object_mut().unwrap().remove(key);
        }
        score
    });
    world
        .admin(&["block", &world.player_id("octocat")])
        .unwrap();
    world.clock.advance(DAY);
    world.played("weekly");
    assert_eq!(world.read("/v1/seasons/week-1/standings"), last);
    let past = &ladders(&world)["past_weeks"][0];
    assert_eq!(
        (&past["id"], &past["ended_at"], &past["final"]),
        (&json!("week-1"), &json!(MONDAY), &json!(true))
    );

    // A name or warrior that has to go goes from there too; the others keep their numbers.
    world.admin(&["hide-warrior", &late.to_string()]).unwrap();
    let hidden = world.standings("week-1");
    assert!(!is_listed(&hidden, late));
    assert_eq!(row(&hidden, rival), row(rows, rival));
}

#[test]
fn an_admin_ends_the_week() {
    // The command goes by the real time, so the server has to as well.
    let now = Clock::system().now();
    let world = world_at(now);
    world.enter(&world.test_account("Anna"), "weekly", "Dud", DUD);
    assert_eq!(world.admin(&["next-week"]).unwrap(), "week-2 has begun.\n");
    let (id, rules, ends_at, past) = week(&world);
    assert_eq!(
        (&*id, &rules, past),
        ("week-2", &rulesets::weekly()[1].id, 1)
    );
    assert!(ends_at > now && ends_at <= now + 8 * DAY && (ends_at - MONDAY) % (7 * DAY) == 0);
    frozen(&world, "week-1");
    assert_eq!(world.admin(&["next-week"]).unwrap(), "week-3 has begun.\n");
    assert_eq!(week(&world).0, "week-3");
    let seasons = world.admin(&["list", "seasons"]).unwrap();
    assert_eq!(seasons.lines().count(), 1 + 2 + 3);
}

#[test]
fn a_long_downtime_is_one_change() {
    let mut world = world();
    let warrior = world.enter(&world.token(1, "octocat"), "weekly", "Wait", LOOP);
    world.stop();
    world.clock.advance(23 * DAY);
    world.start();
    let after = MONDAY + 21 * DAY;
    let expected = ("week-2".into(), rulesets::weekly()[1].id.clone(), after, 1);
    assert_eq!(week(&world), expected);
    // It ended when the server came back, so there is time for its last matches.
    let last = frozen(&world, "week-1");
    let rows = last["standings"].as_array().unwrap();
    assert_eq!(played(row(rows, warrior)), (rows.len() as i64 - 1) * 10);
    for _ in 0..2 {
        world.restart();
        assert_eq!(week(&world), expected);
        assert_eq!(world.read("/v1/seasons/week-1/standings"), last);
    }
}

#[test]
fn restarts_during_a_change_leave_it_whole() {
    let mut world = world();
    for (id, name) in [(1, "anna"), (2, "bob"), (3, "carl"), (4, "dora")] {
        world.enter(&world.token(id, name), "weekly", name, LOOP);
    }
    world.clock.advance(MONDAY - world.clock.now());
    loop {
        world.restart();
        let (id, _, ends_at, past) = week(&world);
        assert_eq!((&*id, ends_at, past), ("week-2", MONDAY + 7 * DAY, 1));
        let page = world.read("/v1/seasons/week-1/standings");
        if page["final"] == true {
            let rows = page["standings"].as_array().unwrap();
            for row in rows {
                assert_eq!(played(row), (rows.len() as i64 - 1) * 10);
            }
            break;
        }
    }
}
