//! Plays one battle here and in pMARS and compares every memory cell and every process.

use std::fs;
use std::path::Path;

use segfight_core::{Instr, Match, Rules, Setup, Warrior};

use crate::pmars::{Battle, Look, Move, Pmars};

pub struct Case {
    pub rules: Rules,
    /// What pMARS gets to read.
    pub sources: Vec<Vec<u8>>,
    /// The same, assembled here.
    pub warriors: Vec<Warrior>,
    /// See [`Battle::place`].
    pub place: u32,
}

/// Where both simulators agree the battle stands.
pub struct Agreed {
    pub setup: Setup,
    pub turns: u32,
    pub over: bool,
    /// pMARS ends this battle in the turn after these.
    pub cut: bool,
    pub survivors: Vec<bool>,
    /// Processes compared, and processes cdb did not show, one turn before the end.
    pub seen: [usize; 2],
    pub fingerprint: u64,
}

pub struct Mismatch {
    pub what: String,
    pub setup: Option<Setup>,
}

impl Case {
    /// Writes the sources to the scratch folder, with short names, since long ones crash the debugger.
    pub fn save(&self, dir: &Path) -> Vec<String> {
        let mut files = Vec::new();
        for (who, source) in self.sources.iter().enumerate() {
            let file = format!("w{who}.red");
            let named = |line: &[u8]| {
                line.trim_ascii_start()
                    .get(..5)
                    .is_some_and(|s| s.eq_ignore_ascii_case(b";name"))
            };
            let short = format!(";name W{who}").into_bytes();
            let lines: Vec<&[u8]> = source
                .split(|&c| c == b'\n')
                .map(|line| if named(line) { &short } else { line })
                .collect();
            fs::write(dir.join(&file), lines.join(&b'\n')).expect("the scratch folder is writable");
            files.push(file);
        }
        files
    }

    pub fn play(&self, setup: &Setup, turns: u32) -> Match {
        let warriors: Vec<&Warrior> = self.warriors.iter().collect();
        let mut game = Match::new(&self.rules, &warriors, setup);
        game.run_turns(turns);
        game
    }

    /// Compares after at most `turns` turns, and at a round's end also one turn before it.
    pub fn compare(&self, pmars: &Pmars, dir: &Path, turns: u32) -> Result<Agreed, Mismatch> {
        let files = self.save(dir);
        let battle = Battle {
            rules: &self.rules,
            files: &files,
            place: self.place,
        };
        let mut setup = None;
        let result = self.compare_in(pmars, dir, &battle, turns, &mut setup);
        result.map_err(|what| Mismatch { what, setup })
    }

    fn compare_in(
        &self,
        pmars: &Pmars,
        dir: &Path,
        battle: &Battle,
        turns: u32,
        found: &mut Option<Setup>,
    ) -> Result<Agreed, String> {
        let size = self.rules.core_size;
        let positions = match self.warriors.len() {
            1 => vec![0],
            2 => vec![0, self.place],
            // pMARS picks the places itself.
            _ => {
                let look = pmars.watch(dir, battle, &[Move::Stay])?.remove(0);
                let starts = self.warriors.iter().map(|warrior| warrior.start);
                look.queues
                    .iter()
                    .zip(starts)
                    .map(|(queue, start)| {
                        let head = queue[0].expect("cdb shows where everyone starts");
                        (head + size - start) % size
                    })
                    .collect()
            }
        };
        let setup = found
            .insert(Setup {
                positions,
                first: 0,
            })
            .clone();
        let mut game = self.play(&setup, turns);
        let mut cut = false;
        if !clock(&game, &self.rules).in_time {
            // pMARS stops earlier (see `clock`); compare the last whole turn it plays.
            cut = true;
            while !clock(&game, &self.rules).in_time {
                game = self.play(&setup, game.turn() - 1);
            }
        }
        let (turn, over) = (game.turn(), game.is_over());
        let total = executed(&game);

        let earlier = if over {
            self.play(&setup, turn - 1)
        } else {
            self.play(&setup, turn)
        };
        let before = executed(&earlier);
        let mut moves = vec![Move::Stay];
        if before > 0 {
            moves.push(Move::Run(before));
        }
        let looks = pmars.watch(dir, battle, &moves)?;
        agree(&self.play(&setup, 0), &looks[0])?;
        let look = looks.last().expect("there is a look for each move");
        agree(&earlier, look)?;
        let left = clock(&earlier, &self.rules).turns_left;
        if look.cycles_left != left {
            return Err(format!(
                "after {} turns, pMARS has {} left instead of {left}",
                earlier.turn(),
                look.cycles_left
            ));
        }
        if over {
            moves.push(Move::Finish(total - before));
            let looks = pmars.watch(dir, battle, &moves)?;
            agree(&game, looks.last().expect("there is a look for each move"))?;
        }
        Ok(Agreed {
            turns: turn,
            over,
            cut,
            seen: [true, false].map(|seen| {
                look.queues
                    .iter()
                    .flatten()
                    .filter(|pc| pc.is_some() == seen)
                    .count()
            }),
            survivors: (0..self.warriors.len())
                .map(|who| game.alive(who))
                .collect(),
            fingerprint: fingerprint(game.core()),
            setup,
        })
    }

