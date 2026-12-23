use segfight_core::Record;
use segfight_core::film::thousands;
use serde_json::json;

use super::*;

const COUNTED: &str = "SELECT count(*) FROM matches m JOIN seasons s ON s.id = m.season_id
    WHERE s.name = 'classic' AND NOT EXISTS (SELECT 1 FROM fighters f JOIN warriors w
        ON w.id = f.warrior_id WHERE f.match_id = m.id AND w.active = 0)";

#[test]
fn everybody_plays_everybody_and_any_match_can_be_replayed() {
    let world = world();
    let dud = world.enter(&world.test_account("Anna"), "classic", "Dud", DUD);
    let wait = world.enter(&world.test_account("Bob"), "classic", "Wait", LOOP);
    let standings = world.played("classic");
    let count = standings.len() as i64;
    assert_eq!(world.sql::<i64>(COUNTED), count * (count - 1) / 2 * 10);

    let ranks: Vec<_> = standings
        .iter()
        .map(|row| row["rank"].as_i64().unwrap())
        .collect();
    assert_eq!(ranks, (1..=count).collect::<Vec<_>>());
    assert!(standings.is_sorted_by_key(|row| -row["rating"].as_i64().unwrap()));
    let last = standings.last().unwrap();
    assert_eq!(
        (&last["warrior"], &last["losses"]),
        (&json!(dud), &json!((count - 1) * 10))
    );
    assert!(
        standings
            .iter()
            .any(|row| row["house"] == true && row["player"] == "Segfight")
    );
    let part = world.read("/v1/seasons/classic/standings?limit=2&offset=1");
    assert_eq!(part["standings"].as_array().unwrap()[..], standings[1..3]);
    assert_eq!(part["total"], count);

    let info = world.read(&format!("/v1/warriors/{wait}"));
    assert_eq!(
        (&info["strategy"], &info["license"]),
        (&json!("Waits."), &json!("MIT"))
    );
    assert_eq!(info["standing"]["rank"], row(&standings, wait)["rank"]);
    let page = world.read(&format!("/v1/warriors/{wait}/matches?limit=100"));
    let matches = page["matches"].as_array().unwrap();
    assert_eq!(matches.len() as i64, (count - 1) * 10);
    let against_dud = |found: &&Value| found["opponents"][0]["warrior"] == dud;
    assert_eq!(matches.iter().filter(against_dud).count(), 10);
    for found in matches.iter().filter(against_dud) {
        assert_eq!(
            (&found["result"], &found["opponents"][0]["died"]),
            (&json!("win"), &json!(1))
        );
    }

    for found in matches.iter().step_by(7) {
        let reply = world.read(&format!("/v1/matches/{}", found["id"]));
        let record: Record = serde_json::from_value(reply).unwrap();
        assert_eq!(record.fighters.len(), 2);
        assert!(
            record
                .fighters
                .iter()
                .any(|fighter| fighter.player == "Bob")
        );
        let again =
            Record::new(&record.rules, record.fighters.clone(), record.setup.clone()).unwrap();
        assert_eq!(again, record);

        let film = world.get(&format!("/v1/matches/{}/film", found["id"]));
        assert_eq!(film.headers["cache-control"], "public, max-age=3600");
        let film = film.json;
        assert_eq!(film["turns"], record.outcome.turns);
        assert_eq!(film["fighters"][0]["name"], record.fighters[0].name);
    }
}

#[test]
fn a_restart_in_the_middle_loses_nothing_and_repeats_nothing() {
    let mut world = world();
    for name in ["Anna", "Bob", "Carl"] {
        world.enter(&world.test_account(name), "classic", name, LOOP);
    }
    let mut kept = 0;
    let mut interrupted = 0;
    loop {
        world.stop();
        let matches: i64 = world.sql("SELECT count(*) FROM matches");
        assert!(matches >= kept);
        kept = matches;
        world.start();
        if world
            .standings("classic")
            .iter()
            .all(|row| row["to_play"] == 0)
        {
            break;
        }
        interrupted += 1;
        wait_for(|| (world.sql::<i64>("SELECT count(*) FROM matches") > kept).then_some(()));
    }
    assert!(interrupted > 0);
    let count = world.played("classic").len() as i64;
    assert_eq!(world.sql::<i64>(COUNTED), count * (count - 1) / 2 * 10);
    let uneven: i64 = world.sql(
        "SELECT count(*) FROM (SELECT 1 FROM matches m
             JOIN fighters a ON a.match_id = m.id AND a.slot = 0
             JOIN fighters b ON b.match_id = m.id AND b.slot = 1
         GROUP BY a.warrior_id, b.warrior_id HAVING count(*) <> 10 OR sum(m.first) <> 5)",
    );
    assert_eq!(uneven, 0);
}

