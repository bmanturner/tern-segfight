//! `state`: random warriors, compared cell by cell and process by process.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use segfight_core::{Instr, Mode, Modifier, Op, Rules, Warrior, assemble};

use crate::pmars::Pmars;
use crate::simulate::{Agreed, Case, Mismatch};
use crate::util::{Random, parallel};

/// The instruction kinds seen running: opcode, modifier and both modes.
pub type Kinds = HashSet<[u8; 4]>;

pub fn run(pmars: &Pmars, seed: u64, first: usize, count: usize) -> bool {
    let shown = AtomicUsize::new(0);
    let results = parallel(count, |dir, case| {
        check(pmars, dir, seed, first + case, &shown)
    });
    let mut kinds = Kinds::new();
    let (mut over, mut turns, mut deaths, mut failed) = (0, 0, 0, 0);
    let mut by_fighters = [0; 11];
    let mut processes = [0; 2];
    for (case, result) in results.into_iter().enumerate() {
        match result {
            Ok((agreed, seen)) => {
                kinds.extend(seen);
                over += usize::from(agreed.over);
                turns += u64::from(agreed.turns);
                deaths += agreed.survivors.iter().filter(|&&alive| !alive).count();
                for (sum, seen) in processes.iter_mut().zip(agreed.seen) {
                    *sum += seen;
                }
                by_fighters[agreed.survivors.len()] += 1;
            }
            Err(report) => {
                failed += 1;
                if let Some(report) = report {
                    println!(
                        "--- case {} (--seed {seed} --first {0} --count 1)\n{report}",
                        first + case
                    );
                }
            }
        }
    }
    println!(
        "state: {} battles agree, {failed} differ (seed {seed}); {over} played to the end, {turns} turns, \
         {deaths} deaths, {} of {} instruction kinds executed",
        count - failed,
        kinds.len(),
        ops().len() * Modifier::ALL.len() * Mode::ALL.len() * Mode::ALL.len()
    );
    println!(
        "{} processes compared one by one, {} more hidden by the debugger",
        processes[0], processes[1]
    );
    println!(
        "battles by number of warriors, from 1: {:?}",
        &by_fighters[1..]
    );
    failed == 0
}

fn check(
    pmars: &Pmars,
    dir: &Path,
    seed: u64,
    number: usize,
    shown: &AtomicUsize,
) -> Result<(Agreed, Kinds), Option<String>> {
    let mut random = Random::new(seed, number);
    let rules = invent(&mut random);
    let case = arm(&mut random, rules, number);
    let turns = if random.chance(40) {
        case.rules.max_turns
    } else {
        random.within(1, case.rules.max_turns)
    };
    settle(pmars, dir, case, turns, shown)
}

/// Compares after at most `turns` turns. Fails with a report, except once enough were `shown`.
pub fn settle(
    pmars: &Pmars,
    dir: &Path,
    case: Case,
    turns: u32,
    shown: &AtomicUsize,
) -> Result<(Agreed, Kinds), Option<String>> {
    match case.compare(pmars, dir, turns) {
        Ok(agreed) => {
            let mut kinds = Kinds::new();
            let mut game = case.play(&agreed.setup, 0);
            for _ in 0..agreed.turns.min(300) {
                for who in (0..game.fighters()).filter(|&who| game.alive(who)) {
                    let [op, modifier, a_mode, b_mode, ..] =
                        game.core()[game.queue(who)[0] as usize].to_bytes();
                    kinds.insert([op, modifier, a_mode, b_mode]);
                }
                game.run_turns(1);
            }
            Ok((agreed, kinds))
        }
        Err(_) if shown.fetch_add(1, Ordering::Relaxed) >= 10 => Err(None),
        Err(found) => {
            let (case, turn, mismatch) = shrink(pmars, dir, case, turns, found);
            let sources: Vec<_> = case
                .listed()
                .map(|who| String::from_utf8_lossy(&case.sources[who]))
                .collect();
            Err(Some(format!(
                "turn {turn}: {}\n{}",
                case.describe(&mismatch),
                sources.join("\n")
            )))
        }
    }
}