    /// The first turn after which the simulators disagree, given how they do after `turns`.
    pub fn first_mismatch(
        &self,
        pmars: &Pmars,
        dir: &Path,
        turns: u32,
        mut mismatch: Mismatch,
    ) -> (u32, Mismatch) {
        let (mut good, mut bad) = (None, turns);
        while good.map_or(0, |turn| turn + 1) < bad {
            let low = good.map_or(0, |turn| turn + 1);
            let middle = low + (bad - low) / 2;
            match self.compare(pmars, dir, middle) {
                Ok(_) => good = Some(middle),
                Err(found) => (bad, mismatch) = (middle, found),
            }
        }
        (bad, mismatch)
    }

    pub fn describe(&self, mismatch: &Mismatch) -> String {
        let rules = &self.rules;
        let mut text = format!(
            "pmars -s {} -c {} -p {} -l {} -d {} -F {}\n",
            rules.core_size,
            rules.max_turns,
            rules.max_processes,
            rules.max_length,
            rules.min_distance,
            self.place
        );
        if let Some(setup) = &mismatch.setup {
            text += &format!("positions {:?}\n", setup.positions);
        }
        text + &mismatch.what
    }
}

/// How many instructions ran. Once too few warriors are left, the rest of the turn is not played.
fn executed(game: &Match) -> u64 {
    let fighters = game.fighters();
    let turn = game.turn();
    let deaths: Vec<Option<u32>> = (0..fighters).map(|who| game.death(who)).collect();
    let all: u64 = deaths
        .iter()
        .map(|death| u64::from(death.unwrap_or(turn)))
        .sum();
    let alive = deaths.iter().filter(|death| death.is_none()).count();
    if alive > usize::from(fighters > 1) {
        return all;
    }
    let last = deaths
        .iter()
        .rposition(|&death| death == Some(turn))
        .expect("someone's death ended it");
    all - deaths[last..]
        .iter()
        .filter(|death| death.is_none())
        .count() as u64
}

struct Clock {
    /// What cdb shows as `Cycle`.
    turns_left: u32,
    /// Whether pMARS gets as far as this.
    in_time: bool,
}

/// How long pMARS would play on.
///
/// Found by experiment: pMARS counts down single instructions, from turns times warriors. When a warrior
/// dies, it takes off that warrior's share, rounded up, and one more. So with three or more warriors, each
/// death brings the end forward a little, even to the middle of a turn. If that skips past zero, pMARS
/// never stops.
fn clock(game: &Match, rules: &Rules) -> Clock {
    let fighters = game.fighters();
    let turn = game.turn();
    let mut deaths: Vec<(u32, usize)> = (0..fighters)
        .filter_map(|who| Some((game.death(who)?, who)))
        .collect();
    deaths.sort_unstable();
    let mut left = u64::from(rules.max_turns) * fighters as u64;
    let mut alive = fighters as u64;
    let mut done = 0;
    let mut in_time = true;
    for (turn, who) in deaths {
        let before: u64 = (0..fighters)
            .map(|other| {
                u64::from(
                    game.death(other)
                        .unwrap_or(u32::MAX)
                        .min(turn - u32::from(other >= who)),
                )
            })
            .sum();
        in_time &= before - done < left;
        left = left.saturating_sub(before - done);
        let share = left.div_ceil(alive) + 1;
        alive -= 1;
        in_time &= left >= share || alive <= 1;
        left = left.saturating_sub(share);
        done = before + 1;
    }
    let rest = executed(game) - done;
    // At the limit itself the round is over, which is right only if we think so too.
    in_time &= rest < left
        || (rest == left && turn == rules.max_turns)
        || alive <= u64::from(fighters > 1);
    left = left.saturating_sub(rest);
    Clock {
        turns_left: left.div_ceil(alive.max(1)) as u32,
        in_time,
    }
}

/// Compares every cell and every process that cdb shows.
fn agree(ours: &Match, pmars: &Look) -> Result<(), String> {
    let turn = ours.turn();
    let mut different = (0..pmars.core.len()).filter(|&at| ours.core()[at] != pmars.core[at]);
    if let Some(at) = different.next() {
        return Err(format!(
            "after {turn} turns, {} cells differ, first {at}:\n  segfight {}\n  pMARS    {}",
            1 + different.count(),
            ours.core()[at],
            pmars.core[at]
        ));
    }
    for (who, theirs) in pmars.queues.iter().enumerate() {
        let queue = ours.queue(who);
        if queue.len() != theirs.len()
            || queue
                .iter()
                .zip(theirs)
                .any(|(a, b)| b.is_some_and(|b| *a != b))
        {
            let theirs: Vec<String> = theirs
                .iter()
                .map(|pc| pc.map_or("?".into(), |pc: u32| pc.to_string()))
                .collect();
            return Err(format!(
                "after {turn} turns, warrior {who}'s processes differ:\n  segfight {queue:?}\n  pMARS    [{}]",
                theirs.join(", ")
            ));
        }
    }
    Ok(())
}

/// FNV-1a over every cell.
pub fn fingerprint(core: &[Instr]) -> u64 {
    core.iter()
        .flat_map(|cell| cell.to_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}
