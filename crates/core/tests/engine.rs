//! What pMARS cannot check: Segfight's own instructions and where warriors are placed.

use segfight_core::{Match, Op, Rules, Setup, Warrior, assemble};

fn experimental() -> Rules {
    Rules {
        extensions: true,
        ..Rules::classic()
    }
}

fn build(source: &str) -> Warrior {
    assemble(source, &experimental()).unwrap_or_else(|problems| panic!("{source}\n{problems:?}"))
}

/// Runs `one` at 0 and `two` at 1000 for some turns.
fn duel(one: &str, two: &str, turns: u32) -> Match {
    let setup = Setup {
        positions: vec![0, 1000],
        first: 0,
    };
    let mut game = Match::new(&experimental(), &[&build(one), &build(two)], &setup);
    game.run_turns(turns);
    game
}

fn cell(game: &Match, address: usize) -> String {
    game.core()[address].signed(8000)
}

const WAIT: &str = "jmp 0";

#[test]
fn swp_exchanges_the_fields_its_modifier_names() {
    for (modifier, first, second) in [
        ("a", "DAT.F #3, #2", "MOV.I $1, $4"),
        ("b", "DAT.F #1, #4", "MOV.I $3, $2"),
        ("ab", "DAT.F #4, #2", "MOV.I $3, $1"),
        ("ba", "DAT.F #1, #3", "MOV.I $2, $4"),
        ("f", "DAT.F #3, #4", "MOV.I $1, $2"),
        ("x", "DAT.F #4, #3", "MOV.I $2, $1"),
        ("i", "MOV.I $3, $4", "DAT.F #1, #2"),
    ] {
        let source = format!("swp.{modifier} 2, 3\n jmp 0\n dat #1, #2\n mov.i 3, 4");
        let game = duel(&source, WAIT, 1);
        assert_eq!(cell(&game, 2), first, "swp.{modifier}");
        assert_eq!(cell(&game, 3), second, "swp.{modifier}");
    }
}

#[test]
fn swp_works_within_one_cell_and_keeps_its_operands_counting() {
    let after = |source: &str, address| cell(&duel(source, WAIT, 1), address);
    // The form everybody tries first swaps its own two numbers.
    assert_eq!(after("swp #1, #2\n jmp 0", 0), "SWP.AB #2, #1");
    for modifier in ["ab", "ba", "x"] {
        let source = format!("swp.{modifier} 2, 2\n jmp 0\n dat #1, #2");
        assert_eq!(after(&source, 2), "DAT.F #2, #1", "swp.{modifier}");
    }
    assert_eq!(after("swp.a 2, 2\n jmp 0\n dat #1, #2", 2), "DAT.F #1, #2");
    // The increment stays, as it does with MOV.
    for op in ["mov", "swp"] {
        let source = format!("{op}.a 2, >2\n jmp 0\n dat #7, #1\n dat #7, #1");
        assert_eq!(after(&source, 2), "DAT.F #7, #2", "{op}");
    }
}

#[test]
fn jme_jumps_only_for_cells_an_enemy_wrote_last() {
    let looks_at = |target: &str| {
        let source = format!("jme 5, {target}\n jmp 0");
        duel(&source, WAIT, 1).queue(0)
    };
    assert_eq!(looks_at("1000"), [5], "the enemy's own code");
    assert_eq!(looks_at("1"), [1], "my own code");
    assert_eq!(looks_at("500"), [1], "a cell nobody wrote");

    // The enemy overwrites one of my cells: now it counts as theirs.
    let game = duel("nop\n jme 5, 1\n dat 0, 0", "mov 0, -998\n jmp 0", 2);
    assert_eq!(game.queue(0), [6]);
}

#[test]
fn a_guard_stops_one_enemy_write_and_no_write_of_its_owner() {
    let bomber = "mov bomb, -900\n jmp 0\nbomb dat #7, #7";
    // Address 100 is 100 cells after the first warrior and 900 before the second.
    let once = duel("grd 100\n jmp 0", &format!("nop\n{bomber}"), 2);
    assert_eq!(
        cell(&once, 101),
        "DAT.F #7, #7",
        "only the guarded cell is safe"
    );

    let guarded = duel("grd 101\n jmp 0", &format!("nop\n{bomber}"), 2);
    assert_eq!(cell(&guarded, 101), "DAT.F $0, $0");

    let twice = "nop\n mov bomb, -900\n mov bomb, -901\n jmp 0\nbomb dat #7, #7";
    let spent = duel("grd 101\n jmp 0", twice, 3);
    assert_eq!(
        cell(&spent, 101),
        "DAT.F #7, #7",
        "the second write gets through"
    );

    let mine = duel("grd 101\n mov 2, 100\n jmp 0\n dat #1, #1", WAIT, 2);
    assert_eq!(cell(&mine, 101), "DAT.F #1, #1");
}

#[test]
fn a_guard_also_stops_an_enemy_decrement() {
    // The pointer keeps its value, so the enemy's bomb lands one cell further on.
    let bomber = "nop\n mov 2, <-900\n jmp 0\n dat #7, #7";
    let free = duel("nop\n jmp 0", bomber, 2);
    assert_eq!(cell(&free, 101), "DAT.F $0, $-1");
    assert_eq!(cell(&free, 100), "DAT.F #7, #7");

    let guarded = duel("grd 101\n jmp 0", bomber, 2);
    assert_eq!(
        cell(&guarded, 101),
        "DAT.F #7, #7",
        "guard spent, then the bomb"
    );
}

#[test]
fn own_instructions_need_experimental_rules_and_bans_hold() {
    let classic = Rules::classic();
    let problems = assemble("grd 5\n swp $1, $2\n jmp 0", &classic);
    // `grd 5` has no address mode that gives it away; it still must not assemble.
    assert!(problems.is_err());

    // Before Segfight these were ordinary labels, and still are elsewhere.
    let labels = assemble("swp mov swp, swp + 1\ngrd: jmp swp", &classic).unwrap();
    assert_eq!(labels.code.len(), 2);

    let no_split = Rules {
        banned: vec![Op::Spl],
        ..classic
    };
    let problems = assemble("mov 0, 1\n spl 0\n jmp 0", &no_split).unwrap_err();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 2);
}

#[test]
fn random_setups_keep_the_warriors_apart() {
    let tight = Rules {
        core_size: 1003,
        fighters: 10,
        ..Rules::classic()
    };
    tight.check().unwrap();
    for rules in [Rules::classic(), tight] {
        let fighters = rules.fighters as usize;
        let mut firsts = vec![0; fighters];
        for seed in 0..2000 {
            let setup = Setup::random(&rules, fighters, seed);
            assert_eq!(setup, Setup::random(&rules, fighters, seed));
            firsts[setup.first] += 1;
            let mut sorted = setup.positions;
            sorted.sort_unstable();
            for (i, &at) in sorted.iter().enumerate() {
                assert!(at < rules.core_size);
                let next = sorted[(i + 1) % fighters];
                let gap = (next + rules.core_size - at) % rules.core_size;
                assert!(gap >= rules.min_distance, "seed {seed}: {sorted:?}");
            }
        }
        // Everyone gets to go first about equally often.
        let fair = 2000 / fighters;
        assert!(
            firsts.iter().all(|n| (fair / 2..fair * 2).contains(n)),
            "{firsts:?}"
        );
    }
}