/// Finds the first bad turn, then empties every cell the mismatch does not need.
fn shrink(
    pmars: &Pmars,
    dir: &Path,
    mut case: Case,
    turns: u32,
    found: Mismatch,
) -> (Case, u32, Mismatch) {
    let (mut turn, mut mismatch) = case.first_mismatch(pmars, dir, turns, found);
    for who in 0..case.warriors.len() {
        for at in 0..case.warriors[who].code.len() {
            if case.warriors[who].code[at] == Instr::EMPTY {
                continue;
            }
            let mut codes = codes(&case);
            codes[who].0[at] = Instr::EMPTY;
            let smaller = build(case.rules.clone(), &codes, case.place, case.first);
            if let Err(found) = smaller.compare(pmars, dir, turn) {
                (turn, mismatch) = smaller.first_mismatch(pmars, dir, turn, found);
                case = smaller;
            }
        }
        // Empty cells at either end only make the report longer.
        for front in [false, true] {
            loop {
                let mut codes = codes(&case);
                let (code, start) = &mut codes[who];
                let edge = if front { 0 } else { code.len() - 1 };
                if code.len() == 1 || code[edge] != Instr::EMPTY || *start as usize == edge {
                    break;
                }
                code.remove(edge);
                *start -= u32::from(front);
                let smaller = build(case.rules.clone(), &codes, case.place, case.first);
                let Err(found) = smaller.compare(pmars, dir, turn) else {
                    break;
                };
                (turn, mismatch) = smaller.first_mismatch(pmars, dir, turn, found);
                case = smaller;
            }
        }
    }
    (case, turn, mismatch)
}

fn codes(case: &Case) -> Vec<(Vec<Instr>, u32)> {
    case.warriors
        .iter()
        .map(|warrior| (warrior.code.clone(), warrior.start))
        .collect()
}

/// The opcodes that pMARS has too.
fn ops() -> Vec<Op> {
    Op::ALL
        .iter()
        .copied()
        .filter(|op| !op.is_extension())
        .collect()
}

fn build(rules: Rules, codes: &[(Vec<Instr>, u32)], place: u32, first: usize) -> Case {
    let mut sources = Vec::new();
    let mut warriors: Vec<Warrior> = Vec::new();
    for (who, (code, start)) in codes.iter().enumerate() {
        let mut source = format!(";redcode\n;name W{who}\n;assert 1\nORG {start}\n");
        for instr in code {
            source += &format!("{instr}\n");
        }
        source += "END\n";
        let warrior =
            assemble(&source, &rules).unwrap_or_else(|problems| panic!("{source}{problems:?}"));
        assert_eq!((&warrior.code, warrior.start), (code, *start), "{source}");
        sources.push(source.into_bytes());
        warriors.push(warrior);
    }
    Case {
        rules,
        sources,
        warriors,
        place,
        first,
    }
}

fn invent(random: &mut Random) -> Rules {
    let core_size = match random.within(0, 9) {
        0..=2 => random.within(20, 60),
        3 | 4 => random.within(61, 300),
        5 => random.choose(&[64, 80, 97, 128, 256, 800, 997]),
        6 => random.within(300, 3000),
        7 | 8 => random.choose(&[8000, 8192, 7993]),
        _ => random.choose(&[55_440, 65_535, 32_768, 10_007]),
    };
    let max_length = random.within(1, 25.min(core_size / 2));
    let min_distance = random.within(max_length, (max_length * 2).min(core_size / 2));
    let most = (core_size / min_distance).min(10);
    let fighters = match random.within(0, 9) {
        0 => 1,
        1..=4 => 2,
        _ => random.within(2, most),
    };
    Rules {
        core_size,
        max_length,
        min_distance,
        max_turns: if random.chance(80) {
            random.within(1, 400)
        } else {
            random.within(400, 20_000)
        },
        max_processes: match random.within(0, 5) {
            0 => random.within(1, 3),
            1 | 2 => random.within(2, 20),
            3 => random.choose(&[32, 64, 100]),
            _ => core_size.min(8000),
        },
        fighters,
        ..Rules::classic()
    }
}

