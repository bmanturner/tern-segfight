//! Compares Segfight's assembler and simulator with pMARS, the reference implementation.

mod asm;
mod battle;
mod corpus;
mod pmars;
mod rulesets;
mod simulate;
mod source;
mod state;
mod util;

use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use pmars::Pmars;

const USAGE: &str = "\
usage: pmars-check <command> [options]

commands
  asm        compare assembled code: the listed warriors, then --count random sources
               --all     every downloaded warrior, not only the listed ones
               --files   the given files instead: asm --files a.red b.red
  state      compare all of memory and every process after random battles
  battle     compare battles between published warriors
               --positions N   places tried for each matchup (4)
               --record        write the results to expected.tsv
  rulesets   do both under the exact rules of every built-in ruleset, --count battles each
               --only ID       just this ruleset
               --positions N   as above
               --record        write some of the results to expected.tsv
  expected   replay the battles in expected.tsv; needs the warriors but not pMARS
  manifest   choose warriors among the downloaded ones and write warriors.tsv

options
  --count N  how many cases (asm 5000, state 3000, battle 400, rulesets 400)
  --seed N   repeat an earlier run
  --first N  skip the cases before this one

First run scripts/get-pmars.sh and scripts/fetch-warriors.sh.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (mut seed, mut count, mut first, mut positions) = (None, None, 0, 4);
    let (mut all, mut record) = (false, false);
    let (mut files, mut only) = (None, None);
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        let mut number = || {
            rest.next()
                .and_then(|n| n.parse::<u64>().ok())
                .ok_or_else(|| format!("{arg} needs a number\n\n{USAGE}"))
        };
        match arg.as_str() {
            "--seed" => seed = Some(number()?),
            "--count" => count = Some(number()? as usize),
            "--first" => first = number()? as usize,
            "--positions" => positions = number()?.max(1) as usize,
            "--all" => all = true,
            "--record" => record = true,
            "--only" => only = Some(rest.next().ok_or("--only needs a ruleset's id")?.clone()),
            "--files" => files = Some(rest.by_ref().cloned().collect::<Vec<_>>()),
            _ => return Err(format!("unknown option {arg}\n\n{USAGE}")),
        }
    }
    let seed = seed.unwrap_or_else(|| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("it is after 1970");
        u64::from(now.subsec_nanos()) ^ now.as_secs()
    });
    let pmars = || Pmars::find(&util::ext());
    match args.first().map(String::as_str) {
        Some("asm") => asm::run(&pmars()?, seed, first, count.unwrap_or(5000), all, files),
        Some("state") => Ok(state::run(&pmars()?, seed, first, count.unwrap_or(3000))),
        Some("battle") => battle::run(
            &pmars()?,
            &battle::Options {
                seed,
                first,
                count: count.unwrap_or(400),
                positions,
                record,
            },
        ),
        Some("rulesets") => rulesets::run(
            &pmars()?,
            &rulesets::Options {
                seed,
                first,
                count: count.unwrap_or(400),
                positions,
                only,
                record,
            },
        ),
        Some("expected") => battle::replay(),
        Some("manifest") => corpus::write_manifest(&pmars()?).map(|()| true),
        _ => Err(USAGE.into()),
    }
}
