//! The published warriors that `scripts/fetch-warriors.sh` downloads, and the list of those we check.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use segfight_core::{Rules, assemble, rulesets};

use crate::pmars::{Assembled, Pmars};
use crate::util::{ext, parallel, root};

/// A downloaded hill: folder, address of its files, and how many warriors of it to list.
const HILLS: &[(&str, &str, usize)] = &[
    ("94", "94/HILL32", 250),
    ("88", "88/HILL32", 80),
    ("tiny", "TINY/HILL32", 120),
    ("nano", "NANO/HILL32", 120),
    ("x", "X/HILL32", 120),
    ("lp", "LP/HILL32", 60),
    ("odd", "ODD/HILL32", 0),
    ("icws", "ICWS/HILL32", 0),
    ("icws64", "ICWS64/HILL", 0),
];

/// How many listed warriors should fit each ruleset that bans instructions, if there are as many.
const FITTING: usize = 60;

/// The games warriors are listed for.
pub const CATEGORIES: &[&str] = &["94nop", "88", "tiny", "nano", "large", "lp", "multi"];

#[derive(Clone)]
pub struct Entry {
    /// Path within the download folder.
    pub file: String,
    pub category: String,
}

pub fn folder() -> PathBuf {
    ext().join("warriors")
}

fn manifest() -> PathBuf {
    root().join("crates/pmars-check/warriors.tsv")
}

pub fn rules(category: &str) -> Rules {
    let settings = |core_size, max_length, max_turns, max_processes, min_distance| Rules {
        id: category.into(),
        name: category.into(),
        core_size,
        max_length,
        max_turns,
        max_processes,
        min_distance,
        ..Rules::classic()
    };
    match category {
        "tiny" => settings(800, 20, 8000, 800, 20),
        "nano" => settings(80, 5, 800, 80, 5),
        "large" | "x" => settings(55_440, 200, 500_000, 10_000, 200),
        "lp" => settings(8000, 200, 80_000, 8, 200),
        "icws" => settings(8192, 300, 100_000, 8000, 300),
        "icws64" => settings(8192, 300, 100_000, 64, 300),
        _ => settings(8000, 100, 80_000, 8000, 100),
    }
}

pub fn listed() -> Result<Vec<Entry>, String> {
    let text =
        fs::read_to_string(manifest()).map_err(|e| format!("{}: {e}", manifest().display()))?;
    Ok(text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(Entry {
                file: fields.next()?.into(),
                category: fields.next()?.into(),
            })
        })
        .collect())
}

/// Every warrior downloaded, under its hill's rules.
pub fn everything() -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for &(hill, ..) in HILLS {
        let files = fs::read_dir(folder().join(hill))
            .map_err(|e| format!("no warriors for {hill} ({e}); run scripts/fetch-warriors.sh"))?;
        for file in files {
            let name = file.map_err(|e| e.to_string())?.file_name();
            entries.push(Entry {
                file: format!("{hill}/{}", name.to_string_lossy()),
                category: hill.into(),
            });
        }
    }
    entries.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(entries)
}

fn comment(source: &str, key: &str) -> String {
    let value = source.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(';')?.trim_start();
        let word = rest.get(..key.len())?;
        (word.eq_ignore_ascii_case(key) && rest[key.len()..].starts_with(char::is_whitespace)).then(
            || {
                let words = rest[key.len()..].split_whitespace();
                // No one asked to have their address listed here.
                words
                    .filter(|word| !word.contains('@'))
                    .collect::<Vec<_>>()
                    .join(" ")
            },
        )
    });
    value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "?".into())
}

