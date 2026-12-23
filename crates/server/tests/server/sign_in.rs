use std::sync::Barrier;
use std::time::Duration;

use segfight_server::settings::SignIn;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;

#[test]
fn the_whole_way() {
    let world = world();
    let started = world.send("POST", "/v1/sign-in", "", "", "").json;
    let flow = started["flow"].as_str().unwrap();
    assert_eq!(flow.len(), 64);
    assert_eq!(
        started,
        json!({
            "flow": flow, "user_code": "WDJB-0001", "expires_in": 900, "interval": 5,
            "verification_uri": format!("{}/login/device", world.github.url),
        })
    );

    // However often the plugin asks, GitHub is asked once in five seconds.
    let pending = |interval: i64| json!({"status": "pending", "interval": interval});
    assert_eq!(world.poll(flow).json, pending(5));
    assert_eq!(world.github.polled(), 0);
    world.clock.advance(5);
    for _ in 0..3 {
        assert_eq!(world.poll(flow).json, pending(5));
    }
    assert_eq!(world.github.polled(), 1);

    world.github.refuse("slow_down");
    world.clock.advance(5);
    assert_eq!(world.poll(flow).json, pending(10));
    world.clock.advance(9);
    assert_eq!(world.poll(flow).json, pending(10));
    assert_eq!(world.github.polled(), 2);
    world
        .github
        .say(200, r#"{"error":"slow_down","interval":20}"#);
    world.clock.advance(1);
    assert_eq!(world.poll(flow).json, pending(20));

    world.github.grant(1, "octocat");
    world.clock.advance(20);
    let done = world.poll(flow);
    assert_eq!(done.headers["cache-control"], "no-store");
    let token = done.json["token"].as_str().unwrap();
    assert!(token.starts_with("sgf_") && token.len() == 4 + 64);
    let id = done.json["player"]["id"].as_i64().unwrap();
    assert_eq!(
        done.json,
        json!({"status": "done", "token": token, "player": {"id": id, "name": "octocat"}})
    );
    assert_eq!(
        world.me(token).json,
        json!({"player": {"id": id, "name": "octocat"}, "warriors": [], "other_sign_ins": 0})
    );
    assert_eq!(world.poll(flow).json, json!({"status": "expired"}));

    // The database knows the hash and nothing else.
    let hash = Sha256::digest(token);
    assert_eq!(
        world.sql::<Vec<u8>>("SELECT hash FROM tokens"),
        hash.to_vec()
    );
    for file in ["segfight.db", "segfight.db-wal"] {
        let bytes = std::fs::read(world.path(file)).unwrap();
        for secret in [&token[4..], "gho_", "devicecode", flow, SECRET] {
            let found = bytes
                .windows(secret.len())
                .any(|part| part == secret.as_bytes());
            assert!(!found, "{file} contains {secret}");
        }
    }
}

#[test]
fn denied_and_expired() {
    let world = world();
    for (error, status) in [
        ("access_denied", "denied"),
        ("expired_token", "expired"),
        ("incorrect_device_code", "expired"),
    ] {
        let flow = world.start_sign_in();
        world.github.refuse(error);
        world.clock.advance(5);
        assert_eq!(world.poll(&flow).json, json!({"status": status}));
        // That was the flow's last answer.
        world.clock.advance(5);
        let polled = world.github.polled();
        assert_eq!(world.poll(&flow).json, json!({"status": "expired"}));
        assert_eq!(world.github.polled(), polled);
    }
    let flow = world.start_sign_in();
    world.github.grant(1, "octocat");
    world.clock.advance(900);
    assert_eq!(world.poll(&flow).json, json!({"status": "expired"}));
    assert_eq!(
        world.poll("no-such-flow").json,
        json!({"status": "expired"})
    );
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM players"), 0);
}

#[test]
fn people_are_known_by_their_number_not_their_login() {
    let world = world();
    let first = world.sign_in(1, "anna");
    let second = world.sign_in(2, "bob");
    assert_ne!(first["player"]["id"], second["player"]["id"]);
    let warrior = world.enter(first["token"].as_str().unwrap(), "classic", "Dud", DUD);

    // They swap logins on GitHub.
    let first_again = world.sign_in(1, "bob");
    assert_eq!(
        first_again["player"],
        json!({"id": first["player"]["id"], "name": "bob"})
    );
    assert_eq!(
        world.read(&format!("/v1/warriors/{warrior}"))["player"],
        "bob"
    );
    let second_again = world.sign_in(2, "anna");
    assert_eq!(
        second_again["player"],
        json!({"id": second["player"]["id"], "name": "anna"})
    );
    let own = |login: &serde_json::Value| {
        let me = world.me(login["token"].as_str().unwrap()).json;
        me["warriors"].as_array().unwrap().len()
    };
    assert_eq!((own(&first_again), own(&second_again)), (1, 0));
    // Tokens from before still belong to the same people.
    assert_eq!(
        world.me(first["token"].as_str().unwrap()).json["player"]["name"],
        "bob"
    );
}

#[test]
fn while_limited_only_some_may_sign_in() {
    let mut world = world();
    assert_eq!(
        world.sign_in(77, "stranger"),
        json!({"status": "not_allowed"})
    );
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM players"), 0);
    world.settings.sign_in = SignIn::Open;
    world.restart();
    assert_eq!(world.sign_in(77, "stranger")["status"], "done");
}

#[test]
fn a_blocked_account_stays_blocked_even_after_deletion() {
    let mut world = world();
    let token = world.token(1, "troll");
    world.enter(&token, "classic", "Dud", DUD);
    let id = world.player_id("troll");
    world.admin(&["block", &id]).unwrap();
    world.me(&token).fails(401, "signed_out");
    assert_eq!(world.sign_in(1, "troll"), json!({"status": "not_allowed"}));

    world.admin(&["delete-account", &id]).unwrap_err();
    world.admin(&["delete-account", &id, "--yes"]).unwrap();
    assert_eq!(
        world.sql::<i64>("SELECT count(*) FROM players WHERE github_id = 1"),
        0
    );
    assert_eq!(
        world.sign_in(1, "innocent"),
        json!({"status": "not_allowed"})
    );
    assert_eq!(world.sign_in(2, "somebody")["status"], "done");

    // The block does not end with the time a deleted account has to wait anyway.
    world.clock.advance(31 * DAY);
    world.restart();
    assert_eq!(
        world.sign_in(1, "innocent"),
        json!({"status": "not_allowed"})
    );
    world.admin(&["unblock", &id]).unwrap();
    let back = world.sign_in(1, "reformed");
    assert_eq!(back["status"], "done");
    // It is a new account.
    assert_ne!(back["player"]["id"].to_string(), id);
}

#[test]
fn many_polls_at_once_yield_one_token() {
    let world = world();
    let flow = world.start_sign_in();
    world.github.state.lock().unwrap().delay = Duration::from_millis(150);
    world.github.grant(1, "octocat");
    // A second grant would show if GitHub were asked twice.
    world.github.grant(1, "octocat");
    world.clock.advance(5);
    let barrier = Barrier::new(24);
    let answers: Vec<_> = thread::scope(|scope| {
        let polls: Vec<_> = (0..24)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    world.poll(&flow).json["status"]
                        .as_str()
                        .unwrap()
                        .to_string()
                })
            })
            .collect();
        polls.into_iter().map(|poll| poll.join().unwrap()).collect()
    });
    assert_eq!(
        answers.iter().filter(|status| *status == "done").count(),
        1,
        "{answers:?}"
    );
    assert!(
        answers
            .iter()
            .all(|status| ["done", "pending", "expired"].contains(&&**status))
    );
    let state = world.github.state.lock().unwrap();
    assert_eq!((state.polled, state.at_once), (1, 1));
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM tokens"), 1);
}

