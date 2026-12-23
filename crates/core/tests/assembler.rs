use std::time::{Duration, Instant};

use segfight_core::{MAX_SOURCE, Rules, assemble};

/// The listing of a source, with small negative numbers shown as such.
fn listing(source: &str) -> Vec<String> {
    let rules = Rules::classic();
    let warrior = assemble(source, &rules).unwrap_or_else(|p| panic!("{source}\n{p:?}"));
    warrior.code.iter().map(|i| i.signed(rules.core_size)).collect()
}

fn problems(source: &str) -> Vec<String> {
    assemble(source, &Rules::classic())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn equ_replaces_text_not_values() {
    assert_eq!(listing("two equ 1+1\n dat #0, #two*3"), ["DAT.F #0, #4"]);
    assert_eq!(listing("far equ @5\n mov 0, far"), ["MOV.I $0, @5"]);
}

#[test]
fn for_blocks_unroll_with_their_index() {
    let source = "
        n for 2
        a&n mov a&n, n*10
        m for 2
          dat n, m
        rof
        rof
        for 0
          anything ' at all
        rof
        jmp a02";
    assert_eq!(
        listing(source),
        [
            "MOV.I $0, $10",
            "DAT.F $1, $1",
            "DAT.F $1, $2",
            "MOV.I $0, $20",
            "DAT.F $2, $1",
            "DAT.F $2, $2",
            "JMP.B $-3, $0",
        ]
    );
}

#[test]
fn comments_name_the_warrior_and_check_the_rules() {
    let source = "From: someone\n;redcode-94\n;name Night Shift\n;author oda\n;strategy sleeps\n;strategy strikes\n;assert CORESIZE == 8000\n jmp 0\n;redcode\n nonsense";
    let warrior = assemble(source, &Rules::classic()).unwrap();
    assert_eq!(warrior.name, "Night Shift");
    assert_eq!(warrior.author, "oda");
    assert_eq!(warrior.strategy, "sleeps\nstrikes");

    let elsewhere = problems(";assert CORESIZE == 800\n jmp 0");
    assert!(elsewhere[0].contains("made for other rules"), "{elsewhere:?}");
}

#[test]
fn every_mistake_is_reported_with_its_line() {
    let found = problems("start mov 0 1\n add.q #1, 2\n\n jmp nowhere\n sub 1");
    let lines: Vec<&str> = found.iter().map(|p| p.split(':').next().unwrap()).collect();
    assert_eq!(lines, ["line 1", "line 2", "line 4", "line 5"], "{found:?}");
}

#[test]
fn hostile_sources_are_refused_quickly() {
    let doubling: String = (1..60)
        .map(|i| format!("e{i} equ e{0}+e{0}\n", i - 1))
        .collect();
    let blocks = "for 20000\n".repeat(30) + "dat 0\n" + &"rof\n".repeat(30);
    let growing: String = (1..40)
        .map(|i| format!("g{i} equ g{0}\n equ g{0}\n", i - 1))
        .collect();
    let sources = [
        format!("e0 equ 1\n{doubling} dat e59"),
        "a equ b\nb equ a\n dat a".into(),
        "loop equ loop\nloop".into(),
        "twice equ twice\n equ twice\ntwice".into(),
        format!("g0 equ dat 0\n{growing}g39"),
        blocks,
        format!("dat {}1{}", "(".repeat(30_000), ")".repeat(30_000)),
        format!("dat {}1", "-".repeat(60_000)),
        format!("dat {}1", "a=".repeat(30_000)),
        "dat 9223372036854775807 * 2".into(),
        "dat (0-9223372036854775807-1) / -1".into(),
        "dat 99999999999999999999".into(),
        "dat 1/0".into(),
        "for 99999999999\n dat 0\n rof".into(),
        "for 5\n dat 0".into(),
        "é dat 0".into(),
        "n for 2\n dat 0, &é\n rof".into(),
        "x".repeat(MAX_SOURCE + 1),
        String::new(),
    ];
    for source in sources {
        let begun = Instant::now();
        let result = assemble(&source, &Rules::classic());
        let shown: String = source.chars().take(60).collect();
        // The signs are only slow to read, not wrong.
        assert!(result.is_err() || source.contains("---"), "{shown}");
        assert!(begun.elapsed() < Duration::from_millis(500), "{shown}");
    }
}
