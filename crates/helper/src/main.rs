//! `segfight`: what the plugin and the player's agent run.
//!
//! Commands for people and agents print text. Those under `plugin` serve the Tern plugin and print
//! JSON. A failure is one or more sentences on stderr and exit code 1.

mod film;
mod home;
mod picture;
mod story;
mod tell;

use std::ffi::OsString;
use std::fmt::Write;
use std::io::{self, Read, Write as _};
use std::process::ExitCode;

use lexopt::prelude::*;
use segfight_core::{
    Fighter, MAX_SOURCE, Op, Outcome, Problem, Record, Rules, Setup, Warrior, assemble, play,
    rulesets,
};
use serde_json::{Value, json};

use film::Film;
use home::{Entry, Home, SOURCE_FILE};
use story::thousands;

const HELP: &str = "\
segfight: Core War for you and your agent

  check [FILE]                    assemble; list mistakes with their lines
  fight [FILE] [OPPONENT...]      play many rounds; count wins, losses and ties
  explain FILE OPPONENT...        tell one round: who did what, how the loser died
  explain MATCH                   the same for a saved match, by number, or `last`
  trace FILE OPPONENT...          every instruction run in some turns
  memory FILE OPPONENT...         some cells at one moment
  opponents                       warriors to fight
  rules [ID]                      the rulesets

  --rules ID     rules to play under: an id from `rules`, or a file (classic)
  --rounds N     rounds against each opponent, for `fight` (100)
  --seed N       the first round's seed, for `fight` (0); which round, for the others
  --from N --turns N              which turns, for `trace` (1, 40)
  --turn N --at N --cells N       when and where, for `memory` (0, 0, 40)

FILE is warrior.red if left out. An opponent is a file or a name from `opponents`.
";

/// Rounds of a practice match besides the one shown.
const PRACTICE_ROUNDS: u64 = 100;
/// Lost seeds named after a fight.
const LOST_SHOWN: usize = 6;

struct Options {
    home: Home,
    words: Vec<String>,
    rules: String,
    rounds: u64,
    seed: u64,
    from: u32,
    turns: u32,
    turn: u32,
    at: i64,
    cells: u32,
    side: usize,
}

fn main() -> ExitCode {
    let (told, code) = match options().and_then(|options| run(&options)) {
        Ok(text) => {
            let mut out = io::stdout().lock();
            let told = out.write_all(text.as_bytes()).and_then(|()| out.flush());
            (told, ExitCode::SUCCESS)
        }
        Err(why) => (writeln!(io::stderr(), "{why}"), ExitCode::FAILURE),
    };
    match told {
        // Whoever asked has left, such as `| head -1`; `print!` would panic.
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => ExitCode::FAILURE,
        _ => code,
    }
}

fn options() -> Result<Options, String> {
    parse(lexopt::Parser::from_env())
        .map_err(|e| format!("{e}. `segfight help` lists the commands."))
}

fn parse(mut parser: lexopt::Parser) -> Result<Options, lexopt::Error> {
    let mut home: Option<OsString> = std::env::var_os("SEGFIGHT_HOME");
    let mut options = Options {
        home: Home::new(".".into()),
        words: Vec::new(),
        rules: "classic".into(),
        rounds: 100,
        seed: 0,
        from: 1,
        turns: 40,
        turn: 0,
        at: 0,
        cells: 40,
        side: 0,
    };
    while let Some(arg) = parser.next()? {
        match arg {
            Long("home") => home = Some(parser.value()?),
            Long("rules") => options.rules = parser.value()?.string()?,
            Long("rounds") => options.rounds = parser.value()?.parse()?,
            Long("seed") => options.seed = parser.value()?.parse()?,
            Long("from") => options.from = parser.value()?.parse()?,
            Long("turns") => options.turns = parser.value()?.parse()?,
            Long("turn") => options.turn = parser.value()?.parse()?,
            Long("at") => options.at = parser.value()?.parse()?,
            Long("cells") => options.cells = parser.value()?.parse()?,
            Long("side") => options.side = parser.value()?.parse()?,
            Long("help") | Short('h') => options.words = vec!["help".into()],
            Value(word) => options.words.push(word.string()?),
            _ => return Err(arg.unexpected()),
        }
    }
    if let Some(home) = home {
        options.home = Home::new(home.into());
    }
    Ok(options)
}

