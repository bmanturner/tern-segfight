//! A match on file: what went in and what came out. Playing it again gives the same match, so no
//! memory contents are ever stored or sent.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::asm::{Problem, Warrior, assemble};
use crate::mars::{Match, Setup};
use crate::rules::Rules;

/// The newest record format this build reads.
pub const RECORD_VERSION: u32 = 1;
/// Raise this whenever a change makes any match come out differently.
pub const ENGINE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    /// The simulator that played it.
    pub engine: u32,
    pub rules: Rules,
    pub fighters: Vec<Fighter>,
    pub setup: Setup,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fighter {
    pub name: String,
    /// Who it belongs to; empty in local matches.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub player: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub turns: u32,
    /// The only warrior left running. Without one, the match was a tie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<usize>,
    /// The turn each warrior died in, or 0 if it was still running.
    pub deaths: Vec<u32>,
    /// [`Match::fingerprint`] at the end, as 16 hexadecimal digits.
    pub fingerprint: String,
}

impl Outcome {
    /// The outcome of a match that is over.
    pub fn of(game: &Match) -> Outcome {
        Outcome {
            turns: game.turn(),
            winner: game.winner(),
            deaths: (0..game.fighters())
                .map(|who| game.death(who).unwrap_or(0))
                .collect(),
            fingerprint: format!("{:016x}", game.fingerprint()),
        }
    }
}

/// Plays a match to its end.
pub fn play(rules: &Rules, warriors: &[&Warrior], setup: &Setup) -> Outcome {
    let mut game = Match::new(rules, warriors, setup);
    game.run();
    Outcome::of(&game)
}

/// Why a record cannot be played again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// Made by a newer Segfight, or by a simulator that played differently.
    OtherVersion,
    Broken(String),
    Source {
        fighter: usize,
        problems: Vec<Problem>,
    },
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecordError::OtherVersion => {
                f.write_str("this match was played by another version of Segfight")
            }
            RecordError::Broken(why) => write!(f, "this match cannot be replayed: {why}"),
            RecordError::Source { fighter, problems } => {
                write!(f, "warrior {} does not assemble", fighter + 1)?;
                problems
                    .iter()
                    .try_for_each(|problem| write!(f, "; {problem}"))
            }
        }
    }
}

impl std::error::Error for RecordError {}

impl Record {
    /// Plays a match and keeps what is needed to play it again.
    pub fn new(rules: &Rules, fighters: Vec<Fighter>, setup: Setup) -> Result<Record, RecordError> {
        let mut record = Record {
            version: RECORD_VERSION,
            engine: ENGINE_VERSION,
            rules: rules.clone(),
            fighters,
            setup,
            outcome: Outcome {
                turns: 0,
                winner: None,
                deaths: Vec::new(),
                fingerprint: String::new(),
            },
        };
        let warriors = record.warriors()?;
        let mut game = record.load(&warriors);
        game.run();
        record.outcome = Outcome::of(&game);
        Ok(record)
    }

    /// The warriors, assembled. Records come over the network, so everything is checked here.
    pub fn warriors(&self) -> Result<Vec<Warrior>, RecordError> {
        if self.version != RECORD_VERSION || self.engine != ENGINE_VERSION {
            return Err(RecordError::OtherVersion);
        }
        self.rules.check().map_err(RecordError::Broken)?;
        let count = self.fighters.len();
        let setup = &self.setup;
        if count == 0
            || count > self.rules.fighters as usize
            || setup.positions.len() != count
            || setup.first >= count
            || !setup.keeps_distance(&self.rules)
        {
            return Err(RecordError::Broken(
                "the warriors are placed wrongly".into(),
            ));
        }
        let mut warriors = Vec::with_capacity(count);
        for (fighter, entry) in self.fighters.iter().enumerate() {
            let warrior = assemble(&entry.source, &self.rules)
                .map_err(|problems| RecordError::Source { fighter, problems })?;
            warriors.push(warrior);
        }
        Ok(warriors)
    }

    /// The match at its beginning, with what [`Record::warriors`] gave.
    pub fn load(&self, warriors: &[Warrior]) -> Match {
        Match::new(
            &self.rules,
            &warriors.iter().collect::<Vec<_>>(),
            &self.setup,
        )
    }
}