#[test]
fn hiding_a_warrior() {
    let world = world();
    let token = world.test_account("Anna");
    let rude = world.enter(&token, "classic", "Rude", LOOP);
    let other = world.enter(&world.test_account("Bob"), "classic", "Dud", DUD);
    let before = world.played("classic");
    let page = world.read(&format!("/v1/warriors/{rude}/matches"));
    let found = page["matches"][0]["id"].clone();

    world.admin(&["hide-warrior", &rude.to_string()]).unwrap();
    for path in [
        format!("/v1/warriors/{rude}"),
        format!("/v1/warriors/{rude}/matches"),
        format!("/v1/matches/{found}"),
    ] {
        world.get(&path).fails(404, "not_found");
    }
    let expected = (before.len() as i64 - 2) * 10;
    // Results against it stop counting, without a restart.
    let after = wait_for(|| {
        let now = world.played("classic");
        (row(&now, other)["losses"] == expected).then_some(now)
    });
    assert!(!is_listed(&after, rude));
    let matches = world.read(&format!("/v1/warriors/{other}/matches?limit=100"));
    assert!(!matches.to_string().contains("Rude"));
    assert!(!world.get("/").text.contains("Rude"));
    let link = world.get(&format!("/?watch={found}"));
    assert_eq!(link.status, 200);
    assert!(!link.text.contains("Rude"));
    assert_eq!(world.me(&token).json["warriors"][0]["hidden"], true);

    world.admin(&["show-warrior", &rude.to_string()]).unwrap();
    wait_for(|| {
        let now = world.played("classic");
        (row(&now, other)["losses"] == expected + 10).then_some(())
    });
    assert_eq!(world.get(&format!("/v1/warriors/{rude}")).status, 200);
    assert!(
        world
            .admin(&["hide-warrior", "9999"])
            .unwrap_err()
            .contains("no warrior 9999")
    );
}

#[test]
fn hiding_a_name_and_blocking() {
    let world = world();
    let token = world.token(1, "rude-login");
    let id = world.player_id("rude-login");
    let warrior = world.enter(&token, "classic", "Fine", LOOP);
    world.admin(&["hide-name", &id]).unwrap();
    assert_eq!(
        row(&world.standings("classic"), warrior)["player"],
        "hidden name"
    );
    assert!(!world.get("/").text.contains("rude-login"));
    world.admin(&["show-name", &id]).unwrap();
    assert_eq!(
        row(&world.standings("classic"), warrior)["player"],
        "rude-login"
    );

    world.admin(&["block", &id]).unwrap();
    assert!(!is_listed(&world.standings("classic"), warrior));
    world
        .submit(&token, "classic", "Again", LOOP)
        .fails(401, "signed_out");
    world.admin(&["unblock", &id]).unwrap();
    assert!(is_listed(&world.standings("classic"), warrior));
    // Its tokens stay revoked.
    world.me(&token).fails(401, "signed_out");
}

