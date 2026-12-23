//! Shows the player's agent what went on in one match, as text.

use std::collections::VecDeque;
use std::fmt::Write;

use segfight_core::{Instr, Match, Record, Warrior, Watch};

use segfight_core::film::Film;
use segfight_core::film::thousands;

/// Instructions shown before a warrior's death.
const LAST_STEPS: usize = 12;

struct Step {
    turn: u32,
    address: u32,
    instr: Instr,
    who: usize,
    /// Who last wrote the cell: 0 for nobody, else an index plus one.
    written_by: u8,
}

/// Remembers who wrote what, and the latest steps of everybody.
struct Witness<'r> {
    record: &'r Record,
    owner: Vec<u8>,
    recent: Vec<VecDeque<Step>>,
    /// First and last turn to print in full.
    range: Option<(u32, u32)>,
    out: String,
}

impl<'r> Witness<'r> {
    fn new(record: &'r Record, warriors: &[Warrior]) -> Witness<'r> {
        let size = record.rules.core_size;
        let mut owner = vec![0; size as usize];
        for (who, (warrior, position)) in warriors.iter().zip(&record.setup.positions).enumerate() {
            for i in 0..warrior.code.len() as u32 {
                owner[((position + i) % size) as usize] = who as u8 + 1;
            }
        }
        Witness {
            record,
            owner,
            recent: warriors.iter().map(|_| VecDeque::new()).collect(),
            range: None,
            out: String::new(),
        }
    }

    fn name(&self, who: usize) -> &str {
        &self.record.fighters[who].name
    }

    fn writer(&self, written_by: u8) -> &str {
        match written_by {
            0 => "nobody",
            by => self.name(usize::from(by) - 1),
        }
    }

    /// An address counted from the first cell of `who`, as its author thinks of it.
    fn relative(&self, address: u32, who: usize) -> i64 {
        let size = i64::from(self.record.rules.core_size);
        let distance = i64::from(address) - i64::from(self.record.setup.positions[who]);
        let near = distance.rem_euclid(size);
        if near > size / 2 { near - size } else { near }
    }

    fn line(&self, step: &Step) -> String {
        format!(
            "turn {:>6}  {:<16.16} {:>6}  {:<28} written by {}",
            step.turn,
            self.name(step.who),
            self.relative(step.address, step.who),
            step.instr.signed(self.record.rules.core_size),
            self.writer(step.written_by)
        )
    }
}

impl Watch for Witness<'_> {
    fn execute(&mut self, turn: u32, address: u32, instr: Instr, who: usize) {
        let step = Step {
            turn,
            address,
            instr,
            who,
            written_by: self.owner[address as usize],
        };
        match self.range {
            Some((from, to)) if (from..=to).contains(&turn) => {
                let line = self.line(&step);
                self.out.push_str(&line);
                self.out.push('\n');
            }
            Some(_) => {}
            None => {
                let recent = &mut self.recent[who];
                if recent.len() == LAST_STEPS {
                    recent.pop_front();
                }
                recent.push_back(step);
            }
        }
    }

    fn write(&mut self, _turn: u32, address: u32, who: usize) {
        self.owner[address as usize] = who as u8 + 1;
    }

    fn death(&mut self, turn: u32, _address: u32, who: usize) {
        if self.range.is_some() {
            let name = &self.record.fighters[who].name;
            let _ = writeln!(self.out, "turn {turn:>6}  {name} is out of processes");
        }
    }
}

fn header(record: &Record) -> String {
    let rules = &record.rules;
    let mut out = format!(
        "{}: {} cells, {} turns at most.\n",
        rules.name,
        thousands(rules.core_size),
        thousands(rules.max_turns)
    );
    for (who, fighter) in record.fighters.iter().enumerate() {
        let first = if who == record.setup.first {
            ", runs first"
        } else {
            ""
        };
        let at = record.setup.positions[who];
        let _ = writeln!(out, "{} starts at address {at}{first}.", fighter.name);
    }
    out
}

/// What happened, and how each loser came to its end.
pub fn explain(record: &Record) -> Result<String, String> {
    let film = Film::of(record).map_err(|e| e.to_string())?;
    let warriors = record.warriors().map_err(|e| e.to_string())?;
    let mut game = record.load(&warriors);
    let mut witness = Witness::new(record, &warriors);
    game.run_watched(u32::MAX, &mut witness);

    let mut out = header(record);
    out.push('\n');
    for (frame, text) in &film.story {
        let turn = (frame * film.step).min(film.turns);
        let _ = writeln!(out, "turn {:>7}  {text}", thousands(turn));
    }
    let _ = writeln!(out, "\n{}. {}", film.headline, film.reason);
    for who in 0..warriors.len() {
        let Some(turn) = game.death(who) else {
            let _ = writeln!(
                out,
                "\n{} had {} processes at the end.",
                witness.name(who),
                thousands(game.processes(who))
            );
            continue;
        };
        let _ = writeln!(
            out,
            "\nThe last steps of {}, which died in turn {}. Addresses count from its own first cell:",
            witness.name(who),
            thousands(turn)
        );
        for step in &witness.recent[who] {
            let _ = writeln!(out, "  {}", witness.line(step));
        }
    }
    Ok(out)
}

/// Every instruction run in some turns.
pub fn trace(record: &Record, from: u32, turns: u32) -> Result<String, String> {
    let warriors = record.warriors().map_err(|e| e.to_string())?;
    let mut game = record.load(&warriors);
    let mut witness = Witness::new(record, &warriors);
    let to = from.saturating_add(turns.saturating_sub(1));
    witness.range = Some((from, to));
    witness.out = header(record);
    witness
        .out
        .push_str("Addresses count from each warrior's own first cell.\n\n");
    game.run_watched(to, &mut witness);
    if game.turn() < from {
        let _ = writeln!(
            witness.out,
            "The match was over after {} turns.",
            thousands(game.turn())
        );
    }
    Ok(witness.out)
}

/// Some cells after a turn.
pub fn memory(record: &Record, turn: u32, at: i64, cells: u32) -> Result<String, String> {
    let warriors = record.warriors().map_err(|e| e.to_string())?;
    let mut game = record.load(&warriors);
    let mut witness = Witness::new(record, &warriors);
    game.run_watched(turn, &mut witness);

    let size = record.rules.core_size;
    let running = processes(&game, size);
    let mut out = header(record);
    let _ = writeln!(
        out,
        "Memory after turn {}. Addresses count from the first cell of {}.\n",
        thousands(game.turn()),
        witness.name(0)
    );
    let base = i64::from(record.setup.positions[0]);
    for i in 0..i64::from(cells.min(size)) {
        let address = (base + at + i).rem_euclid(size.into()) as usize;
        let mut line = format!(
            "{:>6}  {:<28} written by {}",
            at + i,
            game.core()[address].signed(size),
            witness.writer(witness.owner[address])
        );
        for (who, counts) in running.iter().enumerate() {
            match counts[address] {
                0 => {}
                1 => line.push_str(&format!("; {} has a process here", witness.name(who))),
                n => line.push_str(&format!("; {} has {n} processes here", witness.name(who))),
            }
        }
        let _ = writeln!(out, "{line}");
    }
    Ok(out)
}

/// How many processes each warrior has at each address.
fn processes(game: &Match, size: u32) -> Vec<Vec<u32>> {
    (0..game.fighters())
        .map(|who| {
            let mut counts = vec![0; size as usize];
            for address in game.queue(who) {
                counts[address as usize] += 1;
            }
            counts
        })
        .collect()
}
