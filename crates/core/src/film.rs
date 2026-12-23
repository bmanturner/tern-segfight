//! Turns a match into what the pane needs to play it: who owns which cell in each frame, how many
//! processes everyone has, and the whole match as one picture.
//!
//! All numbers are text. A digit is one character from `#` to `Z`, base 56, most significant first:
//! printable, never escaped in JSON, and quick to read in Luau. A *run* is five digits: three for its
//! first cell, one for its length, one for the owner (0 for nobody, else the fighter's index plus one).

use crate::{Outcome, Record, RecordError, Rules, Watch};
use serde::Serialize;

use crate::story::Story;
pub use crate::story::thousands;

/// Frame 0 is the start, so a film has one frame more: as many as Tern's slider has steps.
const MAX_FRAMES: u32 = 1000;
/// A film larger than this gets fewer frames. Tern's panes stay quick well beyond it.
const MAX_CELLS_TEXT: usize = 600_000;
const BASE: u32 = 56;
const FIRST_DIGIT: u8 = b'#';

const PICTURE_COLUMNS: u32 = 500;
const PICTURE_ROWS: u32 = 200;

#[derive(Serialize)]
pub struct Film {
    pub rules: Rules,
    pub fighters: Vec<Star>,
    pub turns: u32,
    /// Turns from one frame to the next.
    pub step: u32,
    /// The last frame's number.
    pub last: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<usize>,
    /// Runs that changed, frame after frame.
    pub cells: String,
    /// Where each frame ends in `cells`: four digits a frame, starting with frame 0.
    pub ends: String,
    /// Whole memories to jump from.
    pub keys: Vec<Key>,
    /// Comments, each from the frame it belongs to.
    pub story: Vec<(u32, String)>,
    pub headline: String,
    pub reason: String,
    pub picture: Picture,
}

#[derive(Serialize)]
pub struct Star {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub player: String,
    /// Processes in each frame, three digits a frame.
    pub processes: String,
}

/// The memory at `frame`, as runs.
#[derive(Serialize)]
pub struct Key {
    pub frame: u32,
    pub cells: String,
}

/// Memory from left to right, time from top to bottom. A run's first cell is `row * columns + column`.
#[derive(Serialize)]
pub struct Picture {
    pub columns: u32,
    pub rows: u32,
    pub cells: String,
}

impl Film {
    pub fn of(record: &Record) -> Result<Film, RecordError> {
        let mut most = MAX_FRAMES;
        loop {
            let film = shoot(record, most)?;
            if film.cells.len() <= MAX_CELLS_TEXT || most < 100 {
                return Ok(film);
            }
            most /= 2;
        }
    }
}

impl Picture {
    /// Who owns each cell, row after row: 0 for nobody, else the fighter's index plus one.
    pub fn owners(&self) -> Vec<u8> {
        let mut owners = vec![0; (self.columns * self.rows) as usize];
        apply(&mut owners, &self.cells);
        owners
    }
}

fn read(text: &str, from: usize, digits: usize) -> u32 {
    text.as_bytes()[from..from + digits]
        .iter()
        .fold(0, |sum, digit| sum * BASE + u32::from(digit - FIRST_DIGIT))
}

/// Paints runs over what is there.
fn apply(cells: &mut [u8], runs: &str) {
    for at in (0..runs.len()).step_by(5) {
        let first = read(runs, at, 3) as usize;
        let length = read(runs, at + 3, 1) as usize;
        cells[first..first + length].fill(read(runs, at + 4, 1) as u8);
    }
}

fn push_digits(out: &mut String, value: u32, digits: u32) {
    debug_assert!(value < BASE.pow(digits));
    for place in (0..digits).rev() {
        let digit = value / BASE.pow(place) % BASE;
        out.push(char::from(FIRST_DIGIT + digit as u8));
    }
}

/// Writes the cells `owners` yields, in rising order, as runs.
fn push_runs(out: &mut String, owners: impl Iterator<Item = (u32, u8)>) {
    let mut run: Option<(u32, u32, u8)> = None;
    let mut flush = |run: Option<(u32, u32, u8)>| {
        if let Some((first, length, owner)) = run {
            push_digits(out, first, 3);
            push_digits(out, length, 1);
            push_digits(out, owner.into(), 1);
        }
    };
    for (cell, owner) in owners {
        match &mut run {
            Some((first, length, same))
                if *first + *length == cell && *same == owner && *length < BASE - 1 =>
            {
                *length += 1;
            }
            _ => flush(run.replace((cell, 1, owner))),
        }
    }
    flush(run);
}

