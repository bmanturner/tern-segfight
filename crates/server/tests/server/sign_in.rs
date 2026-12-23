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
        json!({"player": {"id": id, "name": "octocat"}, "warriors": []})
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
    let world = world();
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
    }
    world.github.state.lock().unwrap().device_code = None;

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
        assert_eq!(start(&world, &format!("2001:db8:1:1::{i}")).status, 200);
    }
    start(&world, "2001:db8:1:1:ffff::1").fails(429, "too_many");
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
    let delete = |body: &str| world.send("DELETE", "/v1/me", &token, "", body);
    for body in ["", "{}", r#"{"confirm":"yes"}"#] {
        delete(body).fails(400, "bad_request");
    }
    assert_eq!(delete(r#"{"confirm":"delete"}"#).status, 200);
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
    let kept =
        "SELECT count(*) FROM players WHERE github_id = 1 OR name LIKE '%leaver%' OR blocked_key";
    assert_eq!(world.sql::<i64>(kept), 0);

    let back = world.sign_in(1, "leaver");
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
        .admin_with(&["test-account", "Test Two"], "open")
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