fn run(options: &Options) -> Result<String, String> {
    let words: Vec<&str> = options.words.iter().map(String::as_str).collect();
    match words[..] {
        [] | ["help"] => Ok(HELP.into()),
        ["check"] => check(options, SOURCE_FILE),
        ["check", file] => check(options, file),
        ["fight"] => fight(options, SOURCE_FILE, &[]),
        ["fight", file, ref opponents @ ..] => fight(options, file, opponents),
        ["explain", ref what @ ..] => tell::explain(&one_match(options, what)?),
        ["trace", ref what @ ..] => tell::trace(
            &one_match(options, what)?,
            options.from.max(1),
            options.turns,
        ),
        ["memory", ref what @ ..] => tell::memory(
            &one_match(options, what)?,
            options.turn,
            options.at,
            options.cells,
        ),
        ["opponents"] => opponents(options),
        ["rules"] => Ok(list_rules(&options.home.all_rules()?)),
        ["rules", id] => {
            let rules = options.home.rules(id)?;
            serde_json::to_string_pretty(&rules)
                .map(|text| text + "\n")
                .map_err(|e| e.to_string())
        }
        ["plugin", ref words @ ..] => plugin(options, words).map(|value| value.to_string()),
        [other, ..] => Err(format!(
            "There is no command {other}, or it needs something else after it. `segfight help` lists the commands."
        )),
    }
}

fn problems(name: &str, problems: &[Problem]) -> String {
    let mut out = format!("{name} does not assemble:");
    for problem in problems {
        let _ = write!(out, "\n  {problem}");
    }
    out
}

fn build(entry: &Entry, rules: &Rules) -> Result<Warrior, String> {
    assemble(&entry.source, rules).map_err(|found| problems(&entry.name, &found))
}

fn check(options: &Options, file: &str) -> Result<String, String> {
    let entry = options.home.find(file)?;
    let rules = options.home.rules(&options.rules)?;
    let warrior = build(&entry, &rules)?;
    let mut out = format!(
        "{} assembles under {}: {} of {} instructions.\n\n",
        entry.name,
        rules.name,
        warrior.code.len(),
        rules.max_length
    );
    for (i, instr) in warrior.code.iter().enumerate() {
        let start = if i as u32 == warrior.start {
            "start"
        } else {
            ""
        };
        let _ = writeln!(out, "{start:<5} {i:>3}  {}", instr.signed(rules.core_size));
    }
    let known = options.home.all_rules()?;
    let _ = writeln!(
        out,
        "\nAllowed under: {}.",
        home::fits(&entry.source, &known).join(", ")
    );
    Ok(out)
}

/// Wins, losses and ties of the first warrior, with the seeds of its losses.
#[derive(Default)]
struct Score {
    wins: u64,
    losses: u64,
    ties: u64,
    lost: Vec<u64>,
}

impl Score {
    fn count(&mut self, outcome: &Outcome, seed: u64) {
        if outcome.winner == Some(0) {
            self.wins += 1;
        } else if outcome.deaths[0] == 0 {
            self.ties += 1;
        } else {
            self.losses += 1;
            self.lost.push(seed);
        }
    }
}

fn play_rounds(rules: &Rules, warriors: &[&Warrior], seeds: impl Iterator<Item = u64>) -> Score {
    let mut score = Score::default();
    for seed in seeds {
        let setup = Setup::random(rules, warriors.len(), seed);
        score.count(&play(rules, warriors, &setup), seed);
    }
    score
}

