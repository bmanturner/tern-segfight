//! Runs the pMARS programs built by `scripts/get-pmars.sh` and reads what they print.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use segfight_core::{Instr, Mode, Modifier, Op, Rules};

/// pMARS never ends on some sources, such as one with a number near 2^63.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Pmars {
    server: PathBuf,
    cdb: PathBuf,
}

/// What pMARS made of one source.
pub enum Assembled {
    Code {
        start: u32,
        code: Vec<Instr>,
        /// It declares a label twice; pMARS leaves out the whole second line.
        redefines: bool,
    },
    /// It uses `LDP`, `STP` or `PIN`, which Segfight leaves out.
    Pspace,
    Rejected(String),
    Hung,
}

/// A battle as pMARS is asked to run it.
pub struct Battle<'a> {
    pub rules: &'a Rules,
    /// File names within the scratch folder.
    pub files: &'a [String],
    /// Where the second warrior goes; with more than two, the seed for all places.
    pub place: u32,
}

/// What to do in the debugger before the next look.
#[derive(Clone, Copy)]
pub enum Move {
    Stay,
    /// Execute this many instructions.
    Run(u64),
    /// Execute this many instructions, of which the last one ends the round.
    Finish(u64),
}

/// The state of a battle as cdb shows it.
pub struct Look {
    pub core: Vec<Instr>,
    /// Each warrior's processes, next first, except those cdb does not let us see.
    pub queues: Vec<Vec<Option<u32>>>,
    pub cycles_left: u32,
}

impl Pmars {
    pub fn find(ext: &Path) -> Result<Pmars, String> {
        let program = |folder: &str| {
            let path = ext.join(folder).join("src/pmars");
            if path.is_file() {
                Ok(path)
            } else {
                Err(format!(
                    "{} is missing; run scripts/get-pmars.sh",
                    path.display()
                ))
            }
        };
        Ok(Pmars {
            server: program("pmars")?,
            cdb: program("pmars-cdb")?,
        })
    }

