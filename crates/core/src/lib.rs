//! Segfight's Redcode assembler and Core War simulator.
//!
//! The language is the ICWS '94 draft with pMARS's assembler extensions (`EQU`, `FOR`/`ROF`,
//! `;assert`), without P-space, plus a few instructions of our own that only experimental rules allow.

mod asm;
mod expr;
mod instr;
mod mars;
mod rules;

pub use asm::{MAX_SOURCE, Problem, Warrior, assemble};
pub use instr::{Instr, Mode, Modifier, Op};
pub use mars::{Match, Setup, Watch};
pub use rules::{MAX_FIGHTERS, RULES_VERSION, Rules};
