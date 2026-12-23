//! One memory cell: an opcode, a modifier, and two operands with their addressing modes.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! named {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum $name { $($(#[$vmeta])* $variant),+ }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),+];

            pub const fn text(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            /// Finds a value by its written form, in any case.
            pub fn parse(text: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|v| v.text().eq_ignore_ascii_case(text))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(self.text())
            }
        }
    };
}

named! {
    /// The '94 draft's opcodes, then Segfight's own (see [`Op::is_extension`]).
    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "UPPERCASE")]
    Op {
        Dat = "DAT", Mov = "MOV", Add = "ADD", Sub = "SUB", Mul = "MUL", Div = "DIV", Mod = "MOD",
        Jmp = "JMP", Jmz = "JMZ", Jmn = "JMN", Djn = "DJN", Spl = "SPL", Slt = "SLT",
        Seq = "SEQ", Sne = "SNE", Nop = "NOP",
        /// Swaps what A and B point at.
        Swp = "SWP",
        /// Jumps to A if an enemy was the last to write the cell B points at.
        Jme = "JME",
        /// Guards the cell A points at: the next enemy write to it is lost.
        Grd = "GRD",
    }
}

named! {
    Modifier { A = "A", B = "B", AB = "AB", BA = "BA", F = "F", X = "X", I = "I" }
}

named! {
    Mode {
        Immediate = "#", Direct = "$",
        IndirectB = "@", DecrementB = "<", IncrementB = ">",
        IndirectA = "*", DecrementA = "{", IncrementA = "}",
    }
}

impl Op {
    /// Invented here, so only rulesets with `extensions` allow it.
    pub const fn is_extension(self) -> bool {
        matches!(self, Op::Swp | Op::Jme | Op::Grd)
    }

    /// The modifier an instruction gets when its author wrote none.
    pub const fn default_modifier(self, a: Mode, b: Mode) -> Modifier {
        let a_immediate = matches!(a, Mode::Immediate);
        let b_immediate = matches!(b, Mode::Immediate);
        match self {
            Op::Dat | Op::Nop => Modifier::F,
            Op::Mov | Op::Seq | Op::Sne | Op::Swp => match (a_immediate, b_immediate) {
                (true, _) => Modifier::AB,
                (false, true) => Modifier::B,
                (false, false) => Modifier::I,
            },
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod => match (a_immediate, b_immediate) {
                (true, _) => Modifier::AB,
                (false, true) => Modifier::B,
                (false, false) => Modifier::F,
            },
            Op::Slt if a_immediate => Modifier::AB,
            Op::Slt | Op::Jmp | Op::Jmz | Op::Jmn | Op::Djn | Op::Spl | Op::Jme | Op::Grd => {
                Modifier::B
            }
        }
    }
}

/// One memory cell. Operands are always below the core size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Instr {
    pub op: Op,
    pub modifier: Modifier,
    pub a_mode: Mode,
    pub b_mode: Mode,
    pub a: u16,
    pub b: u16,
}

impl Instr {
    /// What fills memory before the warriors are loaded.
    pub const EMPTY: Instr = Instr {
        op: Op::Dat,
        modifier: Modifier::F,
        a_mode: Mode::Direct,
        b_mode: Mode::Direct,
        a: 0,
        b: 0,
    };

    /// The cell as eight bytes, the same on every machine.
    pub const fn to_bytes(self) -> [u8; 8] {
        let [a0, a1] = self.a.to_le_bytes();
        let [b0, b1] = self.b.to_le_bytes();
        [
            self.op as u8,
            self.modifier as u8,
            self.a_mode as u8,
            self.b_mode as u8,
            a0,
            a1,
            b0,
            b1,
        ]
    }

    /// The cell as people write it, with far addresses shown as negative.
    pub fn signed(&self, core_size: u32) -> String {
        let near = |v: u16| {
            let v = i64::from(v);
            if v > i64::from(core_size) / 2 {
                v - i64::from(core_size)
            } else {
                v
            }
        };
        format!(
            "{}.{} {}{}, {}{}",
            self.op,
            self.modifier,
            self.a_mode,
            near(self.a),
            self.b_mode,
            near(self.b)
        )
    }
}

impl fmt::Display for Instr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{:<2} {}{:>6}, {}{:>6}",
            self.op, self.modifier, self.a_mode, self.a, self.b_mode, self.b
        )
    }
}