/// Makes up warriors that keep to the rules, bans included, but use none of Segfight's own instructions.
pub fn arm(random: &mut Random, rules: Rules, number: usize) -> Case {
    let core_size = rules.core_size;
    let place = random.within(rules.min_distance, core_size - rules.min_distance);
    let mut ops = ops();
    ops.retain(|op| !rules.banned.contains(op));
    let mut loops = vec![Op::Jmp, Op::Jmp, Op::Spl, Op::Djn];
    loops.retain(|op| !rules.banned.contains(op));

    // Over many battles, every kind of instruction is some warrior's first.
    let kinds = ops.len() * Modifier::ALL.len() * Mode::ALL.len() * Mode::ALL.len();
    let mut codes = Vec::new();
    for who in 0..rules.fighters as usize {
        let length = random.within(1, rules.max_length);
        let start = random.within(0, length - 1);
        let mut code: Vec<Instr> = (0..length)
            .map(|at| instruction(random, &rules, at, length, place))
            .collect();
        // Keeps processes from running off the end.
        if length > 1 && random.chance(60) {
            code[length as usize - 1] = Instr {
                op: random.choose(&loops),
                modifier: Modifier::B,
                a_mode: Mode::Direct,
                b_mode: random.choose(Mode::ALL),
                a: (core_size - random.within(1, length - 1)) as u16,
                b: offset(random, &rules, length - 1, length, place),
            };
        }
        let mut kind = (number * 7 + who).wrapping_mul(2_654_435_761) % kinds;
        let mut digit = |base: usize| {
            let digit = kind % base;
            kind /= base;
            digit
        };
        let forced = &mut code[start as usize];
        forced.a_mode = Mode::ALL[digit(8)];
        forced.b_mode = Mode::ALL[digit(8)];
        forced.modifier = Modifier::ALL[digit(7)];
        forced.op = ops[digit(ops.len())];
        codes.push((code, start));
    }
    let first = random.within(0, rules.fighters - 1) as usize;
    build(rules, &codes, place, first)
}

fn instruction(random: &mut Random, rules: &Rules, at: u32, length: u32, place: u32) -> Instr {
    use Op::*;
    let mut ops = vec![
        Mov, Mov, Mov, Mov, Mov, Spl, Spl, Spl, Add, Add, Sub, Sub, Mul, Div, Mod, Jmp, Jmz, Jmn,
        Djn, Djn, Slt, Seq, Sne, Nop, Dat,
    ];
    ops.retain(|op| !rules.banned.contains(op));
    let op = random.choose(&ops);
    Instr {
        op,
        modifier: if op == Mov && random.chance(50) {
            Modifier::I
        } else {
            random.choose(Modifier::ALL)
        },
        a_mode: random.choose(Mode::ALL),
        b_mode: random.choose(Mode::ALL),
        a: offset(random, rules, at, length, place),
        b: offset(random, rules, at, length, place),
    }
}

/// Mostly within or just past the warrior, sometimes in the second warrior, sometimes anywhere.
fn offset(random: &mut Random, rules: &Rules, at: u32, length: u32, place: u32) -> u16 {
    let size = rules.core_size;
    let target = match random.within(0, 19) {
        0..=14 => random.within(0, length + 2),
        15 | 16 => place + random.within(0, length + 2),
        17 => size - place + random.within(0, length + 2),
        _ => random.within(0, size - 1),
    };
    ((target + size - at) % size) as u16
}