    pub fn assemble(&self, dir: &Path, file: &str, rules: &Rules) -> Assembled {
        let mut command = settings(&self.server, rules);
        // One file for each fighter, since sources may ask for `WARRIORS`.
        command.arg("-A").args((0..rules.fighters).map(|_| file));
        let Some(output) = run(command, dir, None) else {
            return Assembled::Hung;
        };
        if !output.success {
            let reason: Vec<&str> = output
                .errors
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with("Number of"))
                .collect();
            return Assembled::Rejected(reason.join(" | "));
        }
        let mut start = 0;
        let mut code = Vec::new();
        for line in output.text.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("ORG") {
                start = value
                    .trim()
                    .parse::<i64>()
                    .expect("pMARS prints a number after ORG")
                    .rem_euclid(i64::from(rules.core_size)) as u32;
            } else if ["LDP", "STP", "PIN"].iter().any(|op| line.starts_with(op)) {
                return Assembled::Pspace;
            } else if line == "END" {
                break;
            } else if !line.is_empty() {
                code.push(
                    cell(line, rules.core_size).unwrap_or_else(|| panic!("pMARS printed {line:?}")),
                );
            }
        }
        Assembled::Code {
            start,
            code,
            redefines: output.errors.contains("redefinition of label"),
        }
    }

    /// Which warriors survive; nothing if pMARS does not come to an end.
    pub fn survivors(&self, dir: &Path, battle: &Battle) -> Result<Option<Vec<bool>>, String> {
        let mut command = settings(&self.server, battle.rules);
        command
            .args(["-k", "-b", "-F", &battle.place.to_string()])
            .args(battle.files);
        let Some(output) = run(command, dir, None) else {
            return Ok(None);
        };
        // Per warrior: score, then with two warriors the ties, otherwise wins by number of survivors.
        let rows: Vec<Vec<i64>> = output
            .text
            .lines()
            .map(|line| {
                line.split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect()
            })
            .filter(|row: &Vec<i64>| !row.is_empty())
            .collect();
        if rows.len() != battle.files.len() {
            return Err(format!(
                "pMARS printed no result: {}{}",
                output.text, output.errors
            ));
        }
        let survived = |row: &Vec<i64>| match row[..] {
            [win, tie] => win + tie > 0,
            _ => row[1..row.len() - 1].iter().any(|&n| n > 0),
        };
        Ok(Some(rows.iter().map(survived).collect()))
    }

    /// Runs a battle in the debugger, looking at the state after each move.
    pub fn watch(&self, dir: &Path, battle: &Battle, moves: &[Move]) -> Result<Vec<Look>, String> {
        // Listing processes, cdb sometimes reads past its memory and, by chance, crashes. Then make do
        // with the few processes that `registers` shows of each queue.
        for lists in [true, false, false, false, false] {
            if let Watched::Looks(looks) = self.watch_queues(dir, battle, moves, lists)? {
                return Ok(looks);
            }
        }
        Err("the debugger crashes".into())
    }

    fn watch_queues(
        &self,
        dir: &Path,
        battle: &Battle,
        moves: &[Move],
        lists: bool,
    ) -> Result<Watched, String> {
        let fighters = battle.files.len();
        // `@` keeps output off the screen, where long lists would stop and ask for a key.
        let mut script = vec!["write out.log".to_string(), "@untrace 0,$".into()];
        for step in moves {
            match *step {
                Move::Stay => {}
                // `skip n` executes n + 1 instructions.
                Move::Run(count) => script.push(format!("@skip {}", count - 1)),
                Move::Finish(count) => {
                    if count > 1 {
                        script.push(format!("@skip {}", count - 2));
                    }
                    script.push("@go".into());
                }
            }
            script.push("@reg".into());
            if lists {
                for who in 1..=fighters {
                    script.extend([format!("@pq {who}"), "@list 0,$".into()]);
                }
            }
            script.extend(["@pq off".into(), "@list 0,$".into()]);
        }
        // Only for the warrior about to move does cdb list every process. A warrior's processes change
        // only when it moves, so let each come up in turn and look again.
        let ends = matches!(moves.last(), Some(Move::Finish(_)));
        if (fighters > 2 || !lists) && !ends {
            // The round may end here, and the debugger with it.
            script.extend(["write".into(), "write more.log".into()]);
            for _ in 1..fighters {
                script.extend(["@skip 0".into(), "@reg".into()]);
                if lists {
                    script.extend(["@pq".into(), "@list 0,$".into()]);
                }
                script.push("@pq off".into());
            }
        }
        script.extend(["write".into(), "quit".into(), String::new()]);

        let logs = ["out.log", "more.log"].map(|name| dir.join(name));
        for log in &logs {
            let _ = fs::remove_file(log);
        }
        let mut command = settings(&self.cdb, battle.rules);
        command
            .args(["-b", "-e", "-F", &battle.place.to_string()])
            .args(battle.files);
        let output =
            run(command, dir, Some(&script.join("\n"))).ok_or("the debugger does not finish")?;
        let log = fs::read(&logs[0])
            .map_err(|_| format!("the debugger wrote nothing: {}", output.errors))?;
        let log = String::from_utf8_lossy(&log);
        if !log.ends_with("Closing logfile\n") {
            if output.crashed {
                return Ok(Watched::Crashed);
            }
            return Err("the round ended before our last turn".into());
        }
        let mut sections = sections(&log);
        let mut next = |expected: &str| expect(&mut sections, expected);
        next("@untrace 0,$")?;
        let mut looks = Vec::new();
        for step in moves {
            let mut ended = false;
            match *step {
                Move::Stay => {}
                Move::Run(count) => {
                    next(&format!("@skip {}", count - 1))?;
                }
                Move::Finish(count) => {
                    if count > 1 {
                        next(&format!("@skip {}", count - 2))?;
                    }
                    ended = next("@go")?
                        .iter()
                        .any(|line| line.contains("End of round"));
                    if !ended {
                        return Err("pMARS goes on after our last turn".into());
                    }
                }
            }
            let status = Status::read(&next("@reg")?, fighters)?;
            let mut queues = Vec::new();
            for (who, &count) in status.processes.iter().enumerate() {
                let mut listed = Vec::new();
                if lists {
                    next(&format!("@pq {}", who + 1))?;
                    listed = processes(&next("@list 0,$")?)?;
                    if listed.len() != count.max(1) {
                        return Err(format!(
                            "cdb lists {} of warrior {who}'s {count} processes",
                            listed.len()
                        ));
                    }
                }
                let mut queue = vec![None; count];
                // The list starts with the process about to run, whosever that is. Only its owner's queue
                // lacks that process; the others' queues follow from their beginning, and lose the end.
                let moving = who == status.current && !ended;
                for (known, seen) in queue
                    .iter_mut()
                    .zip(listed.into_iter().skip(usize::from(!moving)))
                {
                    *known = Some(seen);
                }
                // After the last turn, cdb takes another's process for this warrior's next.
                let stale = who == status.current && ended;
                if count > 0 && !stale {
                    queue[0] = Some(status.heads[who]);
                }
                status.fill(who, &mut queue, stale);
                queues.push(queue);
            }
            next("@pq off")?;
            let core = next("@list 0,$")?
                .iter()
                .map(|line| {
                    cell(line.get(5..).unwrap_or(""), battle.rules.core_size)
                        .ok_or_else(|| format!("odd cell: {line}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if core.len() != battle.rules.core_size as usize {
                return Err(format!("cdb listed {} cells", core.len()));
            }
            looks.push(Look {
                core,
                queues,
                cycles_left: status.cycles_left,
            });
        }
        if let Ok(log) = fs::read(&logs[1]) {
            let queues = &mut looks
                .last_mut()
                .expect("there is a move to look after")
                .queues;
            complete(queues, &String::from_utf8_lossy(&log), lists);
        }
        Ok(Watched::Looks(looks))
    }
}

enum Watched {
    Looks(Vec<Look>),
    Crashed,
}

type Sections<'a> = std::vec::IntoIter<(&'a str, Vec<&'a str>)>;

/// Splits a log into commands and what they printed.
fn sections(log: &str) -> Sections<'_> {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    // The log starts after the `write` that opened it.
    for line in log.lines() {
        if let Some(command) = line.strip_prefix("(cdb) ") {
            sections.push((command, Vec::new()));
        } else if let Some((_, lines)) = sections.last_mut() {
            lines.push(line);
        }
    }
    sections.into_iter()
}

fn expect<'a>(sections: &mut Sections<'a>, expected: &str) -> Result<Vec<&'a str>, String> {
    match sections.next() {
        Some((command, lines)) if command == expected => Ok(lines),
        Some((command, _)) => Err(format!("cdb ran {command:?} instead of {expected:?}")),
        None => Err(format!("the round ended before {expected:?}")),
    }
}

