//! Invents Redcode sources that use the whole language, almost always correctly.

use segfight_core::{Mode, Modifier, Op, Rules};

use crate::util::Random;

const ARITHMETIC: &[&str] = &["+", "-", "*", "/", "%", "+", "-", "*"];
const LOGIC: &[&str] = &["==", "!=", "<", ">", "<=", ">=", "&&", "||"];
const PREDEFINED: &[&str] = &[
    "CORESIZE",
    "MAXPROCESSES",
    "MAXCYCLES",
    "MAXLENGTH",
    "MINDISTANCE",
    "ROUNDS",
    "CURLINE",
    "CURLINE",
    "WARRIORS",
];

/// How an expression holds together without parentheses.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Loose {
    /// A number, a name or anything in parentheses.
    No,
    /// Joined by arithmetic.
    Arithmetic,
    /// Joined by comparisons, `&&`, `||` or assignments.
    Logic,
}

/// Something an `EQU` gave a name to.
enum Given {
    Constant(String, Loose),
    Block(String),
}

struct Writer<'a> {
    random: &'a mut Random,
    text: String,
    /// Labels of instructions, declared somewhere or other.
    labels: Vec<String>,
    /// How many of `labels` have been written down.
    placed: usize,
    /// Names `EQU` gave to expressions, so far.
    constants: Vec<(String, Loose)>,
    /// Names `EQU` gave to whole lines, so far.
    blocks: Vec<String>,
    /// Counters of the `FOR` blocks around this line, and how often each repeats, if that is plain.
    counters: Vec<(String, Option<u32>)>,
    /// Names given by `EQU`s inside the current `FOR` that hold after it.
    later: Vec<Given>,
    /// Stems of names joined with a single counter, `stem&i`, and how far that counted.
    series: Vec<(String, u32, Loose)>,
    names: u32,
}

pub fn invent(random: &mut Random) -> (Rules, String) {
    let max_length = random.choose(&[100, 100, 100, 20, 200]);
    let rules = Rules {
        core_size: random.choose(&[8000, 8000, 800, 8192, 55_440, 997]),
        max_length,
        min_distance: max_length,
        max_processes: random.choose(&[8000, 64, 8]),
        max_turns: random.choose(&[80_000, 8000, 100_000]),
        fighters: random.choose(&[1, 2, 2, 3]),
        ..Rules::classic()
    };
    let mut labels: Vec<String> = Vec::new();
    for nth in 0..random.within(1, 5) {
        let stem = random.pick(&["lab", "Lab", "_l", "loop", "ptr_", "datum", "form", "end_"]);
        labels.push(format!("{stem}{nth}"));
    }
    let mut writer = Writer {
        random,
        text: String::new(),
        labels,
        placed: 0,
        constants: Vec::new(),
        blocks: Vec::new(),
        counters: Vec::new(),
        later: Vec::new(),
        series: Vec::new(),
        names: 0,
    };
    writer.write();
    (rules, writer.text)
}