/// Follows a match from frame to frame.
struct Camera {
    owner: Vec<u8>,
    /// `owner` as the last frame showed it.
    shown: Vec<u8>,
    touched: Vec<u32>,
    is_touched: Vec<bool>,
    picture: Vec<u8>,
    columns: u32,
    rows: u32,
    turns: u32,
    story: Story,
}

impl Watch for Camera {
    fn write(&mut self, turn: u32, address: u32, who: usize) {
        let at = address as usize;
        self.story.write(turn, address, who);
        self.owner[at] = who as u8 + 1;
        if !self.is_touched[at] {
            self.is_touched[at] = true;
            self.touched.push(address);
        }
        let row = scale(turn - 1, self.rows, self.turns);
        let column = scale(address, self.columns, self.owner.len() as u32);
        self.picture[(row * self.columns + column) as usize] = who as u8 + 1;
    }

    fn death(&mut self, turn: u32, address: u32, who: usize) {
        self.story.death(turn, self.owner[address as usize], who);
    }
}

fn scale(value: u32, to: u32, from: u32) -> u32 {
    (u64::from(value) * u64::from(to) / u64::from(from)) as u32
}

fn shoot(record: &Record, most: u32) -> Result<Film, RecordError> {
    let warriors = record.warriors()?;
    let mut game = record.load(&warriors);
    game.run();
    if Outcome::of(&game) != record.outcome {
        return Err(RecordError::Broken(
            "it comes out differently on this computer".into(),
        ));
    }
    let turns = game.turn();
    let winner = game.winner();
    let step = turns.div_ceil(most).max(1);

    let cells = record.rules.core_size;
    let mut owner = vec![0; cells as usize];
    for (who, (warrior, position)) in warriors.iter().zip(&record.setup.positions).enumerate() {
        for i in 0..warrior.code.len() as u32 {
            owner[((position + i) % cells) as usize] = who as u8 + 1;
        }
    }
    let columns = cells.min(PICTURE_COLUMNS);
    let rows = turns.min(PICTURE_ROWS);
    let names = record.fighters.iter().map(|f| f.name.clone()).collect();
    let lengths: Vec<u32> = warriors.iter().map(|w| w.code.len() as u32).collect();
    let mut camera = Camera {
        shown: vec![0; cells as usize],
        touched: (0..cells)
            .filter(|&cell| owner[cell as usize] != 0)
            .collect(),
        is_touched: owner.iter().map(|&owner| owner != 0).collect(),
        story: Story::new(names, cells, &record.setup.positions, &lengths, step),
        owner,
        picture: vec![0; (columns * rows) as usize],
        columns,
        rows,
        turns,
    };

    let mut game = record.load(&warriors);
    let mut text = String::new();
    let mut ends = String::new();
    let mut keys = Vec::new();
    let mut since_key = 0;
    let mut processes = vec![String::new(); warriors.len()];
    let mut frame = 0;
    loop {
        // What changed since the last frame.
        let Camera {
            owner,
            shown,
            touched,
            is_touched,
            ..
        } = &mut camera;
        touched.sort_unstable();
        let before = text.len();
        push_runs(
            &mut text,
            touched
                .iter()
                .map(|&cell| (cell, owner[cell as usize]))
                .filter(|&(cell, owner)| shown[cell as usize] != owner),
        );
        push_digits(&mut ends, text.len() as u32, 4);
        for cell in touched.drain(..) {
            shown[cell as usize] = owner[cell as usize];
            is_touched[cell as usize] = false;
        }
        for (who, text) in processes.iter_mut().enumerate() {
            push_digits(text, game.processes(who), 3);
        }
        let changed = text.len() - before;
        camera.story.frame(frame, &game, changed > 0);

        // A whole memory whenever the changes since the last one weigh as much as it does.
        since_key += changed;
        if frame > 0 && since_key > 20_000 {
            let mut whole = String::new();
            let owned = camera
                .shown
                .iter()
                .enumerate()
                .filter(|&(_, &owner)| owner != 0);
            push_runs(&mut whole, owned.map(|(cell, &owner)| (cell as u32, owner)));
            if since_key > whole.len() {
                keys.push(Key {
                    frame,
                    cells: whole,
                });
                since_key = 0;
            }
        }

        if game.is_over() {
            break;
        }
        frame += 1;
        game.run_watched(step, &mut camera);
    }

    let mut picture = String::new();
    let painted = camera
        .picture
        .iter()
        .enumerate()
        .filter(|&(_, &owner)| owner != 0);
    push_runs(
        &mut picture,
        painted.map(|(cell, &owner)| (cell as u32, owner)),
    );
    let ending = camera.story.finish(winner, turns);
    Ok(Film {
        rules: record.rules.clone(),
        fighters: record
            .fighters
            .iter()
            .zip(processes)
            .map(|(fighter, processes)| Star {
                name: fighter.name.clone(),
                player: fighter.player.clone(),
                processes,
            })
            .collect(),
        turns,
        step,
        last: frame,
        winner,
        cells: text,
        ends,
        keys,
        story: ending.comments,
        headline: ending.headline,
        reason: ending.reason,
        picture: Picture {
            columns,
            rows,
            cells: picture,
        },
    })
}