fn fight(options: &Options, file: &str, opponents: &[&str]) -> Result<String, String> {
    let rules = options.home.rules(&options.rules)?;
    let entry = options.home.find(file)?;
    let mine = build(&entry, &rules)?;
    let mut others = Vec::new();
    for name in opponents {
        let other = options.home.find(name)?;
        others.push((build(&other, &rules)?, other.name));
    }
    if opponents.is_empty() {
        // Some practice warriors may be against these rules.
        others.extend(
            home::practice()
                .filter_map(|other| Some((assemble(&other.source, &rules).ok()?, other.name))),
        );
    }
    if others.is_empty() {
        return Err(format!(
            "No practice warrior may fight under {}. Name an opponent.",
            rules.name
        ));
    }

    // With more than two fighters they all meet in one memory.
    let groups: Vec<Vec<(Warrior, String)>> = if rules.fighters > 2 {
        others.truncate(rules.fighters as usize - 1);
        vec![others]
    } else {
        others.into_iter().map(|other| vec![other]).collect()
    };
    let mut out = format!(
        "{} under {}, {} rounds each:\n\n",
        entry.name, rules.name, options.rounds
    );
    let mut total = Score::default();
    for group in &groups {
        let warriors: Vec<&Warrior> = std::iter::once(&mine)
            .chain(group.iter().map(|(warrior, _)| warrior))
            .collect();
        let names: Vec<&str> = group.iter().map(|(_, name)| name.as_str()).collect();
        let seeds = options.seed..options.seed.saturating_add(options.rounds);
        let score = play_rounds(&rules, &warriors, seeds);
        let _ = write!(
            out,
            "{:<24} {:>5} won {:>5} lost {:>5} tied",
            names.join(", "),
            score.wins,
            score.losses,
            score.ties
        );
        if !score.lost.is_empty() {
            let shown: Vec<String> = score
                .lost
                .iter()
                .take(LOST_SHOWN)
                .map(ToString::to_string)
                .collect();
            let more = if score.lost.len() > LOST_SHOWN {
                ", …"
            } else {
                ""
            };
            let _ = write!(out, "   lost seeds {}{more}", shown.join(", "));
        }
        out.push('\n');
        total.wins += score.wins;
        total.losses += score.losses;
        total.ties += score.ties;
    }
    let rounds = total.wins + total.losses + total.ties;
    if groups.len() > 1 && rounds > 0 {
        let _ = writeln!(
            out,
            "\nAll together: {}% won, {}% lost, {}% tied.",
            total.wins * 100 / rounds,
            total.losses * 100 / rounds,
            total.ties * 100 / rounds
        );
    }
    Ok(out)
}

fn new_record(rules: &Rules, entries: Vec<Entry>, seed: u64) -> Result<Record, String> {
    if entries.len() > rules.fighters as usize {
        return Err(format!(
            "{} allows {} warriors in one match.",
            rules.name, rules.fighters
        ));
    }
    for entry in &entries {
        build(entry, rules)?;
    }
    let setup = Setup::random(rules, entries.len(), seed);
    let fighters = entries
        .into_iter()
        .map(|entry| Fighter {
            name: entry.name,
            player: String::new(),
            source: entry.source,
        })
        .collect();
    Record::new(rules, fighters, setup).map_err(|e| e.to_string())
}

/// A saved match, or the round that `fight` plays with this seed.
fn one_match(options: &Options, what: &[&str]) -> Result<Record, String> {
    match what {
        [] => Err("Say which match: two warriors, or a saved match.".into()),
        [saved] => options.home.record(saved),
        names => {
            let rules = options.home.rules(&options.rules)?;
            let entries: Result<Vec<Entry>, String> =
                names.iter().map(|name| options.home.find(name)).collect();
            new_record(&rules, entries?, options.seed)
        }
    }
}

