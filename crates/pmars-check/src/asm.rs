//! `asm`: assembled code and start of warrior files and of invented sources.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use segfight_core::{Op, Rules, assemble};

use crate::corpus;
use crate::pmars::{Assembled, Pmars};
use crate::source::invent;
use crate::util::{Random, parallel};

/// Here an `EQU` supplies the start of a statement and an operand follows, as in `s -x` for `s EQU SPL 1`.
/// pMARS then counts labels one cell too far.
const MISCOUNTED: &str = "odd/manipulatedlight2.red";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Verdict {
    Same,
    BothReject,
    /// Uses P-space, which Segfight does not have, and is refused.
    Pspace,
    /// pMARS misreads a statement; see [`garbled`] and [`MISCOUNTED`].
    PmarsBug,
    /// Declares a label twice, which is an error here. pMARS lets it pass if both name the same
    /// instruction; otherwise it warns and drops the second line.
    LabelTwice,
    /// Uses a name before its `EQU`; see [`without_early_counters`].
    UsedBeforeEqu,
    /// pMARS seems to bring operands into range step by step, and takes forever over huge ones, such as
    /// `68030*179227*98059`.
    PmarsHangs,
    /// Has no instructions, which is an error here; pMARS warns.
    Empty,
    OnlyWeReject,
    OnlyPmarsRejects,
    Different,
}

impl Verdict {
    fn fine(self) -> bool {
        !matches!(
            self,
            Verdict::OnlyWeReject | Verdict::OnlyPmarsRejects | Verdict::Different
        )
    }
}

