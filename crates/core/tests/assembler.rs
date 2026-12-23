use std::time::{Duration, Instant};

use segfight_core::{MAX_SOURCE, Rules, assemble};

/// The listing of a source, with small negative numbers shown as such.
fn listing(source: &str) -> Vec<String> {
    let rules = Rules::classic();
    let warrior = assemble(source, &rules).unwrap_or_else(|p| panic!("{source}\n{p:?}"));
    warrior
        .code
        .iter()
        .map(|i| i.signed(rules.core_size))
        .collect()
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

/// Habits of pMARS that published warriors rely on.
#[test]
fn old_habits_work() {
    assert_eq!(listing("dat 7"), ["DAT.F #0, $7"]);
    assert_eq!(
        listing("i for 2\n mov.i i, i\n rof"),
        ["MOV.I $1, $1", "MOV.I $2, $2"]
    );
    assert_eq!(
        listing("dat (x=5), X\n dat x, q"),
        ["DAT.F $5, $5", "DAT.F $5, $0"]
    );
    assert_eq!(listing("dat 2*r=5+1, -r=5"), ["DAT.F $12, $-5"]);
    assert_eq!(
        listing("for 0\n;assert 0\n rof\n org\n jmp 0\n\u{1a}"),
        ["JMP.B $0, $0"]
    );
    assert_eq!(
        listing("a0 z for 0\n rof\nb0 equ (a0-1)\n dat 0, b0"),
        ["DAT.F $0, $-1"]
    );
    // An index reaches into the EQUs used in its block.
    let through_equ = "a equ 5 + i*2\nb equ dat a, i\n equ dat 0, i\ni for 2\n b\n rof";
    assert_eq!(
        listing(through_equ),
        [
            "DAT.F $7, $1",
            "DAT.F $0, $1",
            "DAT.F $9, $2",
            "DAT.F $0, $2"
        ]
    );
    let start = |source| assemble(source, &Rules::classic()).unwrap().start;
    assert_eq!(start("org 1\n nop\n nop\n end 0"), 1);
    assert_eq!(start(" nop\n nop\n end 1"), 1);
    assert_eq!(start("org 0\n nop\n nop\n end 1"), 1);
    // A counter goes into an EQU where that is used, not where it is defined.
    let defined_inside = "i for 2\nc&i equ i*10\n rof\n dat c01, c02\ni for 2\n dat c01, c02\n rof";
    assert_eq!(
        listing(defined_inside),
        ["DAT.F $0, $0", "DAT.F $10, $10", "DAT.F $20, $20"]
    );
    // The counters around the use count, and names are joined first.
    let joined = "i for 2\nd&i equ 5\nc&i equ d&i+i\n dat c&i, i\n rof";
    assert_eq!(listing(joined), ["DAT.F $6, $1", "DAT.F $7, $2"]);
    let whole_lines = "k for 2\ns&k equ jmn k, {k\n s&k\n rof";
    assert_eq!(listing(whole_lines), ["JMN.B $1, {1", "JMN.B $2, {2"]);
    // Behind an instruction, ;assert is only a comment.
    assert_eq!(listing("dat 1 ;assert 0"), ["DAT.F #0, $1"]);
    assert_eq!(listing("dat 9>3>1, 3<8<2"), ["DAT.F $0, $1"]);
}

#[test]
fn a_name_defined_twice_is_a_mistake() {
    let found = problems("x mov 0, x\nx mov 0, x\nn equ 1\nn equ 2\n dat n, n");
    assert_eq!(
        found,
        [
            "line 2: 'x' is already defined",
            "line 4: 'n' is already defined"
        ]
    );
    for source in ["CORESIZE equ 5\n dat 0", "CORESIZE dat 1"] {
        assert_eq!(
            problems(source),
            ["line 1: 'CORESIZE' already means something in every warrior"]
        );
    }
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
    assert!(
        elsewhere[0].contains("made for other rules"),
        "{elsewhere:?}"
    );
}

#[test]
fn every_mistake_is_reported_with_its_line() {
    let found = problems("start mov 0 1\n add.q #1, 2\n\n jmp nowhere\n sub 1");
    let lines: Vec<&str> = found.iter().map(|p| p.split(':').next().unwrap()).collect();
    assert_eq!(lines, ["line 1", "line 2", "line 4", "line 5"], "{found:?}");
}

/// Every one of these once took minutes, gigabytes, or the stack.
#[test]
fn hostile_sources_are_refused_quickly() {
    let doubling: String = (1..60)
        .map(|i| format!("e{i} equ e{0}+e{0}\n", i - 1))
        .collect();
    let growing: String = (1..40)
        .map(|i| format!("g{i} equ g{0}\n equ g{0}\n", i - 1))
        .collect();
    let chain: String = (0..4000)
        .map(|i| format!("e{i} equ e{}\n", i + 1))
        .collect();
    let sum = |bytes: usize| "1+".repeat(bytes / 2) + "1";
    let names = |count: usize, joined: &str| -> String {
        (0..count).map(|i| format!("n{i}{joined}\n")).collect()
    };
    let sources = [
        format!("e0 equ 1\n{doubling} dat e59"),
        "a equ b\nb equ a\n dat a".into(),
        "loop equ loop\nloop".into(),
        "twice equ twice\n equ twice\ntwice".into(),
        format!("x equ x {}\nx", sum(1000)),
        format!("x equ x {}\nx", sum(60_000)),
        format!("x equ dat {}\n equ x\nx", sum(60_000)),
        format!("x equ dat {}\n{}", sum(32_000), "x\n".repeat(16_000)),
        format!("x equ {}\n dat {}x", "n".repeat(50_000), "x+".repeat(7000)),
        format!("g0 equ dat 0\n{growing}g39"),
        "for 20000\n".repeat(30) + "dat 0\n" + &"rof\n".repeat(30),
        format!("for 100000\n dat {}\n rof", sum(65_000)),
        format!("i for 100000\n dat {}\n rof", sum(65_000)),
        format!("e0 equ i\n{doubling}i for 9\n dat e59\n rof"),
        "a equ b+i\nb equ a+i\ni for 9\n dat a, b\n rof".into(),
        format!("{chain}e4000 equ i\nfor 40000\ni for 1\nrof\nrof"),
        format!("i for 324\n{}\n rof\n dat 0", "qab&i ".repeat(9500)),
        format!(
            "i for 98\n{}&i equ 1\n{} rof\n dat 0",
            "n".repeat(55_000),
            " equ\n".repeat(990)
        ),
        // Loops opened by the text of an EQU around itself.
        "x equ j for 1\n equ x\n equ rof\nx\n dat 0".into(),
        format!(
            "x equ j for 1{}\n equ x\n equ rof\nx\n dat 0",
            "+a".repeat(150)
        ),
        format!("{} equ 1\n{} dat 0", names(4000, ""), " equ\n".repeat(6000)),
        format!(
            "i for 6\n{} equ 1\n{} rof\n dat 0",
            names(3000, "&i"),
            " equ\n".repeat(6000)
        ),
        format!("dat {}1{}", "(".repeat(30_000), ")".repeat(30_000)),
        format!("dat {}1", "a=".repeat(30_000)),
        format!("dat {}1", "-".repeat(60_000)),
        "dat 9223372036854775807 * 2".into(),
        "dat (0-9223372036854775807-1) / -1".into(),
        "dat 99999999999999999999".into(),
        "dat 1/0".into(),
        "for 99999999999\n dat 0\n rof".into(),
        format!("for 20\n dat {}\n rof", "9".repeat(60_000)),
        "for 5\n dat 0".into(),
        "é dat 0".into(),
        "n for 2\n dat 0, &é\n rof".into(),
        "x".repeat(MAX_SOURCE + 1),
        String::new(),
    ];
    // Only odd, not wrong.
    let odd = [
        "for 9223372036854775807\n rof\n dat 0".to_owned(),
        format!("{} for 99000\n\n rof\n dat 0", "n".repeat(60_000)),
    ];
    let refused = sources.iter().map(|source| (source, false));
    for (source, fine) in refused.chain(odd.iter().map(|source| (source, true))) {
        let shown: String = source.chars().take(60).collect();
        // Refused for what is in it, not for its size; one is too long on purpose.
        assert!(source.len() <= MAX_SOURCE + 1, "{shown}");
        let begun = Instant::now();
        let result = assemble(source, &Rules::classic());
        assert_eq!(result.is_ok(), fine, "{shown}");
        for problem in result.err().into_iter().flatten() {
            assert!(problem.message.len() < 1000, "{shown}");
        }
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(2), "{shown}: {took:?}");
    }
}
