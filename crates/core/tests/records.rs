use std::collections::HashSet;

use segfight_core::{Fighter, Op, Record, RecordError, Rules, Setup, assemble, house, rulesets};

const DWARF: &str = "add #4, 3\n mov 2, @2\n jmp -2\n dat 0, 0";
const PAPER: &str = "spl 1\n spl 1\n spl @0, >1000\n mov }-1, >-1\n mov }-2, >-2\n jmp -3, <300";

fn fighter(name: &str, source: &str) -> Fighter {
    Fighter {
        name: name.into(),
        player: String::new(),
        source: source.into(),
    }
}

fn record(rules: &Rules, seed: u64) -> Record {
    let fighters = vec![fighter("Dwarf", DWARF), fighter("Paper", PAPER)];
    Record::new(rules, fighters, Setup::random(rules, 2, seed)).unwrap()
}

#[test]
fn a_record_read_back_plays_the_same_match() {
    for seed in 0..20 {
        let original = record(rulesets::classic(), seed);
        let text = serde_json::to_string(&original).unwrap();
        assert!(!text.contains("null"), "Tern's JSON has no null");
        let copy: Record = serde_json::from_str(&text).unwrap();
        let again = Record::new(&copy.rules, copy.fighters, copy.setup).unwrap();
        assert_eq!(again.outcome, original.outcome);
    }
}

/// The same numbers on every computer and in every build. If a change to the simulator moves them,
/// raise `ENGINE_VERSION`.
#[test]
fn known_matches_come_out_as_always() {
    let seen: Vec<String> = (0..3)
        .map(|seed| {
            let outcome = record(rulesets::classic(), seed).outcome;
            format!(
                "{} {:?} {}",
                outcome.turns, outcome.winner, outcome.fingerprint
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            "80000 None 62f1d1934193d64e",
            "80000 None 627a41d0b6f2adaa",
            "8692 Some(1) c813dff6805f1715",
        ]
    );
}

#[test]
fn records_that_make_no_sense_are_refused() {
    let good = record(rulesets::classic(), 1);
    let broken = |change: fn(&mut Record)| {
        let mut record = good.clone();
        change(&mut record);
        record.warriors().expect_err("refused")
    };
    assert_eq!(broken(|r| r.engine += 1), RecordError::OtherVersion);
    for change in [
        (|r| r.setup.positions = vec![0, 50]) as fn(&mut Record),
        |r| r.setup.positions = vec![0, 7950],
        |r| r.setup.positions = vec![0, 8000],
        |r| r.setup.positions = vec![0],
        |r| r.setup.first = 2,
        |r| r.fighters.clear(),
        |r| r.rules.core_size = 0,
        |r| r.rules.max_processes = 0,
        |r| r.rules.name = "n".repeat(900_000),
        |r| r.rules.banned = vec![Op::Nop; 150_000],
    ] {
        assert!(matches!(broken(change), RecordError::Broken(_)));
    }
    let bad_source = broken(|r| r.fighters[1].source = "what".into());
    assert!(matches!(bad_source, RecordError::Source { fighter: 1, .. }));
}

#[test]
fn built_in_rulesets_are_playable_and_distinct() {
    let mut ids = HashSet::new();
    for rules in rulesets::all() {
        rules
            .check()
            .unwrap_or_else(|why| panic!("{}: {why}", rules.id));
        assert!(ids.insert(&rules.id), "{} appears twice", rules.id);
        // Tern's canvas stays smooth up to about this many cells.
        assert!(rules.core_size <= 25_000);
        // Something can always be written to memory, and some warrior is legal.
        assemble("djn.f 0, <1\n spl 0", rules)
            .or_else(|_| assemble("nop >1, >1", rules))
            .unwrap();
    }
    // A year.
    assert_eq!(rulesets::weekly().len(), 52);
    assert_eq!(rulesets::classic(), &Rules::classic());
}

#[test]
fn rules_with_an_unknown_field_are_refused() {
    let mut value = serde_json::to_value(rulesets::classic()).unwrap();
    value["read_limit"] = 500.into();
    assert!(serde_json::from_value::<Rules>(value).is_err());
}

#[test]
fn house_warriors_are_legal_named_and_enough_for_every_ruleset() {
    for source in house::SOURCES {
        assert!(source.starts_with(";redcode-94\n;name "));
        assert!(rulesets::all().any(|rules| assemble(source, rules).is_ok()));
    }
    for rules in rulesets::all() {
        let fit = house::SOURCES
            .iter()
            .filter(|source| assemble(source, rules).is_ok())
            .count();
        assert!(fit >= 3, "{} has {fit}", rules.id);
    }
}
