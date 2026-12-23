//! Says what happens in a match, in words. Every sentence states something that was measured.

use std::collections::HashMap;

use segfight_core::Match;

/// How long the opening is studied for, in turns.
const OPENING: u32 = 1500;
/// Frames between two comments, so that they can be read.
const PAUSE: u32 = 45;

pub struct Ending {
    pub comments: Vec<(u32, String)>,
    pub headline: String,
    pub reason: String,
}

struct Actor {
    name: String,
    position: u32,
    length: u32,
    /// Addresses written during the opening outside its own code.
    writes: Vec<u32>,
    peak: u32,
    /// The largest process count already mentioned.
    told: u32,
    moved_out: bool,
    faded: bool,
}

pub struct Story {
    actors: Vec<Actor>,
    core_size: u32,
    step: u32,
    comments: Vec<(u32, String)>,
    /// Turn, owner of the fatal cell, and who died.
    deaths: Vec<(u32, u8, usize)>,
    deaths_told: usize,
    opening_told: bool,
    /// Frames in a row in which nothing changed hands.
    quiet: u32,
}

impl Story {
    pub fn new(
        names: Vec<String>,
        core_size: u32,
        positions: &[u32],
        lengths: &[u32],
        step: u32,
    ) -> Story {
        let actors = names
            .into_iter()
            .zip(positions.iter().zip(lengths))
            .map(|(name, (&position, &length))| Actor {
                name,
                position,
                length,
                writes: Vec::new(),
                peak: 1,
                told: 9,
                moved_out: false,
                faded: false,
            })
            .collect();
        Story {
            actors,
            core_size,
            step,
            comments: Vec::new(),
            deaths: Vec::new(),
            deaths_told: 0,
            opening_told: false,
            quiet: 0,
        }
    }

    pub fn write(&mut self, turn: u32, address: u32, who: usize) {
        if turn <= OPENING {
            let size = self.core_size;
            let actor = &mut self.actors[who];
            if !actor.is_home(address, size) {
                actor.writes.push(address);
            }
        }
    }

    pub fn death(&mut self, turn: u32, owner: u8, who: usize) {
        self.deaths.push((turn, owner, who));
    }

    fn may_speak(&self, frame: u32) -> bool {
        self.comments
            .last()
            .is_none_or(|(last, _)| frame >= last + PAUSE)
    }

    /// Looks at the match after a frame.
    pub fn frame(&mut self, frame: u32, game: &Match, changed: bool) {
        self.quiet = if changed { 0 } else { self.quiet + 1 };

        if self.deaths_told < self.deaths.len() {
            let text = self.deaths[self.deaths_told..]
                .iter()
                .map(|&(_, _, who)| format!("{} is out of processes.", self.actors[who].name))
                .collect::<Vec<_>>()
                .join(" ");
            self.deaths_told = self.deaths.len();
            self.comments.push((frame, text));
        }

        if !self.opening_told && (frame * self.step >= OPENING || game.is_over()) {
            self.opening_told = true;
            // The opening is described from the start, now that it is known.
            let text = self.opening(game);
            self.comments.insert(0, (0, text));
        }

        for who in 0..self.actors.len() {
            let processes = game.processes(who);
            let speak = self.opening_told && self.may_speak(frame);
            let size = self.core_size;
            let actor = &mut self.actors[who];
            actor.peak = actor.peak.max(processes);
            if !speak || processes == 0 {
                continue;
            }
            let text = if processes >= actor.told.saturating_mul(4) {
                actor.told = processes;
                format!(
                    "{} is up to {} processes.",
                    actor.name,
                    thousands(processes)
                )
            } else if !actor.moved_out && game.queue(who).iter().all(|&at| !actor.is_home(at, size))
            {
                actor.moved_out = true;
                format!(
                    "{} has left its first cells and runs elsewhere.",
                    actor.name
                )
            } else if !actor.faded && actor.peak >= 12 && processes * 4 <= actor.peak {
                actor.faded = true;
                if processes == 1 {
                    format!("{} is down to its last process.", actor.name)
                } else {
                    format!(
                        "{} is down to {} processes from {}.",
                        actor.name,
                        processes,
                        thousands(actor.peak)
                    )
                }
            } else {
                continue;
            };
            self.comments.push((frame, text));
        }

        if self.quiet == 150 && self.opening_told && !game.is_over() && self.may_speak(frame) {
            self.comments
                .push((frame, "No cell has changed hands for a while.".into()));
        }
    }

    fn opening(&self, game: &Match) -> String {
        // With a crowd, one sentence each would be too much to read.
        if self.actors.len() > 3 {
            return format!("{} warriors, one memory.", self.actors.len());
        }
        self.actors
            .iter()
            .enumerate()
            .map(|(who, actor)| actor.opening(self.core_size, game.processes(who)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn finish(self, winner: Option<usize>, turns: u32) -> Ending {
        let name = |who: usize| self.actors[who].name.as_str();
        let headline = match winner {
            Some(who) => format!("{} wins", name(who)),
            None => "Tie".into(),
        };
        let reason = match self.deaths.last() {
            Some(&(turn, owner, who))
                if winner.is_some() || self.deaths.len() == self.actors.len() =>
            {
                let how = match owner {
                    0 => "The last one ran into empty memory.".into(),
                    owner if usize::from(owner) == who + 1 => {
                        "The last one stopped in a cell it had written itself.".into()
                    }
                    owner => format!(
                        "The last one stopped in a cell {} wrote.",
                        name(usize::from(owner) - 1)
                    ),
                };
                format!(
                    "{} ran out of processes at turn {}. {how}",
                    name(who),
                    thousands(turn)
                )
            }
            _ => {
                let left = self.actors.len() - self.deaths.len();
                let who = if left == 2 {
                    "Both".into()
                } else {
                    format!("{left} warriors")
                };
                format!("{who} were still running after {} turns.", thousands(turns))
            }
        };
        Ending {
            headline,
            reason,
            comments: self.comments,
        }
    }
}

impl Actor {
    fn is_home(&self, address: u32, core_size: u32) -> bool {
        (address + core_size - self.position) % core_size < self.length
    }

    /// What it did in the opening, from where it wrote.
    fn opening(&self, core_size: u32, processes: u32) -> String {
        let name = &self.name;
        if self.writes.len() < 8 {
            return if processes > 1 {
                format!("{name} splits into {} processes.", thousands(processes))
            } else {
                format!("{name} keeps to its own cells.")
            };
        }
        let mut steps: HashMap<u32, usize> = HashMap::new();
        for pair in self.writes.windows(2) {
            *steps
                .entry((pair[1] + core_size - pair[0]) % core_size)
                .or_default() += 1;
        }
        // The smaller step decides between equals: a map has no order of its own.
        let (step, times) = steps
            .into_iter()
            .max_by_key(|&(step, times)| (times, std::cmp::Reverse(step)))
            .unwrap_or_default();
        let step = step.min(core_size - step);
        if times * 10 < self.writes.len() * 6 || step == 0 {
            return format!("{name} writes all over the place.");
        }
        match step {
            1 => format!("{name} writes cell after cell."),
            _ => format!("{name} hits every {} cell.", ordinal(step)),
        }
    }
}

fn ordinal(n: u32) -> String {
    const WORDS: [&str; 9] = [
        "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    ];
    if let Some(word) = (n as usize).checked_sub(2).and_then(|i| WORDS.get(i)) {
        return (*word).into();
    }
    let ending = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{}{ending}", thousands(n))
}

/// 23159 as `23,159`.
pub fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