/// Chooses the warriors to list and writes `warriors.tsv`.
pub fn write_manifest(pmars: &Pmars) -> Result<(), String> {
    let all = everything()?;
    let sums = checksums(&folder(), &all)?;
    let found = parallel(all.len(), |dir, at| {
        let Entry { file, category } = &all[at];
        let bytes = fs::read(folder().join(file)).expect("it was listed");
        let source = String::from_utf8_lossy(&bytes).into_owned();
        let multi = source.lines().any(|line| {
            let line = line.trim().to_ascii_lowercase();
            [";redcode-94m", ";redcode-m"]
                .iter()
                .any(|tag| line.split_whitespace().next() == Some(tag))
        });
        let category = match category.as_str() {
            _ if multi => "multi",
            "94" => "94nop",
            "x" => "large",
            other => other,
        };
        fs::write(dir.join("w.red"), &bytes).expect("the scratch folder is writable");
        match pmars.assemble(dir, "w.red", &rules(category)) {
            Assembled::Code {
                start,
                code,
                redefines: false,
            } if !code.is_empty() => Some((category, source, (start, code))),
            _ => None,
        }
    });

    // Ordering by checksum mixes authors, ages and strengths, and stays the same next time.
    let mut candidates: Vec<usize> = (0..all.len()).filter(|&at| found[at].is_some()).collect();
    candidates.sort_by_key(|&at| &sums[at]);
    let assembled = |at: usize| found[at].as_ref().expect("only these are candidates");
    let mut chosen = Vec::new();
    let mut seen = HashSet::new();
    for &(hill, _, wanted) in HILLS {
        let mut taken = 0;
        for &at in candidates.iter().filter(|&&at| all[at].category == hill) {
            let (category, _, code) = assembled(at);
            let multi = *category == "multi";
            if (taken == wanted && !multi) || !seen.insert(code) {
                continue;
            }
            taken += usize::from(!multi);
            chosen.push(at);
        }
    }
    // Few warriors do without what a ruleset bans, so look for them on every hill.
    for rules in rulesets::all().filter(|rules| !rules.banned.is_empty()) {
        let fits = |at: usize| assemble(&assembled(at).1, rules).is_ok();
        let mut fitting = chosen.iter().filter(|&&at| fits(at)).count();
        for &at in &candidates {
            if fitting < FITTING && fits(at) && seen.insert(&assembled(at).2) {
                chosen.push(at);
                fitting += 1;
            }
        }
    }
    let mut rows: Vec<String> = chosen
        .into_iter()
        .map(|at| {
            let (category, source, _) = assembled(at);
            let (hill, name) = all[at].file.split_once('/').expect("files lie in hills");
            let (_, address, _) = HILLS
                .iter()
                .find(|entry| entry.0 == hill)
                .expect("it is a hill");
            format!(
                "{}\t{category}\t{}\t{}\thttps://asdflkj.net/COREWAR/{address}/{name}\t{}\n",
                all[at].file,
                comment(source, "name"),
                comment(source, "author"),
                sums[at]
            )
        })
        .collect();
    rows.sort();
    let text = format!(
        "# file\tcategory\tname\tauthor\tlink\tsha256\n{}",
        rows.concat()
    );
    fs::write(manifest(), text).map_err(|e| e.to_string())?;
    println!("listed {} of {} warriors", rows.len(), all.len());
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for category in rows.iter().filter_map(|row| row.split('\t').nth(1)) {
        *counts.entry(category).or_default() += 1;
    }
    println!("{counts:?}");
    Ok(())
}

fn checksums(folder: &Path, entries: &[Entry]) -> Result<Vec<String>, String> {
    let mut sums = Vec::new();
    for chunk in entries.chunks(500) {
        let files = chunk.iter().map(|entry| &entry.file);
        let output = Command::new("shasum")
            .args(["-a", "256"])
            .args(files)
            .current_dir(folder)
            .output()
            .map_err(|e| format!("shasum: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout);
        sums.extend(
            text.lines()
                .filter_map(|line| Some(line.split_whitespace().next()?.to_string())),
        );
    }
    if sums.len() == entries.len() {
        Ok(sums)
    } else {
        Err("shasum skipped files".into())
    }
}
