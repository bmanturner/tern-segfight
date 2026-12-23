//! Segfight's Redcode assembler and Core War simulator.
//!
//! The language is the ICWS '94 draft with pMARS's assembler extensions (`EQU`, `FOR`/`ROF`,
//! `;assert`), without P-space, plus a few instructions of our own that only experimental rules allow.

mod asm;
mod expr;
pub mod film;
pub mod house;
mod instr;
mod mars;
mod record;
mod rules;
pub mod rulesets;
mod story;

pub use asm::{MAX_SOURCE, Problem, Warrior, assemble};
pub use instr::{Instr, Mode, Modifier, Op};
pub use mars::{Match, Setup, Watch};
pub use record::{ENGINE_VERSION, Fighter, Outcome, RECORD_VERSION, Record, RecordError, play};
pub use rules::{MAX_FIGHTERS, RULES_VERSION, Rules};