fn opponents(options: &Options) -> Result<String, String> {
    let mut out = String::from("Practice warriors:\n");
    for entry in home::practice() {
        let strategy = home::strategy(&entry.source);
        let _ = writeln!(out, "  {:<24} {strategy}", entry.name);
    }
    let own = options.home.warriors().map_err(|e| e.to_string())?;
    if !own.is_empty() {
        out.push_str("\nThe player's warriors:\n");
        for (name, _) in own {
            let _ = writeln!(out, "  {name}");
        }
    }
    let rivals = options.home.rivals().map_err(|e| e.to_string())?;
    if !rivals.is_empty() {
        out.push_str("\nSaved from the ladder:\n");
        for name in rivals {
            let _ = writeln!(out, "  {name}");
        }
    }
    Ok(out)
}

fn list_rules(known: &[Rules]) -> String {
    let mut out = String::new();
    for rules in known {
        let _ = writeln!(out, "{:<16} {:<16} {}", rules.id, rules.name, rules.summary);
        let mut facts = format!(
            "{} cells, {} instructions, {} turns, {} processes, {} warriors",
            thousands(rules.core_size),
            rules.max_length,
            thousands(rules.max_turns),
            thousands(rules.max_processes),
            rules.fighters
        );
        if !rules.banned.is_empty() {
            let banned: Vec<&str> = rules.banned.iter().map(|op| Op::text(*op)).collect();
            let _ = write!(facts, ", without {}", banned.join(" "));
        }
        let _ = writeln!(out, "{:<16} {facts}", "");
    }
    out
}

/// What the Tern plugin asks for.
fn plugin(options: &Options, words: &[&str]) -> Result<Value, String> {
    let home = &options.home;
    match words {
        // Everything the menu, the warriors and the replays show.
        ["state"] => state(home),
        ["new", name] => Ok(json!({ "dir": home.create(name)? })),
        // Freshens the folder for the agent.
        ["guide", name] => {
            let dir = home.warriors_dir().join(name);
            home.write_guide(&dir)?;
            Ok(json!({ "dir": dir, "ticket": ticket()? }))
        }
        ["source", name] => {
            let entry = home.find(name)?;
            Ok(json!({ "name": entry.name, "source": entry.source }))
        }
        ["practice", name, others @ ..] => practice(options, name, others),
        ["film", "-"] => film(&home::read_record(&stdin()?)?),
        ["film", id] => film(&home.record(id)?),
        // The whole match as a PNG to share.
        ["picture", "-"] => picture(options, &home::read_record(&stdin()?)?),
        ["picture", id] => picture(options, &home.record(id)?),
        // Keeps a match from the ladder among the replays.
        ["keep"] => Ok(json!({ "id": home.keep(home::read_record(&stdin()?)?)? })),
        ["rules"] => {
            let rules: Rules = serde_json::from_str(&stdin()?)
                .map_err(|e| format!("These rules need a newer Segfight: {e}."))?;
            rules.check()?;
            home.save_rules(&rules)?;
            Ok(json!({ "id": rules.id }))
        }
        ["rival", name] => {
            let rules = home.rules(&options.rules)?;
            Ok(json!({ "file": home.save_rival(name, &stdin()?, &rules)? }))
        }
        ["token", "get"] => Ok(home
            .token()?
            .map_or(json!({}), |token| json!({ "token": token }))),
        ["token", "set"] => home.set_token(stdin()?.trim()).map(|()| json!({})),
        ["token", "clear"] => home.clear_token().map(|()| json!({})),
        _ => Err("The plugin and its program do not fit together. Install Segfight again.".into()),
    }
}