/// Fills in the ends of queues from a log of warriors coming up one by one. The round may end meanwhile,
/// and the log with it.
fn complete(queues: &mut [Vec<Option<u32>>], log: &str, lists: bool) {
    let mut sections = sections(log);
    let fighters = queues.len();
    let mut turn = || {
        expect(&mut sections, "@skip 0").ok()?;
        let status = Status::read(&expect(&mut sections, "@reg").ok()?, fighters).ok()?;
        let mut queue = vec![None; status.processes[status.current]];
        if lists {
            expect(&mut sections, "@pq").ok()?;
            let listed = processes(&expect(&mut sections, "@list 0,$").ok()?).ok()?;
            for (known, seen) in queue.iter_mut().zip(listed) {
                *known = Some(seen);
            }
        }
        status.fill(status.current, &mut queue, false);
        expect(&mut sections, "@pq off").ok()?;
        Some((status.current, queue))
    };
    let mut seen = vec![false; fighters];
    while let Some((who, queue)) = turn() {
        // One who comes up a second time has moved on, as has the one who was about to move.
        if seen.contains(&true) && who <= seen.iter().rposition(|&seen| seen).unwrap_or(0) {
            break;
        }
        seen[who] = true;
        for (known, seen) in queues[who].iter_mut().zip(queue) {
            *known = known.or(seen);
        }
    }
}

/// What cdb's `registers` prints.
struct Status {
    cycles_left: u32,
    current: usize,
    processes: Vec<usize>,
    /// The next process of each warrior; meaningless for the dead.
    heads: Vec<u32>,
    /// Some of the processes: those after the next one, and those at the end.
    ends: Vec<Option<[Vec<u32>; 2]>>,
}

impl Status {
    fn read(lines: &[&str], fighters: usize) -> Result<Status, String> {
        let odd = || format!("odd registers: {}", lines.join(" / "));
        let cycles_left = lines
            .iter()
            .find_map(|line| {
                line.strip_prefix("Round ")?
                    .rsplit_once("Cycle ")?
                    .1
                    .trim()
                    .parse()
                    .ok()
            })
            .ok_or_else(odd)?;
        let current: usize = lines
            .iter()
            .find_map(|line| {
                line.strip_prefix("Currently executing warrior ")?
                    .split_once(':')?
                    .0
                    .parse()
                    .ok()
            })
            .ok_or_else(odd)?;
        let mut active = lines.iter().filter_map(|line| {
            line.strip_prefix("Processes active ")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        });
        // A queue is shown as a ring, `.. 8 9 [1]-> 2 3 ..`, so its end is left of its beginning.
        let numbers = |text: &str| {
            text.split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect()
        };
        let mut rings = lines.iter().filter_map(|line| {
            let (end, rest) = line.split_once('[')?;
            let (head, after) = rest.split_once("]->")?;
            Some((head.parse().ok()?, [numbers(after), numbers(end)]))
        });
        let mut processes = vec![0; fighters];
        let mut heads = vec![0; fighters];
        let mut ends = vec![None; fighters];
        // The warrior about to move comes first, with its ring. Of two, so does the other.
        let shown = if fighters == 2 {
            vec![current, 1 - current]
        } else {
            vec![current]
        };
        for &who in &shown {
            processes[who] = active.next().ok_or_else(odd)?;
            if processes[who] > 0 {
                let (head, rest) = rings.next().ok_or_else(odd)?;
                (heads[who], ends[who]) = (head, Some(rest));
            }
        }
        for who in (0..fighters).filter(|who| !shown.contains(who)) {
            let label = format!("Warrior {who}: ");
            (heads[who], processes[who]) = lines
                .iter()
                .filter_map(|line| line.strip_prefix(label.as_str())?.rsplit_once("] has "))
                .find_map(|(place, count)| {
                    Some((
                        place.rsplit_once('[')?.1.parse().ok()?,
                        count.split(' ').next()?.parse().ok()?,
                    ))
                })
                .ok_or_else(odd)?;
        }
        Ok(Status {
            cycles_left,
            current,
            processes,
            heads,
            ends,
        })
    }

