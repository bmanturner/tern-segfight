//! `battle`: published warriors against each other, in both simulators or against recorded results.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use segfight_core::{Rules, Setup, assemble, rulesets};

use crate::corpus::{self, CATEGORIES, Entry};
use crate::pmars::{Battle, Pmars};
use crate::simulate::{Case, fingerprint};
use crate::util::{Random, parallel, root};

pub struct Options {
    pub seed: u64,
    pub first: usize,
    pub count: usize,
    /// Places tried for each matchup, as in [`contest`].
    pub positions: usize,
    pub record: bool,
}

pub struct Report {
    /// Wins, losses and ties of the first warrior.
    pub results: [u32; 3],
    /// A row for `expected.tsv`.
    pub recorded: String,
}

/// Comes before the id of a built-in ruleset in `expected.tsv`.
pub const RULESET: &str = "ruleset:";

fn expected_file() -> PathBuf {
    root().join("crates/pmars-check/expected.tsv")
}

/// Replaces the recorded battles under rulesets, or else all the others.
pub fn record(rows: &str, rulesets: bool) -> Result<(), String> {
    let old = fs::read_to_string(expected_file()).unwrap_or_default();
    let kept: String = old
        .lines()
        .filter(|line| !line.starts_with('#') && line.starts_with(RULESET) != rulesets)
        .map(|line| format!("{line}\n"))
        .collect();
    let (others, of_rulesets) = if rulesets {
        (&*kept, rows)
    } else {
        (rows, &*kept)
    };
    let text = format!(
        "# rules\twarriors\tpositions\tfirst\tsurvivors\tturns\tmemory\n{others}{of_rulesets}"
    );
    fs::write(expected_file(), text).map_err(|e| e.to_string())
}

pub fn run(pmars: &Pmars, options: &Options) -> Result<bool, String> {
    let entries = corpus::listed()?;
    let reports = parallel(options.count, |dir, case| {
        check(pmars, dir, &entries, options, options.first + case)
    });
    let mut totals: BTreeMap<&str, (u32, [u32; 3])> = BTreeMap::new();
    let mut failed = 0;
    let mut expected = String::new();
    for (case, report) in reports.into_iter().enumerate() {
        match report {
            Ok((category, report)) => {
                let (battles, results) = totals.entry(category).or_default();
                *battles += 1;
                for (total, result) in results.iter_mut().zip(report.results) {
                    *total += result;
                }
                expected += &report.recorded;
            }
            Err(text) => {
                failed += 1;
                if failed <= 10 {
                    let number = options.first + case;
                    println!(
                        "--- battle {number} (--seed {} --first {number} --count 1)\n{text}",
                        options.seed
                    );
                }
            }
        }
    }
    for (category, (battles, [wins, losses, ties])) in totals {
        println!(
            "{category}: {battles} matchups agree; first warrior won {wins}, lost {losses}, tied {ties}"
        );
    }
    println!(
        "battle: {} matchups agree, {failed} differ (seed {})",
        options.count - failed,
        options.seed
    );
    if options.record && failed == 0 {
        record(&expected, false)?;
    }
    Ok(failed == 0)
}

fn check(
    pmars: &Pmars,
    dir: &Path,
    entries: &[Entry],
    options: &Options,
    number: usize,
) -> Result<(&'static str, Report), String> {
    let mut random = Random::new(options.seed, number);
    let category = CATEGORIES[number % CATEGORIES.len()];
    let pool: Vec<&Entry> = entries
        .iter()
        // There are few multi-warrior specialists, so other '94 warriors join them.
        .filter(|entry| {
            entry.category == category || (category == "multi" && entry.category == "94nop")
        })
        .collect();
    let mut rules = corpus::rules(category);
    if category == "multi" {
        rules.fighters = random.within(3, 10);
    }
    let fighters: Vec<&Entry> = (0..rules.fighters)
        .map(|_| {
            let specialists = pool
                .iter()
                .filter(|entry| entry.category == category)
                .count() as u32;
            let nth = random.within(0, specialists - 1) as usize;
            if category == "multi" && random.chance(50) {
                random.pick(&pool)
            } else {
                pool.iter()
                    .filter(|entry| entry.category == category)
                    .nth(nth)
                    .expect("it was counted")
            }
        })
        .collect();
    let names: Vec<&str> = fighters.iter().map(|entry| entry.file.as_str()).collect();
    let report = contest(
        pmars,
        dir,
        category,
        rules,
        &names,
        options.positions,
        &mut random,
    )?;
    Ok((category, report))
}