#[test]
fn github_failing_or_talking_nonsense() {
    let world = world();
    let code = |uri: &str, user_code: &str, expires: i64| {
        let code = json!({"device_code": "devicecode0", "user_code": user_code, "interval": 5,
            "verification_uri": uri, "expires_in": expires});
        (200, code.to_string())
    };
    let page = format!("{}/login/device", world.github.url);
    let bad = [
        (500, String::new()),
        (200, "<html>".into()),
        (200, r#"{"error":"device_flow_disabled"}"#.into()),
        (200, " ".repeat(1 << 20)),
        code("https://evil.example/login/device", "WDJB-0001", 900),
        code(
            &format!("{}.evil.example/login", world.github.url),
            "WDJB-0001",
            900,
        ),
        code(
            &format!("{}@evil.example/", world.github.url),
            "WDJB-0001",
            900,
        ),
        code(&format!("{page}\u{1b}[2J"), "WDJB-0001", 900),
        code(&page, "\u{1b}[31mX", 900),
        code(&page, "", 900),
        code(&page, "WDJB-0001", -1),
    ];
    for (i, answer) in bad.into_iter().enumerate() {
        world.github.state.lock().unwrap().device_code = Some(answer.clone());
        let reply = world.send("POST", "/v1/sign-in", "", &format!("10.9.9.{i}"), "");
        reply.fails(502, "github_unavailable");
        assert!(!reply.text.contains("evil"), "{answer:?}");
        // One that works, so that the server does not give GitHub a rest.
        world.github.state.lock().unwrap().device_code = None;
        world.start_sign_in();
    }

    // While it waits for the player, trouble passes.
    let flow = world.start_sign_in();
    for (status, body) in [
        (500, ""),
        (200, "?"),
        (200, "{}"),
        (200, r#"{"access_token":""}"#),
    ] {
        world.github.say(status, body);
        world.clock.advance(5);
        assert_eq!(
            world.poll(&flow).json,
            json!({"status": "pending", "interval": 5})
        );
    }
    world.github.grant(1, "octocat");
    world.clock.advance(5);
    assert_eq!(world.poll(&flow).json["status"], "done");

    // Nobody signs in as a user that makes no sense.
    for user in [
        "nonsense",
        r#"{"id":0,"login":"zero"}"#,
        r#"{"id":"1","login":"text"}"#,
        r#"{"id":1}"#,
        r#"{"id":1,"login":"<b>"}"#,
    ] {
        let flow = world.start_sign_in();
        world.github.grant(1, "x");
        for answer in world.github.state.lock().unwrap().users.values_mut() {
            answer.1 = user.into();
        }
        world.clock.advance(5);
        let reply = world.poll(&flow);
        reply.fails(502, "github_unavailable");
        assert!(!reply.text.contains("gho_"));
        assert_eq!(world.poll(&flow).json, json!({"status": "expired"}));
    }
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM tokens"), 1);
    assert_eq!(
        world.sql::<String>("SELECT group_concat(name) FROM players"),
        "octocat"
    );
}

#[test]
fn sign_ins_are_limited_for_each_address_and_in_total() {
    let mut world = world();
    let start = |world: &World, from: &str| world.send("POST", "/v1/sign-in", "", from, "");
    for i in 0..10 {
        // All of these are one customer.
        assert_eq!(start(&world, &format!("2001:db8:1:{i}::{i}")).status, 200);
    }
    start(&world, "2001:db8:1:ffff::1").fails(429, "too_many");
    for i in 0..190 {
        assert_eq!(start(&world, &format!("10.0.0.{i}")).status, 200);
    }
    start(&world, "10.0.1.1").fails(429, "too_many");
    world.clock.advance(3600);
    assert_eq!(start(&world, "2001:db8:1:1::1").status, 200);

    // Without Fly in front, anybody could write that header.
    world.settings.behind_fly = false;
    world.restart();
    for i in 0..10 {
        assert_eq!(start(&world, &format!("10.0.0.{i}")).status, 200);
    }
    start(&world, "10.0.0.99").fails(429, "too_many");
}

#[test]
fn signing_out() {
    let world = world();
    let [one, two, three] = [(); 3].map(|()| world.token(1, "octocat"));
    let other = world.token(2, "bystander");
    world
        .post("/v1/sign-out", "", json!({}))
        .fails(401, "signed_out");
    world
        .post("/v1/sign-out", "sgf_wrong", json!({}))
        .fails(401, "signed_out");
    assert_eq!(world.post("/v1/sign-out", &one, json!({})).status, 200);
    world.me(&one).fails(401, "signed_out");
    world
        .post("/v1/sign-out", &one, json!({}))
        .fails(401, "signed_out");
    assert_eq!(world.me(&two).status, 200);
    assert_eq!(world.post("/v1/sign-out/all", &two, json!({})).status, 200);
    world.me(&two).fails(401, "signed_out");
    world.me(&three).fails(401, "signed_out");
    assert_eq!(world.me(&other).status, 200);
}

#[test]
fn deleting_an_account() {
    let world = world();
    let (token, second) = (world.token(1, "leaver"), world.token(1, "leaver"));
    let warrior = world.enter(&token, "classic", "Left Behind", LOOP);
    let until = world.clock.now() + 30 * DAY;
    let delete = |body: &str| world.send("DELETE", "/v1/me", &token, "", body);
    for body in ["", "{}", r#"{"confirm":"yes"}"#] {
        delete(body).fails(400, "bad_request");
    }
    assert_eq!(
        delete(r#"{"confirm":"delete"}"#).json,
        json!({"until": until})
    );
    world.me(&token).fails(401, "signed_out");
    world.me(&second).fails(401, "signed_out");

    let left = world.read(&format!("/v1/warriors/{warrior}"));
    assert_eq!(
        (&left["player"], &left["source"]),
        (&json!("deleted player"), &json!(LOOP))
    );
    assert_eq!(
        row(&world.played("classic"), warrior)["player"],
        "deleted player"
    );
    let kept = "SELECT count(*) FROM players WHERE github_id = 1 OR name LIKE '%leaver%'";
    assert_eq!(world.sql::<i64>(kept), 0);

    // Nobody gets a second place on a ladder by coming back at once.
    let wait = json!({"status": "deleted", "until": until});
    assert_eq!(world.sign_in(1, "leaver"), wait);
    world.clock.advance(until - 6 - world.clock.now());
    assert_eq!(world.sign_in(1, "leaver"), wait);
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM players"), 1);
    let back = world.sign_in(1, "leaver");
    assert_eq!(
        world.sql::<i64>("SELECT count(*) FROM players WHERE github_key IS NOT NULL"),
        0
    );
    let me = world.me(back["token"].as_str().unwrap()).json;
    assert_eq!(me["warriors"], json!([]));
}

#[test]
fn test_accounts_exist_only_while_sign_in_is_limited() {
    let mut world = world();
    let token = world.test_account("Test One");
    assert_eq!(world.me(&token).json["player"]["name"], "Test One");
    world.enter(&token, "classic", "Dud", DUD);
    world.admin(&["test-account", "bad\u{1b}name"]).unwrap_err();
    world
        .admin_with(&["test-account", "Test Two"], SignIn::Open, SECRET)
        .unwrap_err();

    world.settings.sign_in = SignIn::Open;
    world.restart();
    world.me(&token).fails(401, "signed_out");
    world
        .submit(&token, "classic", "Dud", DUD)
        .fails(401, "signed_out");
    // The running server is open, whatever the command's own environment says.
    let refused = world.admin(&["test-account", "Test Two"]).unwrap_err();
    assert!(refused.contains("limited"), "{refused}");
    world.admin(&["clear-test-data", "--yes"]).unwrap_err();
    assert_eq!(world.sql::<i64>("SELECT count(*) FROM players"), 1);
}

#[test]
fn what_is_kept_of_a_deleted_account_is_erased_in_time() {
    let world = world();
    let token = world.token(1, "leaver");
    let kept = || world.sql::<i64>("SELECT count(*) FROM players WHERE github_key IS NOT NULL");
    world.send("DELETE", "/v1/me", &token, "", r#"{"confirm":"delete"}"#);
    world.clock.advance(30 * DAY - 1);
    world.played("classic");
    assert_eq!(kept(), 1);
    // Even if nobody comes back.
    world.clock.advance(3600);
    wait_for(|| (kept() == 0).then_some(()));
}

#[test]
fn a_deleted_player_can_still_be_blocked() {
    let world = world();
    let leave = |id: i64, login: &str| {
        let token = world.token(id, login);
        let player = world.player_id(login);
        let warrior = world.enter(&token, "classic", "Dud", DUD);
        world.send("DELETE", "/v1/me", &token, "", r#"{"confirm":"delete"}"#);
        world.admin(&["block", &player]).unwrap();
        assert!(!is_listed(&world.standings("classic"), warrior));
        assert_eq!(world.sign_in(id, login), json!({"status": "not_allowed"}));
        player
    };
    let (_, second) = (leave(1, "troll"), leave(2, "nuisance"));
    // Taking the block back leaves the days that are left.
    world.admin(&["unblock", &second]).unwrap();
    assert_eq!(world.sign_in(2, "nuisance")["status"], "deleted");
    world.clock.advance(400 * DAY);
    assert_eq!(world.sign_in(1, "troll"), json!({"status": "not_allowed"}));
    assert_eq!(world.sign_in(2, "nuisance")["status"], "done");
}

#[test]
fn tokens_end_when_they_are_not_used() {
    let world = world();
    let [used, idle] = [(); 2].map(|()| world.token(1, "octocat"));
    let others = |token: &str| world.me(token).json["other_sign_ins"].as_i64();
    assert_eq!(others(&used), Some(1));
    world.token(2, "somebody");
    assert_eq!(others(&used), Some(1));
    world.clock.advance(100 * DAY);
    assert_eq!(others(&used), Some(1));
    world.clock.advance(81 * DAY);
    assert_eq!(others(&used), Some(0));
    world.me(&idle).fails(401, "signed_out");
    world.clock.advance(179 * DAY);
    assert_eq!(world.me(&used).status, 200);
    world.clock.advance(180 * DAY);
    world.me(&used).fails(401, "signed_out");
    // They do not pile up either.
    wait_for(|| (world.sql::<i64>("SELECT count(*) FROM tokens") == 0).then_some(()));
}

#[test]
fn web_pages_cannot_sign_in() {
    let world = world();
    let flow = world.start_sign_in();
    for path in ["/v1/sign-in".to_string(), format!("/v1/sign-in/{flow}")] {
        for header in [
            ("Origin", "https://evil.example"),
            ("Origin", "null"),
            ("Sec-Fetch-Site", "cross-site"),
            ("Sec-Fetch-Site", "same-origin"),
        ] {
            world
                .send_with("POST", &path, &[header], "")
                .fails(403, "not_from_browsers");
        }
        assert_eq!(
            world
                .send_with("POST", &path, &[("Sec-Fetch-Site", "none")], "")
                .status,
            200
        );
    }
}

#[test]
fn starts_that_github_refused_do_not_count_for_everybody() {
    let world = world();
    let start = |from: &str| world.send("POST", "/v1/sign-in", "", from, "");
    let refuse = |answer| world.github.state.lock().unwrap().device_code = answer;
    for i in 0..210 {
        if i % 4 == 0 {
            // Now and then one works, so that the server does not give GitHub a rest.
            refuse(None);
            assert_eq!(start(&format!("10.1.{i}.1")).status, 200);
            refuse(Some((500, String::new())));
        }
        start(&format!("10.0.{}.1", i / 10)).fails(502, "github_unavailable");
    }
    // They do for the address.
    start("10.0.0.1").fails(429, "too_many");
    refuse(None);
    assert_eq!(start("10.0.99.1").status, 200);
}

#[test]
fn a_secret_that_does_not_fit_is_refused() {
    let mut world = world();
    world.token(1, "troll");
    let id = world.player_id("troll");
    world.admin(&["block", &id]).unwrap();
    let other = "another secret that is long enough for it";
    let refused = world
        .admin_with(
            &["delete-account", &id, "--yes"],
            SignIn::Limited(Vec::new()),
            other,
        )
        .unwrap_err();
    assert!(
        refused.contains("SEGFIGHT_SECRET is not the one"),
        "{refused}"
    );
    assert_eq!(
        world.sql::<i64>("SELECT count(*) FROM players WHERE github_id = 1"),
        1
    );

    world.stop();
    let wrong = Settings {
        secret: other.into(),
        ..world.settings.clone()
    };
    let refused = Server::start(wrong, world.clock.clone())
        .err()
        .expect("it does not start");
    assert!(
        refused.contains("SEGFIGHT_SECRET is not the one"),
        "{refused}"
    );
    assert!(!refused.contains(other));
    world.start();
}

#[test]
fn opening_sign_in_takes_test_warriors_off_the_ladders() {
    let mut world = world();
    let test = world.enter(&world.test_account("GitHub Staff"), "classic", "Dud", DUD);
    let real = world.enter(&world.token(1, "octocat"), "classic", "Mine", DUD);
    world.settings.sign_in = SignIn::Open;
    world.restart();
    let now = world.standings("classic");
    assert!(!is_listed(&now, test) && is_listed(&now, real));
    world.settings.sign_in = SignIn::Limited(vec![1]);
    world.restart();
    assert!(!is_listed(&world.standings("classic"), test));
}

#[test]
fn leaving_the_list_ends_the_sign_in() {
    let mut world = world();
    let (one, five) = (world.token(1, "octocat"), world.token(5, "guest"));
    let test = world.test_account("Test");
    world.settings.sign_in = SignIn::Limited(vec![1]);
    world.restart();
    assert_eq!((world.me(&one).status, world.me(&test).status), (200, 200));
    world.me(&five).fails(401, "signed_out");
    world
        .submit(&five, "classic", "Dud", DUD)
        .fails(401, "signed_out");
}

#[test]
fn nobody_goes_by_a_name_that_is_not_theirs() {
    let world = world();
    let old = world.token(1, "Coveted");
    let warrior = world.enter(&old, "classic", "Dud", DUD);
    let test = world.test_account("coveted");
    // GitHub gave the login to somebody else, and does not care about capitals.
    let new = world.token(2, "coveted");
    let name = |token: &str| world.me(token).json["player"]["name"].clone();
    assert_eq!(
        (name(&old), name(&new)),
        (json!("renamed player"), json!("coveted"))
    );
    assert_eq!(
        row(&world.standings("classic"), warrior)["player"],
        "renamed player"
    );
    assert_eq!(name(&test), "coveted");
    world.token(1, "settled");
    assert_eq!(
        (name(&old), name(&new)),
        (json!("settled"), json!("coveted"))
    );

    for login in ["Segfight", "sEGFIGHT"] {
        let house = world.sign_in(3, login);
        assert_eq!(house["player"]["name"], "Segfight (GitHub)");
        assert_eq!(name(house["token"].as_str().unwrap()), "Segfight (GitHub)");
    }
    assert_eq!(
        world.sign_in(4, "segfight-fan")["player"]["name"],
        "segfight-fan"
    );
}

#[test]
fn a_deleted_test_account_has_nothing_to_wait_for() {
    let world = world();
    let token = world.test_account("Test");
    let reply = world.send("DELETE", "/v1/me", &token, "", r#"{"confirm":"delete"}"#);
    assert_eq!((reply.status, reply.json), (200, json!({})));
}

#[test]
fn github_gets_a_rest_when_it_keeps_refusing() {
    let world = world();
    let refuse = |answer| world.github.state.lock().unwrap().device_code = answer;
    let asked = || world.github.state.lock().unwrap().codes;
    let addresses = AtomicU32::new(0);
    let start = || {
        let n = addresses.fetch_add(1, Ordering::Relaxed);
        world.send("POST", "/v1/sign-in", "", &format!("10.2.{n}.1"), "")
    };
    refuse(Some((403, String::new())));
    for _ in 0..5 {
        start().fails(502, "github_unavailable");
    }
    assert_eq!(asked(), 5);
    let mut expected = 5;
    for wait in [30, 60, 120, 240, 480, 600, 600] {
        start().fails(502, "github_unavailable");
        world.clock.advance(wait - 1);
        start().fails(502, "github_unavailable");
        assert_eq!(asked(), expected, "within {wait} s");
        world.clock.advance(1);
        start().fails(502, "github_unavailable");
        expected += 1;
        assert_eq!(asked(), expected, "after {wait} s");
    }
    // Nobody's own limit is used up while GitHub is not even asked.
    for _ in 0..11 {
        let reply = world.send("POST", "/v1/sign-in", "", "10.3.0.1", "");
        reply.fails(502, "github_unavailable");
    }
    world.clock.advance(600);
    refuse(None);
    assert_eq!(
        world.send("POST", "/v1/sign-in", "", "10.3.0.1", "").status,
        200
    );
    // One success, and it starts from the beginning.
    refuse(Some((403, String::new())));
    let before = asked();
    for _ in 0..7 {
        start().fails(502, "github_unavailable");
    }
    assert_eq!(asked(), before + 5);
    refuse(None);
    world.clock.advance(30);
    assert_eq!(start().status, 200);
}

#[test]
fn an_admin_lets_a_deleted_player_back() {
    let world = world();
    let token = world.token(1, "victim");
    let id = world.player_id("victim");
    let refused = world.admin(&["let-back", &id]).unwrap_err();
    assert!(refused.contains("is not waiting"), "{refused}");
    world.send("DELETE", "/v1/me", &token, "", r#"{"confirm":"delete"}"#);
    assert_eq!(world.sign_in(1, "victim")["status"], "deleted");

    // It is not a way around a block.
    world.admin(&["block", &id]).unwrap();
    assert!(
        world
            .admin(&["let-back", &id])
            .unwrap_err()
            .contains("blocked")
    );
    assert_eq!(world.sign_in(1, "victim")["status"], "not_allowed");
    world.admin(&["unblock", &id]).unwrap();

    world.admin(&["let-back", &id]).unwrap();
    assert_eq!(world.sign_in(1, "victim")["status"], "done");
    assert!(
        world
            .admin(&["let-back", "99"])
            .unwrap_err()
            .contains("no player 99")
    );
}
