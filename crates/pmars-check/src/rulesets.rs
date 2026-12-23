//! `rulesets`: both kinds of battle under the exact rules of every ruleset Segfight comes with.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

use segfight_core::{Op, Rules, assemble, rulesets};

use crate::battle::{RULESET, contest, record};
use crate::corpus;
use crate::pmars::Pmars;
use crate::state::{Kinds, arm, settle};
use crate::util::{Random, parallel};

/// Matchups per ruleset that `--record` keeps.
const RECORDED: usize = 20;

pub struct Options {
    pub seed: u64,
    pub first: usize,
    /// Battles under each ruleset.
    pub count: usize,
    /// Places tried for each matchup of published warriors.
    pub positions: usize,
    /// Only this ruleset.
    pub only: Option<String>,
    pub record: bool,
}

enum Agreement {
    Generated { over: bool, kinds: Kinds },
    Published { results: [u32; 3], row: String },
}

pub fn run(pmars: &Pmars, options: &Options) -> Result<bool, String> {
    let mut sources = Vec::new();
    for entry in corpus::listed()? {
        let source = fs::read(corpus::folder().join(&entry.file))
            .map_err(|e| format!("{}: {e}; run scripts/fetch-warriors.sh", entry.file))?;
        sources.push((entry.file, String::from_utf8_lossy(&source).into_owned()));
    }
    let chosen: Vec<(usize, &Rules)> = rulesets::all()
        .enumerate()
        .filter(|(_, rules)| options.only.as_ref().is_none_or(|id| *id == rules.id))
        .collect();
    if chosen.is_empty() {
        return Err("there is no such ruleset".into());
    }
    println!("ruleset          size  length   turns  processes  distance  fighters  banned");
    let mut rows = String::new();
    let mut fine = true;
    for (index, rules) in chosen {
        let banned: Vec<&str> = rules.banned.iter().map(|op: &Op| op.text()).collect();
        println!(
            "{:<14} {:>6} {:>7} {:>7} {:>10} {:>9} {:>9}  {}",
            rules.id,
            rules.core_size,
            rules.max_length,
            rules.max_turns,
            rules.max_processes,
            rules.min_distance,
            rules.fighters,
            if banned.is_empty() {
                "-".into()
            } else {
                banned.join(" ")
            }
        );
        fine &= check(pmars, options, index, rules, &sources, &mut rows);
    }
    if options.record && fine {
        record(&rows, true)?;
    }
    println!("seed {}", options.seed);
    Ok(fine)
}

fn check(
    pmars: &Pmars,
    options: &Options,
    index: usize,
    rules: &Rules,
    sources: &[(String, String)],
    rows: &mut String,
) -> bool {
    // Warriors that need other rules say so with `;assert`; bans and lengths rule out more.
    let pool: Vec<&str> = sources
        .iter()
        .filter(|(_, source)| assemble(source, rules).is_ok())
        .map(|(file, _)| file.as_str())
        .collect();
    let shown = AtomicUsize::new(0);
    let results = parallel(options.count, |dir, case| {
        let number = options.first + case;
        let mut random = Random::new(options.seed, index << 32 | number);
        // Even cases are generated, odd ones published.
        if number % 2 == 1 && !pool.is_empty() {
            matchup(pmars, dir, options, rules, &pool, &mut random).map_err(Some)
        } else {
            generated(pmars, dir, rules, number / 2, &shown, &mut random)
        }
    });

    let (mut made, mut over, mut published, mut failed) = (0, 0, 0, 0);
    let mut kinds = Kinds::new();
    let mut totals = [0; 3];
    for (case, result) in results.into_iter().enumerate() {
        match result {
            Ok(Agreement::Generated {
                over: ended,
                kinds: seen,
            }) => {
                made += 1;
                over += usize::from(ended);
                kinds.extend(seen);
            }
            Ok(Agreement::Published { results, row }) => {
                published += 1;
                if published <= RECORDED {
                    *rows += &row;
                }
                for (total, result) in totals.iter_mut().zip(results) {
                    *total += result;
                }
            }
            Err(report) => {
                failed += 1;
                if let Some(report) = report.filter(|_| failed <= 10) {
                    println!(
                        "--- rulesets --only {} --seed {} --first {} --count 1\n{report}",
                        rules.id,
                        options.seed,
                        options.first + case
                    );
                }
            }
        }
    }
    let [wins, losses, ties] = totals;
    println!(
        "    {failed} differ; {made} generated agree ({over} to the end, {} instruction kinds); \
         {published} matchups of {} published warriors agree (won {wins}, lost {losses}, tied {ties})",
        kinds.len(),
        pool.len()
    );
    failed == 0
}

fn generated(
    pmars: &Pmars,
    dir: &Path,
    rules: &Rules,
    number: usize,
    shown: &AtomicUsize,
    random: &mut Random,
) -> Result<Agreement, Option<String>> {
    let case = arm(random, rules.clone(), number);
    let turns = match random.within(0, 3) {
        0 => random.within(1, 400),
        1 => random.within(1, rules.max_turns),
        _ => rules.max_turns,
    };
    let (agreed, kinds) = settle(pmars, dir, case, turns, shown)?;
    Ok(Agreement::Generated {
        over: agreed.over,
        kinds,
    })
}

fn matchup(
    pmars: &Pmars,
    dir: &Path,
    options: &Options,
    rules: &Rules,
    pool: &[&str],
    random: &mut Random,
) -> Result<Agreement, String> {
    let names: Vec<&str> = (0..rules.fighters).map(|_| random.pick(pool)).collect();
    let label = format!("{RULESET}{}", rules.id);
    let report = contest(
        pmars,
        dir,
        &label,
        rules.clone(),
        &names,
        options.positions,
        random,
    )?;
    Ok(Agreement::Published {
        results: report.results,
        row: report.recorded,
    })
}