impl Writer<'_> {
    fn write(&mut self) {
        if self.random.chance(30) {
            self.text += "this line comes before the warrior, and is ignored\n;name Wrong\n";
            self.text += ";redcode-94\n";
        }
        self.text += ";name Random\n;author pmars-check\n";
        let assertion = self.random.pick(&[
            "1",
            "CORESIZE>1 && MAXLENGTH",
            "(CORESIZE%2)==0||1",
            "!(1==2)",
            "2-1",
        ]);
        self.text += &format!(";assert {assertion}\n");
        let origin = self.random.within(0, 9);
        if origin < 3 {
            self.origin("org");
        }
        for _ in 0..self.random.within(2, 9) {
            match self.random.within(0, 19) {
                0..=2 => self.constant(),
                3 => self.block(),
                4..=6 => self.repeat(),
                7 => self.text += "\n",
                8 => self.text += "        ; a comment, with dat 1, 2 in it\n",
                9 if !self.blocks.is_empty() => {
                    let block = self
                        .random
                        .choose(&(0..self.blocks.len()).collect::<Vec<_>>());
                    self.text += &format!(" {}\n", self.blocks[block]);
                }
                _ => self.instruction(),
            }
        }
        while self.placed < self.labels.len() {
            self.instruction();
        }
        if origin == 3 {
            self.origin("ORG");
        }
        match self.random.within(0, 5) {
            0 => {}
            1 | 2 => self.origin("end"),
            _ => self.text += "END\nwhatever follows, it is ignored\n",
        }
    }

    fn origin(&mut self, word: &str) {
        let label = self.random.within(0, self.labels.len() as u32 - 1) as usize;
        let label = self.labels[label].clone();
        let value = match self.random.within(0, 4) {
            0 => "0".into(),
            1 => format!("{label}+1-1"),
            _ => label,
        };
        self.text += &format!("  {word} {value}\n");
    }

    fn name(&mut self, stem: &str) -> String {
        self.names += 1;
        format!("{stem}{}", char::from(b'A' + (self.names % 26) as u8))
            + &"x".repeat((self.names / 26) as usize)
    }

    fn constant(&mut self) {
        let name = self.name("con");
        let (value, loose) = self.expression(2);
        let word = self.random.pick(&["equ", "EQU", "Equ"]);
        self.text += &format!("{name} {word} {value}");
        self.text += self.random.pick(&["\n", " ; explained\n", "   \n"]);
        self.constants.push((name, loose));
    }

    fn block(&mut self) {
        let name = self.name("blk");
        for nth in 0..self.random.within(1, 3) {
            let line = self.statement();
            self.text += &format!(
                "{} equ {line}\n",
                if nth == 0 { name.as_str() } else { "   " }
            );
        }
        self.blocks.push(name);
    }

    fn repeat(&mut self) {
        // Counters get used again, so that text left over from an earlier loop finds another counter of its
        // name. Outside loops a single letter is a register, and any other name an error.
        let mut counter = self.random.pick(&["i", "j", "k", "I"]).to_string();
        if self.random.chance(50) || self.counters.iter().any(|(name, _)| *name == counter) {
            counter = self.name("idx");
        }
        let count = match self.random.within(0, 9) {
            0 => "0".to_string(),
            1 => "CORESIZE==8000".into(),
            2 => "CURLINE%3".into(),
            3 => "2-3".into(),
            4 if !self.constants.is_empty() => {
                let constant = self.random.within(0, self.constants.len() as u32 - 1) as usize;
                format!("({})%4", self.constants[constant].0)
            }
            5 if self.placed > 0 => format!("{}%3", self.labels[self.placed - 1]),
            6 if !self.counters.is_empty() => self.counters[0].0.clone(),
            _ => self.random.within(1, 4).to_string(),
        };
        if self.random.chance(15) {
            let label = self.name("top");
            self.text += &format!("{label}\n");
        }
        let word = self.random.pick(&["for", "FOR"]);
        if self.random.chance(15) {
            // Without a counter.
            self.text += &format!("        {word} {count}\n");
            for _ in 0..self.random.within(1, 2) {
                let line = self.statement();
                self.text += &format!("        {line}\n");
            }
        } else {
            self.text += &format!(
                "{counter}{} {word} {count}\n",
                self.random.pick(&["", "\n"])
            );
            self.counters.push((counter.clone(), count.parse().ok()));
            let given = (self.constants.len(), self.blocks.len());
            if self.random.chance(35) {
                self.define_in_loop();
            }
            let label = self.name("rep");
            let used = self.random.chance(50) && self.counters.len() == 1;
            for nth in 0..self.random.within(1, 3) {
                let line = self.statement();
                if used && nth == 0 {
                    self.text += &format!("{label}&{counter} {line}\n");
                    self.text +=
                        &format!("        mov {label}&{counter}, {label}&{counter}+{counter}\n");
                } else {
                    self.text += &format!("        {line}\n");
                }
            }
            if self.counters.len() < 3 && self.random.chance(25) {
                self.repeat();
            }
            self.constants.truncate(given.0);
            self.blocks.truncate(given.1);
            self.counters.pop();
            if self.counters.is_empty() {
                for given in std::mem::take(&mut self.later) {
                    match given {
                        Given::Constant(name, loose) => self.constants.push((name, loose)),
                        Given::Block(name) => self.blocks.push(name),
                    }
                }
            }
        }
        self.text += self
            .random
            .pick(&["rof\n", "        ROF\n", " rof ; done\n"]);
    }

    /// An `EQU` inside a `FOR`, with the counters of all loops joined to its name so that no two repetitions
    /// define the same one. Or it uses such names of an earlier loop.
    fn define_in_loop(&mut self) {
        let (counter, count) = self.counters.last().expect("this is in a loop").clone();
        if self.random.chance(40)
            && let Some((stem, _, loose)) = self
                .series
                .iter()
                .find(|(_, reach, _)| count.is_some_and(|count| count <= *reach))
        {
            self.constants.push((format!("{stem}&{counter}"), *loose));
            return;
        }
        let stem = self.name("set");
        let joined: String = self
            .counters
            .iter()
            .map(|(name, _)| format!("&{name}"))
            .collect();
        let name = format!("{stem}{joined}");
        // What the names are after the loops, if it is plain how often those repeat.
        let mut names = vec![stem.clone()];
        for (_, count) in &self.counters {
            let count = count.unwrap_or(0);
            names = names
                .iter()
                .flat_map(|name| (1..=count).map(move |nth| format!("{name}{nth:02}")))
                .collect();
        }
        if self.random.chance(25) {
            for nth in 0..self.random.within(1, 2) {
                let line = self.statement();
                self.text += &format!("{} equ {line}\n", if nth == 0 { &name } else { "   " });
            }
            self.text += &format!("        {name}\n");
            self.blocks.push(name);
            self.later.extend(names.into_iter().map(Given::Block));
            return;
        }
        let (mut value, mut loose) = self.expression(2);
        if self.random.chance(60) {
            let other = self.random.within(0, self.counters.len() as u32 - 1) as usize;
            value = format!("{}*10+({value})", self.counters[other].0);
            loose = Loose::Arithmetic;
        }
        self.text += &format!("{name} equ {value}\n");
        self.text += &format!("        dat {name}, {counter}\n");
        if self.counters.len() == 1 && !names.is_empty() {
            self.series.push((stem, names.len() as u32, loose));
        }
        self.constants.push((name, loose));
        let constants = names.into_iter().map(|name| Given::Constant(name, loose));
        self.later.extend(constants);
    }

    fn instruction(&mut self) {
        let mut label = String::new();
        if self.placed < self.labels.len() && self.random.chance(60) {
            label = self.labels[self.placed].clone();
            self.placed += 1;
            label += self.random.pick(&["", "", "", ":", "\n", ":\n"]);
        }
        let line = self.statement();
        let comment = self.random.pick(&["", "", " ; note", ";,#"]);
        self.text += &format!("{label} {line}{comment}\n");
    }

    fn statement(&mut self) -> String {
        let ops: Vec<Op> = Op::ALL
            .iter()
            .copied()
            .filter(|op| !op.is_extension())
            .collect();
        let op = self.random.choose(&ops);
        let mut line = op.text().to_string();
        if op == Op::Seq && self.random.chance(50) {
            line = "CMP".into();
        }
        if self.random.chance(50) {
            line += &format!(".{}", self.random.choose(Modifier::ALL));
        }
        if self.random.chance(60) {
            line = line.to_lowercase();
        }
        let alone = match op {
            Op::Dat | Op::Jmp | Op::Spl | Op::Nop => 30,
            _ => 1,
        };
        let first = self.operand();
        if self.random.chance(alone) {
            return format!("{line} {first}");
        }
        let comma = self.random.pick(&[",", ", ", " , ", ",\t"]);
        let second = self.operand();
        format!("{line} {first}{comma}{second}")
    }

    fn operand(&mut self) -> String {
        let mode = if self.random.chance(25) {
            ""
        } else {
            self.random.choose(Mode::ALL).text()
        };
        let space = self.random.pick(&["", "", " "]);
        // Without a mode, a leading `*`, `<` or `>` never occurs, since expressions start with a term.
        format!("{mode}{space}{}", self.expression(3).0)
    }

    /// Where operators bind ever tighter and then looser again, as in `1 < 2 + 3 * 4 < 5`, pMARS goes
    /// wrong or gives up. No published warrior does that, so parentheses keep expressions out of it.
    fn expression(&mut self, depth: u32) -> (String, Loose) {
        if depth == 0 || self.random.chance(40) {
            return self.term();
        }
        match self.random.within(0, 11) {
            0 | 1 => (format!("({})", self.expression(depth - 1).0), Loose::No),
            2 => {
                let signs = self
                    .random
                    .pick(&["-", "+", "!", "--", "-+", "!!", "-!", "- -", "!-", "+ +"]);
                let (text, loose) = self.expression(depth - 1);
                (format!("{signs}{text}"), loose)
            }
            3 if self.random.chance(25) => {
                let register = self.random.pick(&["c", "g", "x", "z", "a", "b", "X"]);
                (
                    format!("({register}={})", self.expression(depth - 1).0),
                    Loose::No,
                )
            }
            // Any two operators next to each other.
            4 | 5 => {
                let mut text = self.random.within(0, 9).to_string();
                for _ in 0..2 {
                    let operators = if self.random.chance(50) {
                        ARITHMETIC
                    } else {
                        LOGIC
                    };
                    let operator = self.random.pick(operators);
                    text += &format!("{operator}{}", self.random.within(1, 9));
                }
                (text, Loose::Logic)
            }
            6..=8 => self.join(LOGIC, Loose::No, Loose::Logic, depth),
            _ => self.join(ARITHMETIC, Loose::Arithmetic, Loose::Arithmetic, depth),
        }
    }

    /// Joins two expressions, each in parentheses if looser than `most`.
    fn join(
        &mut self,
        operators: &[&'static str],
        most: Loose,
        result: Loose,
        depth: u32,
    ) -> (String, Loose) {
        let operator = self.random.pick(operators);
        let mut side = |random_divisor: bool| {
            if random_divisor && self.random.chance(95) {
                return self.random.within(1, 20).to_string();
            }
            let (text, loose) = self.expression(depth - 1);
            if loose > most {
                format!("({text})")
            } else {
                text
            }
        };
        let left = side(false);
        let right = side(["/", "%"].contains(&operator));
        let space = self.random.pick(&["", "", " "]);
        (format!("{left}{space}{operator}{space}{right}"), result)
    }

    fn term(&mut self) -> (String, Loose) {
        let text = match self.random.within(0, 19) {
            0..=3 => {
                let label = self.random.within(0, self.labels.len() as u32 - 1) as usize;
                self.labels[label].clone()
            }
            4..=6 if !self.constants.is_empty() => {
                let constant = self.random.within(0, self.constants.len() as u32 - 1) as usize;
                return self.constants[constant].clone();
            }
            7 | 8 => self.random.pick(PREDEFINED).into(),
            9 | 10 if !self.counters.is_empty() => {
                let counter = self.random.within(0, self.counters.len() as u32 - 1) as usize;
                self.counters[counter].0.clone()
            }
            11 if self.random.chance(30) => self
                .random
                .pick(&["c", "g", "x", "z", "a", "b", "X"])
                .into(),
            12 => self.random.within(0, 200_000).to_string(),
            _ => self.random.within(0, 12).to_string(),
        };
        (text, Loose::No)
    }
}