#[cfg(test)]
mod tests {
    use crate::{Fighter, Setup, rulesets};

    use super::*;

    const MICE: &str = "ptr dat #0, #0\nstart mov #12, ptr\nloop mov @ptr, <5\n djn loop, ptr\n spl @3, #0\n add #653, 2\n jmz -5, -6\n dat #0, #833\n end start";
    const PAPER: &str =
        "spl 1\n spl 1\n spl @0, >2000\n mov }-1, >-1\n mov }-2, >-2\n jmp -3, <300";
    const DWARF: &str = "add #4, 3\n mov 2, @2\n jmp -2\n dat 0, 0";

    fn film(rules: &Rules, sources: &[&str], seed: u64) -> (Record, Film) {
        let fighters = sources
            .iter()
            .enumerate()
            .map(|(i, source)| Fighter {
                name: format!("W{i}"),
                player: String::new(),
                source: (*source).into(),
            })
            .collect();
        let setup = Setup::random(rules, sources.len(), seed);
        let record = Record::new(rules, fighters, setup).unwrap();
        let film = Film::of(&record).unwrap();
        (record, film)
    }

    /// Plays films the way the pane does and compares them with the match itself.
    #[test]
    fn frames_and_keys_show_the_memory_as_it_was() {
        struct Owners(Vec<u8>);
        impl Watch for Owners {
            fn write(&mut self, _: u32, address: u32, who: usize) {
                self.0[address as usize] = who as u8 + 1;
            }
            fn death(&mut self, _: u32, _: u32, _: usize) {}
        }
        for (id, sources) in [
            ("classic", &[DWARF, MICE][..]),
            ("classic", &[PAPER, MICE]),
            ("wide-open", &[PAPER, PAPER]),
            (
                "ten-in-a-room",
                &[
                    PAPER, MICE, DWARF, PAPER, MICE, DWARF, MICE, MICE, PAPER, DWARF,
                ],
            ),
            ("nano", &["mov 0, 1", "jmp 0, <-5"]),
        ] {
            let (record, film) = film(rulesets::find(id).unwrap(), sources, 7);
            assert!(film.last <= MAX_FRAMES);
            assert_eq!(film.ends.len(), 4 * (film.last as usize + 1));

            let warriors = record.warriors().unwrap();
            let mut game = record.load(&warriors);
            let size = record.rules.core_size as usize;
            let mut memory = vec![0; size];
            apply(&mut memory, &film.cells[..read(&film.ends, 0, 4) as usize]);
            let mut owners = Owners(memory.clone());
            let mut keys = film.keys.iter().peekable();
            for frame in 1..=film.last as usize {
                game.run_watched(film.step, &mut owners);
                let from = read(&film.ends, 4 * (frame - 1), 4) as usize;
                let to = read(&film.ends, 4 * frame, 4) as usize;
                apply(&mut memory, &film.cells[from..to]);
                assert!(memory == owners.0, "{id}, frame {frame}");
                for (who, star) in film.fighters.iter().enumerate() {
                    assert_eq!(read(&star.processes, 3 * frame, 3), game.processes(who));
                }
                if let Some(key) = keys.next_if(|key| key.frame as usize == frame) {
                    let mut whole = vec![0; size];
                    apply(&mut whole, &key.cells);
                    assert!(whole == memory, "{id}, key at {frame}");
                }
            }
            assert!(game.is_over());
            assert!(keys.next().is_none());
        }
    }
}