#[test]
fn a_link_to_a_fight_says_who_fights() {
    const PICTURE: &str = r#"<meta name="twitter:card" content="summary_large_image">"#;
    let world = world();
    world.enter(&world.test_account("Anna"), "classic", "Dud", DUD);
    let wait = world.enter(&world.test_account("Bob"), "classic", "Wait", LOOP);
    world.played("classic");
    let id = world.read(&format!("/v1/warriors/{wait}/matches"))["matches"][0]["id"].clone();
    let record: Record = serde_json::from_value(world.read(&format!("/v1/matches/{id}"))).unwrap();
    let (a, b) = (&record.fighters[0].name, &record.fighters[1].name);
    let page = world.get(&format!("/?watch={id}&from=classic")).text;
    let title = format!(r#"<meta property="og:title" content="{a} against {b}">"#);
    assert!(page.contains(&title));
    let turns = thousands(record.outcome.turns);
    assert!(page.contains(&format!("{a} and {b} share one memory for {turns} turn")));
    assert!(page.contains(PICTURE));
    assert!(world.get("/ladder/classic").text.contains(PICTURE));

    let page = world.get("/?watch=opening").text;
    assert!(page.contains(r#"content="Tax Audit against Carpet Layer""#));
    assert!(page.contains(
        "Tax Audit and Carpet Layer share one memory for 56,176 turns. Watch the fight."
    ));

    for path in [
        "/",
        "/?watch=nonsense",
        "/?watch=-1",
        "/?watch=99999999999999999999",
        "/?watch=1&watch=2",
    ] {
        let page = world.get(path);
        assert_eq!(page.status, 200, "{path}");
        let plain = r#"<meta property="og:title" content="Segfight">"#;
        assert!(page.text.contains(plain), "{path}");
    }
}

#[test]
fn the_website_escapes_everything() {
    let world = world();
    let token = world.test_account("<i>&\"'");
    let rude = world.enter(&token, "classic", "<script>alert(1)</script>", LOOP);
    world.played("classic");
    let found = world.read(&format!("/v1/warriors/{rude}/matches"))["matches"][0]["id"].clone();
    let link = world.get(&format!("/?watch={found}")).text;
    assert!(link.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!link.contains("<script>alert"));
    let page = world.get("/ladder/classic");
    assert_eq!(page.status, 200);
    assert!(page.text.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(page.text.contains("&lt;i&gt;&amp;&quot;&#39;"));
    assert!(!page.text.contains("<script>") && !page.text.contains("<i>"));
    let policy = page.headers["content-security-policy"].to_str().unwrap();
    assert!(policy.starts_with("default-src 'none'; style-src 'self'; script-src 'self';"));
    for (path, kind) in [
        ("/style.css", "text/css; charset=utf-8"),
        ("/city.js", "text/javascript; charset=utf-8"),
        ("/anybody.woff2", "font/woff2"),
        ("/martian-mono.woff2", "font/woff2"),
        ("/city.jpg", "image/jpeg"),
        ("/card.jpg", "image/jpeg"),
        ("/opening", "application/json"),
        ("/opening/film", "application/json"),
    ] {
        assert_eq!(world.get(path).headers["content-type"], kind, "{path}");
    }
}

#[test]
fn every_ladder_has_its_own_tab() {
    let world = world();
    let token = world.test_account("kess");
    world.enter(&token, "classic", "Only Classic", LOOP);
    for (path, tab, listed) in [
        ("/ladder", "This week", false),
        ("/ladder/classic", "Classic", true),
        ("/ladder/experimental", "Experimental", false),
    ] {
        let page = world.get(path);
        assert_eq!(page.status, 200, "{path}");
        let open = format!("<a href=\"{path}\" aria-current=\"page\">{tab}</a>");
        assert!(page.text.contains(&open), "{path}");
        assert_eq!(page.text.matches("aria-current").count(), 1, "{path}");
        assert_eq!(page.text.contains("Only Classic"), listed, "{path}");
    }
    assert!(!world.get("/").text.contains("Only Classic"));
}

#[test]
fn addresses_that_lead_nowhere() {
    let world = world();
    for path in [
        "/v2/ladders",
        "/ladder/nope",
        "/v1/seasons/week-9/standings",
        "/v1/warriors/999",
        "/v1/warriors/x",
        "/v1/warriors/999/matches",
        "/v1/matches/99999999999999999999",
        "/v1/matches/-1",
    ] {
        world.get(path).fails(404, "not_found");
    }
    world
        .get("/v1/seasons/classic/standings?limit=many")
        .fails(400, "bad_request");
    world.get("/v1/sign-in").fails(405, "method_not_allowed");
    let health = world.get("/healthz");
    assert_eq!((health.status, health.json), (200, json!({"status": "ok"})));
}