/// A random word that lets the plugin's two halves recognise each other's request.
fn ticket() -> Result<String, String> {
    let mut bytes = [0; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .map_err(|e| format!("Could not read random numbers: {e}."))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn stdin() -> Result<String, String> {
    // A record holds at most ten sources.
    let limit = 16 * MAX_SOURCE as u64;
    let mut text = String::new();
    std::io::stdin()
        .take(limit)
        .read_to_string(&mut text)
        .map_err(|e| format!("Could not read the input: {e}."))?;
    Ok(text)
}

fn film(record: &Record) -> Result<Value, String> {
    let film = Film::of(record).map_err(|e| format!("Sorry, {e}."))?;
    serde_json::to_value(film).map_err(|e| e.to_string())
}

fn picture(options: &Options, record: &Record) -> Result<Value, String> {
    let film = Film::of(record).map_err(|e| format!("Sorry, {e}."))?;
    if options.side >= film.fighters.len() {
        return Err(format!(
            "There is no side {}: this match has {} warriors, counted from 0.",
            options.side,
            film.fighters.len()
        ));
    }
    let png = picture::draw(&film, options.side);
    let title = picture::title(record);
    Ok(json!({ "file": options.home.save_picture(&title, &png)? }))
}

fn state(home: &Home) -> Result<Value, String> {
    let known = home.all_rules()?;
    let mut warriors = Vec::new();
    for (name, dir) in home.warriors().map_err(|e| e.to_string())? {
        let mut value = json!({ "name": name, "dir": dir });
        match home.find(&name) {
            Err(why) => value["problems"] = json!([why]),
            Ok(entry) => {
                let fits = home::fits(&entry.source, &known);
                value["strategy"] = home::strategy(&entry.source).into();
                // The rules it was made for decide what to report.
                let rules = known.iter().find(|rules| fits.contains(&rules.id.as_str()));
                match assemble(&entry.source, rules.unwrap_or(rulesets::classic())) {
                    Ok(warrior) => value["length"] = warrior.code.len().into(),
                    Err(found) => {
                        value["problems"] = found
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .into();
                    }
                }
                value["fits"] = json!(fits);
            }
        }
        warriors.push(value);
    }
    let mut replays = Vec::new();
    for id in home.replays()? {
        // A file nobody can read is left out rather than hiding all others.
        let Ok(record) = home.record(&id) else {
            continue;
        };
        let names: Vec<&str> = record.fighters.iter().map(|f| f.name.as_str()).collect();
        let mut value = json!({
            "id": id,
            "names": names,
            "rules": record.rules.name,
            "turns": record.outcome.turns,
            "deaths": record.outcome.deaths,
        });
        if let Some(winner) = record.outcome.winner {
            value["winner"] = winner.into();
        }
        replays.push(value);
    }
    let opponent = |entry: &Entry| {
        json!({
            "name": entry.name,
            "strategy": home::strategy(&entry.source),
            "fits": home::fits(&entry.source, &known),
        })
    };
    let practice: Vec<Value> = home::practice().map(|entry| opponent(&entry)).collect();
    let rivals: Vec<Value> = home
        .rivals()
        .map_err(|e| e.to_string())?
        .iter()
        .filter_map(|name| Some(opponent(&home.find(name).ok()?)))
        .collect();
    Ok(json!({
        "warriors": warriors,
        "replays": replays,
        "practice": practice,
        "rivals": rivals,
        "rules": known,
    }))
}

/// Plays many rounds for the score, and saves one to watch.
fn practice(options: &Options, name: &str, others: &[&str]) -> Result<Value, String> {
    let home = &options.home;
    let rules = home.rules(&options.rules)?;
    let mut entries = vec![home.find(name)?];
    for other in others {
        entries.push(home.find(other)?);
    }
    let warriors: Vec<Warrior> = entries
        .iter()
        .map(|entry| build(entry, &rules))
        .collect::<Result<_, _>>()?;
    let record = new_record(&rules, entries, options.seed)?;
    let warriors: Vec<&Warrior> = warriors.iter().collect();
    let score = play_rounds(&rules, &warriors, 0..PRACTICE_ROUNDS);
    Ok(json!({
        "id": home.save(&record)?,
        "rounds": PRACTICE_ROUNDS,
        "wins": score.wins,
        "losses": score.losses,
        "ties": score.ties,
    }))
}