/// Compares a matchup at some random places: at the first also memory and processes, at every place who
/// survives.
pub fn contest(
    pmars: &Pmars,
    dir: &Path,
    label: &str,
    rules: Rules,
    names: &[&str],
    positions: usize,
    random: &mut Random,
) -> Result<Report, String> {
    let matchup = format!("{label}: {}", names.join(" against "));
    let mut case = load(rules, names)?;
    let mut results = [0; 3];
    let mut recorded = String::new();
    for nth in 0..positions {
        let rules = &case.rules;
        case.place = random.within(rules.min_distance, rules.core_size - rules.min_distance);
        case.first = random.within(0, names.len() as u32 - 1) as usize;
        let (survivors, cut) = if nth == 0 || names.len() > 2 {
            let turns = case.rules.max_turns;
            let agreed = case.compare(pmars, dir, turns).map_err(|found| {
                let (turn, mismatch) = case.first_mismatch(pmars, dir, turns, found);
                format!("{matchup}\nturn {turn}: {}", case.describe(&mismatch))
            })?;
            if nth == 0 {
                recorded = row(
                    label,
                    names,
                    &agreed.setup,
                    &agreed.survivors,
                    agreed.turns,
                    agreed.cut,
                    agreed.fingerprint,
                );
            }
            (agreed.survivors, agreed.cut)
        } else {
            let setup = case.setup(&[0, case.place]);
            let game = case.play(&setup, u32::MAX);
            ((0..names.len()).map(|who| game.alive(who)).collect(), false)
        };
        let files = case.save(dir);
        let battle = Battle {
            rules: &case.rules,
            files: &files,
            place: case.place,
        };
        let theirs = pmars.survivors(dir, &battle)?.map(|listed| {
            let mut theirs = listed.clone();
            for (who, survives) in case.listed().zip(listed) {
                theirs[who] = survives;
            }
            theirs
        });
        let agree = match &theirs {
            // A battle pMARS cuts short may still see a death in the turn it does not finish.
            Some(theirs) if cut => theirs.iter().zip(&survivors).all(|(a, b)| a <= b),
            Some(theirs) => *theirs == survivors,
            None => cut,
        };
        if !agree {
            return Err(format!(
                "{matchup}\nplace {}: survivors {survivors:?} here, {theirs:?} in pMARS",
                case.place
            ));
        }
        let result = match (survivors[0], survivors[1..].contains(&true)) {
            (true, false) => 0,
            (false, _) => 1,
            (true, true) => 2,
        };
        results[result] += 1;
    }
    Ok(Report { results, recorded })
}

fn load(rules: Rules, names: &[&str]) -> Result<Case, String> {
    let mut sources = Vec::new();
    let mut warriors = Vec::new();
    for name in names {
        let source = fs::read(corpus::folder().join(name))
            .map_err(|e| format!("{name}: {e}; run scripts/fetch-warriors.sh"))?;
        let warrior = assemble(&String::from_utf8_lossy(&source), &rules)
            .map_err(|problems| format!("{name} does not assemble here: {}", problems[0]))?;
        sources.push(source);
        warriors.push(warrior);
    }
    Ok(Case {
        rules,
        sources,
        warriors,
        place: 0,
        first: 0,
    })
}

fn row(
    category: &str,
    names: &[&str],
    setup: &Setup,
    survivors: &[bool],
    turns: u32,
    cut: bool,
    memory: u64,
) -> String {
    let mut row = format!("{category}\t{}\t", names.join("|"));
    for (nth, position) in setup.positions.iter().enumerate() {
        let _ = write!(row, "{}{position}", if nth > 0 { "," } else { "" });
    }
    let survivors: String = survivors
        .iter()
        .map(|&alive| if alive { '1' } else { '0' })
        .collect();
    let _ = writeln!(
        row,
        "\t{}\t{survivors}\t{turns}{}\t{memory:016x}",
        setup.first,
        if cut { "+" } else { "" }
    );
    row
}

/// Replays the battles recorded from pMARS, without pMARS.
pub fn replay() -> Result<bool, String> {
    let text = fs::read_to_string(expected_file())
        .map_err(|e| format!("{}: {e}", expected_file().display()))?;
    let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
    let results = parallel(rows.len(), |_, at| {
        let mut fields = rows[at].split('\t');
        let mut field = || fields.next().ok_or("a row is too short");
        let (category, names, positions) = (field()?, field()?, field()?);
        let names: Vec<&str> = names.split('|').collect();
        let positions = positions
            .split(',')
            .map(str::parse)
            .collect::<Result<_, std::num::ParseIntError>>()
            .map_err(|e| e.to_string())?;
        let rules = match category.strip_prefix(RULESET) {
            Some(id) => rulesets::find(id)
                .ok_or("there is no such ruleset any more")?
                .clone(),
            None => Rules {
                fighters: names.len() as u32,
                ..corpus::rules(category)
            },
        };
        let case = load(rules, &names)?;
        let setup = Setup {
            positions,
            first: field()?.parse().map_err(|_| "an odd first warrior")?,
        };
        // A + marks a battle in which pMARS stops early, in the middle of the turn after these.
        let cut = field()
            .and(field())?
            .strip_suffix('+')
            .map(str::parse)
            .transpose();
        let cut = cut.map_err(|e: std::num::ParseIntError| e.to_string())?;
        let game = case.play(&setup, cut.unwrap_or(u32::MAX));
        let alive: Vec<bool> = (0..names.len()).map(|who| game.alive(who)).collect();
        let ours = row(
            category,
            &names,
            &setup,
            &alive,
            game.turn(),
            cut.is_some(),
            fingerprint(game.core()),
        );
        if ours.trim_end() == rows[at] {
            Ok(())
        } else {
            Err(format!("expected {}\ngot      {ours}", rows[at]))
        }
    });
    let failures: Vec<String> = results
        .into_iter()
        .filter_map(|result: Result<(), String>| result.err())
        .collect();
    for failure in failures.iter().take(10) {
        println!("---\n{failure}");
    }
    println!(
        "expected: {} recorded battles agree, {} differ",
        rows.len() - failures.len(),
        failures.len()
    );
    Ok(failures.is_empty())
}
