//! What a match is played under.

use serde::{Deserialize, Serialize};

use crate::instr::Op;

/// The newest ruleset format this build understands.
pub const RULES_VERSION: u32 = 1;
pub const MAX_FIGHTERS: u32 = 10;

/// A ruleset. A build that meets a field or version it does not know refuses the ruleset, since
/// playing on without it would give a different match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub version: u32,
    pub id: String,
    pub name: String,
    /// One sentence for players.
    #[serde(default)]
    pub summary: String,
    /// Cells of memory.
    pub core_size: u32,
    /// Instructions a warrior may have.
    pub max_length: u32,
    /// Turns until a tie. In one turn every living warrior runs one instruction.
    pub max_turns: u32,
    /// Processes a warrior may have at once.
    pub max_processes: u32,
    /// Fewest cells between the first instructions of two warriors.
    pub min_distance: u32,
    pub fighters: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub banned: Vec<Op>,
    /// Allows the instructions Segfight invented.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extensions: bool,
}

impl Rules {
    /// The settings most published warriors were written for.
    pub fn classic() -> Rules {
        Rules {
            version: RULES_VERSION,
            id: "classic".into(),
            name: "Classic".into(),
            summary: "The standard game. These rules never change.".into(),
            core_size: 8000,
            max_length: 100,
            max_turns: 80_000,
            max_processes: 8000,
            min_distance: 100,
            fighters: 2,
            banned: Vec::new(),
            extensions: false,
        }
    }

    /// Says what is wrong with a ruleset nobody could play.
    pub fn check(&self) -> Result<(), String> {
        let within = |what: &str, value: u32, low: u32, high: u32| {
            if (low..=high).contains(&value) {
                Ok(())
            } else {
                Err(format!("{what} is {value}; it must be {low} to {high}"))
            }
        };
        if self.version != RULES_VERSION {
            return Err(format!(
                "these rules use format {}; this version of Segfight reads format {RULES_VERSION}",
                self.version
            ));
        }
        within("core_size", self.core_size, 20, 65_535)?;
        within("max_length", self.max_length, 1, 1000)?;
        within("max_turns", self.max_turns, 1, 1_000_000)?;
        within("max_processes", self.max_processes, 1, 65_535)?;
        within("fighters", self.fighters, 1, MAX_FIGHTERS)?;
        within(
            "min_distance",
            self.min_distance,
            self.max_length,
            self.core_size,
        )?;
        if self.fighters * self.min_distance > self.core_size {
            return Err(format!(
                "{} warriors, {} cells apart, do not fit in {} cells",
                self.fighters, self.min_distance, self.core_size
            ));
        }
        for (what, text, most) in [
            ("id", &self.id, 40),
            ("name", &self.name, 40),
            ("summary", &self.summary, 300),
        ] {
            if text.chars().count() > most {
                return Err(format!("the {what} is longer than {most} characters"));
            }
        }
        if self.banned.len() > Op::ALL.len() {
            return Err("some instruction is banned twice".into());
        }
        if self.banned.contains(&Op::Dat) {
            return Err("DAT cannot be banned: empty memory is made of it".into());
        }
        Ok(())
    }

    /// Why a warrior may not use this opcode, if it may not.
    pub(crate) fn refuses(&self, op: Op) -> Option<String> {
        if self.banned.contains(&op) {
            Some(format!("{op} is banned under these rules ({})", self.name))
        } else if op.is_extension() && !self.extensions {
            Some(format!(
                "{op} is not allowed under these rules ({})",
                self.name
            ))
        } else {
            None
        }
    }
}