pub fn run(
    pmars: &Pmars,
    seed: u64,
    first: usize,
    count: usize,
    all: bool,
    files: Option<Vec<String>>,
) -> Result<bool, String> {
    if let Some(files) = files {
        let sources = files
            .into_iter()
            .map(|file| match fs::read(&file) {
                Ok(source) => Ok((file, corpus::rules("94nop"), source)),
                Err(e) => Err(format!("{file}: {e}")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(check(pmars, "files", sources));
    }
    let entries = if all {
        corpus::everything()?
    } else {
        corpus::listed()?
    };
    let sources = entries
        .into_iter()
        .map(|entry| match fs::read(corpus::folder().join(&entry.file)) {
            Ok(source) => Ok((entry.file, corpus::rules(&entry.category), source)),
            Err(e) => Err(format!(
                "{}: {e}; run scripts/fetch-warriors.sh",
                entry.file
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let published = check(pmars, "published", sources);
    let sources = (first..first + count)
        .map(|case| {
            let (rules, source) = invent(&mut Random::new(seed, case));
            (
                format!("--seed {seed} --first {case} --count 1"),
                rules,
                source.into_bytes(),
            )
        })
        .collect();
    Ok(check(pmars, &format!("random (seed {seed})"), sources) && published)
}

fn check(pmars: &Pmars, what: &str, sources: Vec<(String, Rules, Vec<u8>)>) -> bool {
    let results = parallel(sources.len(), |dir, at| {
        let (name, rules, source) = &sources[at];
        match judge(pmars, dir, rules, source) {
            (Verdict::Different, _) if name == MISCOUNTED => (Verdict::PmarsBug, String::new()),
            judged => judged,
        }
    });
    let mut counts: BTreeMap<Verdict, usize> = BTreeMap::new();
    // One example of each kind of disagreement is enough.
    let mut kinds: BTreeMap<(Verdict, String), (usize, Vec<usize>)> = BTreeMap::new();
    for (at, (verdict, detail)) in results.iter().enumerate() {
        *counts.entry(*verdict).or_default() += 1;
        if !verdict.fine() {
            let (count, examples) = kinds.entry((*verdict, kind(*verdict, detail))).or_default();
            *count += 1;
            examples.push(at);
        }
    }
    let shown: Vec<_> = kinds.iter().collect();
    let reports = parallel(shown.len(), |dir, nth| {
        let ((verdict, kind), (count, examples)) = shown[nth];
        // The shortest example shrinks fastest.
        let &at = examples
            .iter()
            .min_by_key(|&&at| sources[at].2.len())
            .expect("there is one");
        let (name, rules, source) = &sources[at];
        let small = shrink(pmars, dir, rules, source, *verdict, kind);
        let (_, detail) = judge(pmars, dir, rules, &small);
        let small = String::from_utf8_lossy(&small);
        format!(
            "--- {verdict:?}, {count} times; for example {name}\n{small}\n[-s {} -l {} -p {} -c {}]\n{detail}",
            rules.core_size, rules.max_length, rules.max_processes, rules.max_turns
        )
    });
    for report in reports.iter().take(40) {
        println!("{report}");
    }
    println!(
        "asm, {what}: {} sources, {} kinds of disagreement",
        sources.len(),
        reports.len()
    );
    for (verdict, count) in counts {
        println!("  {verdict:?}: {count}");
    }
    kinds.is_empty()
}

/// Groups disagreements by their messages, leaving out numbers and quoted source.
fn kind(verdict: Verdict, detail: &str) -> String {
    if verdict == Verdict::Different {
        // `kind of difference: details`
        return detail.split(':').next().unwrap_or_default().into();
    }
    let mut quoted = false;
    detail
        .chars()
        .filter(|&c| {
            if matches!(c, '\'' | '`' | '"') {
                quoted = !quoted;
            }
            !quoted && !c.is_ascii_digit()
        })
        .collect()
}

fn judge(pmars: &Pmars, dir: &Path, rules: &Rules, source: &[u8]) -> (Verdict, String) {
    fs::write(dir.join("w.red"), source).expect("the scratch folder is writable");
    let theirs = pmars.assemble(dir, "w.red", rules);
    let ours = assemble(&String::from_utf8_lossy(source), rules);
    let early = || {
        without_early_counters(&String::from_utf8_lossy(source))
            .is_some_and(|plain| judge(pmars, dir, rules, plain.as_bytes()).0 == Verdict::Same)
    };
    match (ours, theirs) {
        (_, Assembled::Hung) => (Verdict::PmarsHangs, String::new()),
        (Err(_), Assembled::Rejected(_)) => (Verdict::BothReject, String::new()),
        (Err(_), Assembled::Pspace) => (Verdict::Pspace, String::new()),
        (Err(_), Assembled::Code { code, .. }) if code.is_empty() => {
            (Verdict::Empty, String::new())
        }
        (Err(problems), Assembled::Code { .. })
            if problems
                .iter()
                .any(|problem| problem.message.ends_with("is already defined")) =>
        {
            (Verdict::LabelTwice, String::new())
        }
        (Err(problems), Assembled::Code { .. }) => (Verdict::OnlyWeReject, problems[0].to_string()),
        (Ok(_), Assembled::Rejected(reason)) => {
            if early() {
                return (Verdict::UsedBeforeEqu, String::new());
            }
            (Verdict::OnlyPmarsRejects, reason)
        }
        (Ok(_), Assembled::Pspace) => (Verdict::Different, "we accept P-space instructions".into()),
        (Ok(ours), Assembled::Code { start, code, .. }) => {
            if ours.start == start && ours.code == code {
                return (Verdict::Same, String::new());
            }
            if let Some(spaced) = garbled(&String::from_utf8_lossy(source))
                && judge(pmars, dir, rules, spaced.as_bytes()).0 == Verdict::Same
            {
                return (Verdict::PmarsBug, String::new());
            }
            if early() {
                return (Verdict::UsedBeforeEqu, String::new());
            }
            if ours.start != start {
                return (
                    Verdict::Different,
                    format!("start: segfight {}, pMARS {start}", ours.start),
                );
            }
            let at = (0..)
                .find(|&at| ours.code.get(at) != code.get(at))
                .expect("they differ");
            let show = |instr: Option<&_>| {
                instr.map_or("nothing".into(), |i: &segfight_core::Instr| i.to_string())
            };
            let what = match (ours.code.get(at), code.get(at)) {
                (Some(a), Some(b)) => {
                    let parts = [
                        ("opcode", a.op != b.op),
                        ("modifier", a.modifier != b.modifier),
                        ("A-mode", a.a_mode != b.a_mode),
                        ("A-value", a.a != b.a),
                        ("B-mode", a.b_mode != b.b_mode),
                        ("B-value", a.b != b.b),
                    ];
                    let wrong: Vec<&str> = parts
                        .iter()
                        .filter(|part| part.1)
                        .map(|part| part.0)
                        .collect();
                    format!("{} in {}", wrong.join(" and "), b.op)
                }
                _ => "length".into(),
            };
            let detail = format!(
                "{what}: instruction {at} ({} here, {} in pMARS)\n  segfight {}\n  pMARS    {}",
                ours.code.len(),
                code.len(),
                show(ours.code.get(at)),
                show(code.get(at))
            );
            (Verdict::Different, detail)
        }
    }
}

/// Without a space after the opcode, as in `dat#9`, pMARS sometimes takes leftovers of the line before
/// for part of the number. Puts the spaces in, if any are missing.
fn garbled(source: &str) -> Option<String> {
    let mut changed = false;
    let lines: Vec<String> = source
        .lines()
        .map(|line| {
            let code = line.split(';').next().unwrap_or_default();
            let Some(at) = code.find(['#', '$', '@', '<', '>', '*', '{', '}']) else {
                return line.into();
            };
            let word = code[..at]
                .rsplit([' ', '\t', ':'])
                .next()
                .unwrap_or_default();
            if Op::parse(word.split('.').next().unwrap_or_default()).is_none() {
                return line.into();
            }
            changed = true;
            format!("{} {}", &line[..at], &line[at..])
        })
        .collect();
    changed.then(|| lines.join("\n"))
}

/// Where a name is used before its `EQU`, pMARS leaves the counters of the loops around it out of the text;
/// Segfight fills them in. If the source may do that, puts 0 for the counters in all such texts, which
/// makes the two agree if that was the only cause.
fn without_early_counters(source: &str) -> Option<String> {
    let mut counters: HashSet<&str> = HashSet::new();
    // Each line's code, and the outermost loop it stands in, by number.
    let mut lines: Vec<(&str, Option<usize>)> = Vec::new();
    let (mut depth, mut loops, mut previous) = (0_usize, 0, "");
    for line in source.lines() {
        let code = line.split(';').next().unwrap_or_default();
        let words = || code.split_whitespace();
        if let Some(at) = words().position(|word| word.eq_ignore_ascii_case("for")) {
            let label = if at > 0 {
                words().nth(at - 1)
            } else {
                previous.split_whitespace().last()
            };
            counters.extend(label.map(|label| label.trim_end_matches(':')));
            loops += usize::from(depth == 0);
            depth += 1;
        }
        lines.push((code, (depth > 0).then_some(loops)));
        if words().any(|word| word.eq_ignore_ascii_case("rof")) {
            depth = depth.saturating_sub(1);
        }
        if !code.trim().is_empty() {
            previous = code;
        }
    }

    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '&';
    // `x&i` and `x01` may be the same name.
    let stem = |name: &str| {
        let stem = name.split('&').next().unwrap_or_default();
        stem.trim_end_matches(|c: char| c.is_ascii_digit())
            .to_string()
    };
    let mut plain: Vec<String> = Vec::new();
    let mut defining = false;
    for (at, line) in source.lines().enumerate() {
        let (code, place) = lines[at];
        let words: Vec<&str> = code.split_whitespace().take(2).collect();
        let is_equ = |nth: usize| {
            words
                .get(nth)
                .is_some_and(|word| word.eq_ignore_ascii_case("equ"))
        };
        if is_equ(1) {
            let name = words[0].trim_end_matches(':');
            defining = lines
                .iter()
                .enumerate()
                .any(|(other, &(code, loop_there))| {
                    let early = other < at || (place.is_some() && loop_there == place);
                    early
                        && other != at
                        && code.split(|c| !is_name(c)).any(|word| {
                            word != name && stem(word) == stem(name) || word == name && other < at
                        })
                });
        } else if !is_equ(0) {
            defining = false;
        }
        if !defining {
            plain.push(line.into());
            continue;
        }
        let from = code
            .to_ascii_lowercase()
            .find("equ")
            .expect("this line has one")
            + 3;
        let mut text = code[..from].to_string();
        for part in code[from..].split_inclusive(|c| !is_name(c)) {
            let word = part.trim_end_matches(|c| !is_name(c));
            text += if counters.contains(word) { "0" } else { word };
            text += &part[word.len()..];
        }
        plain.push(text);
    }
    let plain = plain.join("\n");
    (plain != source.lines().collect::<Vec<_>>().join("\n")).then_some(plain)
}

/// Leaves out lines, then words, for as long as the same kind of disagreement remains.
fn shrink(
    pmars: &Pmars,
    dir: &Path,
    rules: &Rules,
    source: &[u8],
    verdict: Verdict,
    wanted: &str,
) -> Vec<u8> {
    let same = |source: &[u8]| {
        let (found, detail) = judge(pmars, dir, rules, source);
        found == verdict && kind(found, &detail) == wanted
    };
    let mut best = source.to_vec();
    for &separator in b"\n " {
        let mut parts: Vec<Vec<u8>> = best
            .split(|&c| c == separator)
            .map(<[u8]>::to_vec)
            .collect();
        let mut size = parts.len().div_ceil(2);
        loop {
            let mut at = 0;
            while at < parts.len() {
                let mut fewer = parts.clone();
                fewer.drain(at..(at + size).min(parts.len()));
                if same(&fewer.join(&separator)) {
                    parts = fewer;
                } else {
                    at += size;
                }
            }
            if size == 1 {
                break;
            }
            size = size.div_ceil(2);
        }
        best = parts.join(&separator);
    }
    best
}
