use std::io::{Read, Write};
use std::net::TcpStream;

use serde_json::json;

use super::*;

#[test]
fn a_good_warrior_takes_the_place_of_the_one_before() {
    let world = world();
    let token = world.token(1, "octocat");
    let reply = world.submit(&token, "classic", "  First Try ", LOOP);
    assert_eq!(reply.status, 201);
    let first = reply.json["id"].as_i64().unwrap();
    let submitted = world.clock.now();
    assert_eq!(
        reply.json,
        json!({"id": first, "name": "First Try", "ladder": "classic", "season": "classic",
            "submitted_at": submitted})
    );
    let before = world.played("classic");
    let others = before.len() - 1;
    assert!(others > 0, "there are house warriors");

    let reply = world.submit(&token, "classic", "Second", DUD);
    assert_eq!(reply.json["replaces"], first);
    let second = reply.json["id"].as_i64().unwrap();
    // At once, not when the scheduler gets to it.
    let now = world.standings("classic");
    assert!(is_listed(&now, second) && !is_listed(&now, first));

    let after = world.played("classic");
    assert_eq!(after.len(), before.len());
    for row in &after {
        // Nobody keeps results against the first.
        let matches: i64 = ["wins", "losses", "ties"]
            .iter()
            .map(|key| row[key].as_i64().unwrap())
            .sum();
        assert_eq!(matches, others as i64 * 10, "{row}");
    }
    assert_eq!(row(&after, second)["losses"], others * 10);

    let old = world.read(&format!("/v1/warriors/{first}"));
    assert_eq!(
        (&old["active"], &old["source"]),
        (&json!(false), &json!(LOOP))
    );
    assert!(old.get("standing").is_none());
    let old = world.read(&format!("/v1/warriors/{first}/matches?limit=100"));
    assert_eq!(old["matches"].as_array().unwrap().len(), 20);

    let me = world.me(&token).json;
    let own = &me["warriors"][0];
    assert_eq!(
        (&own["id"], &own["ladder"]),
        (&json!(second), &json!("classic"))
    );
    assert_eq!(own["standing"]["rank"], row(&after, second)["rank"]);

    // Each ladder has its own place.
    let third = world.enter(&token, "experimental", "Third", "swp 0, 1\njmp -1");
    assert_eq!(
        world.me(&token).json["warriors"].as_array().unwrap().len(),
        2
    );
    assert!(is_listed(&world.standings("classic"), second));
    assert!(is_listed(&world.standings("experimental"), third));
}

#[test]
fn what_is_refused() {
    let world = world();
    let token = world.token(1, "octocat");
    world
        .submit("", "classic", "A", LOOP)
        .fails(401, "signed_out");
    world
        .submit("sgf_00", "classic", "A", LOOP)
        .fails(401, "signed_out");

    for license in [
        json!({}),
        json!({"license": "GPL"}),
        json!({"license": "mit"}),
    ] {
        let mut body = json!({"ladder": "classic", "name": "A", "source": LOOP});
        body.as_object_mut()
            .unwrap()
            .extend(license.as_object().unwrap().clone());
        let reply = world.post("/v1/warriors", &token, body);
        reply.fails(400, "license_required");
        assert!(
            reply
                .text
                .contains("publishes the source to everyone under the MIT licence")
        );
    }

    let reply = world.submit(&token, "classic", "A", "mov 0, 1\nfly 0\njmp nowhere\nend");
    reply.fails(422, "does_not_assemble");
    let problems = reply.json["error"]["problems"].as_array().unwrap();
    let lines: Vec<_> = problems
        .iter()
        .map(|problem| problem["line"].as_i64())
        .collect();
    assert_eq!(lines, [Some(2), Some(3)]);
    let reply = world.submit(&token, "classic", "A", "; nothing");
    reply.fails(422, "does_not_assemble");
    let reply = world.submit(&token, "classic", "A", "jmp 0\n; \u{1b}]0;x");
    reply.fails(422, "does_not_assemble");
    assert_eq!(reply.json["error"]["problems"][0]["line"], 2);
    // The rules of the season count: week 1 bans splitting.
    world
        .submit(&token, "weekly", "A", "spl 0")
        .fails(422, "does_not_assemble");
    world
        .submit(&token, "classic", "A", "swp 0, 1")
        .fails(422, "does_not_assemble");

    let long = format!("jmp 0\n;{}", "x".repeat(16 * 1024));
    world
        .submit(&token, "classic", "A", &long)
        .fails(413, "too_large");
    // A request that goes on for too long is cut short.
    let mut stream = TcpStream::connect(world.address()).unwrap();
    let head = "POST /v1/warriors HTTP/1.1\r\nHost: x\r\nConnection: close";
    write!(
        stream,
        "{head}\r\nAuthorization: Bearer {token}\r\nContent-Length: 1048576\r\n\r\n"
    )
    .unwrap();
    stream.write_all(&[b' '; 128 * 1024 + 1]).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(
        answer.starts_with("HTTP/1.1 413 ") && answer.contains("too_large"),
        "{answer}"
    );
    world
        .submit(&token, "classic", "", LOOP)
        .fails(400, "bad_name");
    world
        .submit(&token, "classic", "a\u{202e}b", LOOP)
        .fails(400, "bad_name");
    world
        .submit(&token, "week-1", "A", LOOP)
        .fails(400, "bad_request");
    world
        .send("POST", "/v1/warriors", &token, "", "{")
        .fails(400, "bad_request");
    world
        .send("POST", "/v1/warriors", &token, "", "{}")
        .fails(400, "bad_request");
    assert_eq!(
        world.sql::<i64>("SELECT count(*) FROM warriors WHERE player_id = 1"),
        0
    );
}

#[test]
fn ten_an_hour() {
    let world = world();
    let token = world.token(1, "octocat");
    for i in 0..10 {
        world.enter(&token, "weekly", &format!("Try {i}"), DUD);
    }
    world
        .submit(&token, "weekly", "Try 11", DUD)
        .fails(429, "too_many");
    let other = world.token(2, "somebody");
    world.enter(&other, "weekly", "Mine", DUD);
    world.clock.advance(3600);
    world.enter(&token, "weekly", "Try 11", DUD);
}

#[test]
fn sixty_failures_an_hour() {
    let world = world();
    let token = world.token(1, "octocat");
    for _ in 0..60 {
        world
            .submit(&token, "classic", "A", "fly")
            .fails(422, "does_not_assemble");
    }
    world
        .submit(&token, "classic", "A", "fly")
        .fails(429, "too_many");
    world.clock.advance(3600);
    world.enter(&token, "classic", "A", DUD);
}