    /// Adds what these registers show to a queue. In a `stale` one, the next process is not its own, and
    /// the actual next one follows.
    fn fill(&self, who: usize, queue: &mut [Option<u32>], stale: bool) {
        let Some([after, end]) = &self.ends[who] else {
            return;
        };
        for (known, &seen) in queue.iter_mut().skip(usize::from(!stale)).zip(after) {
            known.get_or_insert(seen);
        }
        for (known, &seen) in queue.iter_mut().rev().zip(end.iter().rev()) {
            known.get_or_insert(seen);
        }
    }
}

fn processes(lines: &[&str]) -> Result<Vec<u32>, String> {
    lines
        .iter()
        .map(|line| {
            address(
                line.split_once("->")
                    .ok_or_else(|| format!("odd process: {line}"))?
                    .1,
            )
        })
        .collect()
}

fn address(text: &str) -> Result<u32, String> {
    let text = text.trim_start();
    text.get(..5)
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("odd address: {text}"))
}

/// Reads an instruction as pMARS prints it; cdb leaves empty cells blank.
fn cell(text: &str, core_size: u32) -> Option<Instr> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Instr::EMPTY);
    }
    let (name, operands) = text.split_once(' ')?;
    let (op, modifier) = name.split_once('.')?;
    let (a, b) = operands.split_once(',')?;
    let operand = |text: &str| {
        let text = text.trim();
        let value: i64 = text.get(1..)?.trim().parse().ok()?;
        Some((
            Mode::parse(&text[..1])?,
            value.rem_euclid(i64::from(core_size)) as u16,
        ))
    };
    let ((a_mode, a), (b_mode, b)) = (operand(a)?, operand(b)?);
    Some(Instr {
        op: if op == "CMP" { Op::Seq } else { Op::parse(op)? },
        modifier: Modifier::parse(modifier)?,
        a_mode,
        b_mode,
        a,
        b,
    })
}

fn settings(program: &Path, rules: &Rules) -> Command {
    let mut command = Command::new(program);
    for (flag, value) in [
        ("-s", rules.core_size),
        ("-c", rules.max_turns),
        ("-p", rules.max_processes),
        ("-l", rules.max_length),
        ("-d", rules.min_distance),
    ] {
        command.arg(flag).arg(value.to_string());
    }
    command
}

struct Output {
    success: bool,
    crashed: bool,
    text: String,
    errors: String,
}

/// Runs a program to its end; nothing if it takes too long.
fn run(mut command: Command, dir: &Path, input: Option<&str>) -> Option<Output> {
    let (text, errors, typed) = (dir.join("stdout"), dir.join("stderr"), dir.join("stdin"));
    let create = |path: &Path| File::create(path).expect("the scratch folder is writable");
    let stdin = match input {
        Some(input) => {
            fs::write(&typed, input).expect("the scratch folder is writable");
            File::open(&typed).expect("it was just written").into()
        }
        None => Stdio::null(),
    };
    let mut child = command
        .current_dir(dir)
        .stdin(stdin)
        .stdout(create(&text))
        .stderr(create(&errors))
        .spawn()
        .expect("pMARS starts");
    let begun = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("pMARS is our child") {
            break status;
        }
        if begun.elapsed() > PATIENCE {
            child.kill().expect("pMARS is our child");
            child.wait().expect("pMARS is our child");
            return None;
        }
        std::thread::sleep(Duration::from_micros(200));
    };
    let read = |path: &Path| {
        String::from_utf8_lossy(&fs::read(path).expect("it was written")).into_owned()
    };
    Some(Output {
        success: status.success(),
        crashed: status.code().is_none(),
        text: read(&text),
        errors: read(&errors),
    })
}
