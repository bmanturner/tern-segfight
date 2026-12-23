//! Turns Redcode source into a warrior.
//!
//! The first pass goes through the lines in order: it collects labels and `EQU` texts and unrolls
//! `FOR` blocks. The second works out the operands, which may name labels from anywhere.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::expr::{self, Names, Parser, Token, name_length, tokens};
use crate::instr::{Instr, Mode, Modifier, Op};
use crate::rules::Rules;

/// The longest source accepted, in bytes.
pub const MAX_SOURCE: usize = 64 * 1024;

// Strangers' source runs through here on the server, so nothing may grow without end.
const MAX_LINES: usize = 100_000;
const MAX_TOKENS: usize = 1_000_000;
/// Tokens in one operand or condition.
const MAX_EXPRESSION: usize = 20_000;
const MAX_NESTED_EQU: u32 = 32;
const MAX_PROBLEMS: usize = 20;

/// A warrior ready to fight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warrior {
    pub name: String,
    pub author: String,
    /// The `;strategy` lines.
    pub strategy: String,
    pub code: Vec<Instr>,
    /// Which instruction runs first.
    pub start: u32,
}

/// Why a source does not assemble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Counted from 1; 0 for the warrior as a whole.
    pub line: u32,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "line {}: ", self.line)?;
        }
        f.write_str(&self.message)
    }
}

/// Assembles `source` for a match under `rules`.
pub fn assemble(source: &str, rules: &Rules) -> Result<Warrior, Vec<Problem>> {
    if source.len() > MAX_SOURCE {
        return Err(vec![Problem {
            line: 0,
            message: format!("the source is over {} KB", MAX_SOURCE / 1024),
        }]);
    }
    let mut assembler = Assembler::new(rules);
    assembler.read(source);
    assembler.first_pass();
    assembler.second_pass()
}

#[derive(Clone)]
struct Line {
    number: u32,
    text: String,
}

struct Statement {
    line: u32,
    op: Op,
    modifier: Option<Modifier>,
    operands: String,
}

struct Assembler<'r> {
    rules: &'r Rules,
    name: String,
    author: String,
    strategy: String,
    asserts: Vec<Line>,
    /// Lines the first pass has yet to read.
    queue: VecDeque<Line>,
    /// Lines ever put in the queue.
    lines: usize,
    /// Tokens ever produced by replacing `EQU` names.
    expanded: usize,
    equs: HashMap<String, Vec<String>>,
    /// The names the last statement defined, if it was an `EQU` that the next line may continue.
    open_equ: Vec<String>,
    labels: HashMap<String, u32>,
    /// Labels waiting for the statement they belong to.
    pending: Vec<String>,
    registers: [i64; 26],
    statements: Vec<Statement>,
    /// What stands after `ORG` and `END`.
    org: Option<Line>,
    end: Option<Line>,
    problems: Vec<Problem>,
}

/// The names an expression at instruction `here` can see.
struct Scope<'a> {
    rules: &'a Rules,
    labels: &'a HashMap<String, u32>,
    registers: &'a mut [i64; 26],
    here: u32,
}

impl Names for Scope<'_> {
    fn value(&self, name: &str) -> Result<i64, String> {
        let rules = self.rules;
        Ok(match name {
            "CORESIZE" | "READLIMIT" | "WRITELIMIT" => rules.core_size.into(),
            "MAXPROCESSES" => rules.max_processes.into(),
            "MAXCYCLES" => rules.max_turns.into(),
            "MAXLENGTH" => rules.max_length.into(),
            "MINDISTANCE" => rules.min_distance.into(),
            "PSPACESIZE" => (rules.core_size / 16).into(),
            "WARRIORS" => rules.fighters.into(),
            "ROUNDS" => 1,
            "VERSION" => 96,
            "CURLINE" => self.here.into(),
            _ => {
                if let Some(&address) = self.labels.get(name) {
                    return Ok(i64::from(address) - i64::from(self.here));
                }
                return register(name)
                    .map(|i| self.registers[i])
                    .ok_or_else(|| format!("nothing is called '{name}'"));
            }
        })
    }

    fn assign(&mut self, name: &str, value: i64) -> Result<(), String> {
        let register = register(name)
            .ok_or_else(|| format!("only the names a to z can be assigned to, not '{name}'"))?;
        self.registers[register] = value;
        Ok(())
    }
}

/// Single letters nobody defined are variables, in either case, and 0 until assigned.
fn register(name: &str) -> Option<usize> {
    match name.as_bytes() {
        [letter] if letter.is_ascii_alphabetic() => {
            Some(usize::from(letter.to_ascii_lowercase() - b'a'))
        }
        _ => None,
    }
}

impl<'r> Assembler<'r> {
    fn new(rules: &'r Rules) -> Assembler<'r> {
        Assembler {
            rules,
            name: String::new(),
            author: String::new(),
            strategy: String::new(),
            asserts: Vec::new(),
            queue: VecDeque::new(),
            lines: 0,
            expanded: 0,
            equs: HashMap::new(),
            open_equ: Vec::new(),
            labels: HashMap::new(),
            pending: Vec::new(),
            registers: [0; 26],
            statements: Vec::new(),
            org: None,
            end: None,
            problems: Vec::new(),
        }
    }

    fn problem(&mut self, line: u32, message: impl Into<String>) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem {
                line,
                message: message.into(),
            });
        }
    }

    /// Splits the source into lines and picks up what its comments say.
    fn read(&mut self, source: &str) {
        let mut begun = false;
        for (i, text) in source.lines().enumerate() {
            let number = i as u32 + 1;
            let Some(at) = text.find(';') else {
                self.queue.push_back(Line {
                    number,
                    text: text.to_owned(),
                });
                continue;
            };
            let comment = &text[at + 1..];
            let word = &comment[..name_length(comment)];
            let said = comment[word.len()..].trim();
            if at == 0 && word.eq_ignore_ascii_case("redcode") {
                // Mail headers and the like may come before the first one; a second ends the warrior.
                if begun {
                    break;
                }
                begun = true;
                self.queue.clear();
                continue;
            }
            self.queue.push_back(Line {
                number,
                text: text[..at].to_owned(),
            });
            match word.to_ascii_lowercase().as_str() {
                "name" => self.name = said.to_owned(),
                "author" => self.author = said.to_owned(),
                "strategy" => {
                    if !self.strategy.is_empty() {
                        self.strategy.push('\n');
                    }
                    self.strategy.push_str(said);
                }
                // Stays among the lines, so that one inside `FOR 0` does not count.
                "assert" => self.queue.push_back(Line {
                    number,
                    text: format!(";{}", said.split(';').next().unwrap_or("")),
                }),
                _ => {}
            }
        }
        self.lines = self.queue.len();
    }

    fn first_pass(&mut self) {
        while let Some(line) = self.queue.pop_front() {
            match self.statement(&line) {
                Ok(true) => {}
                Ok(false) => break,
                Err(message) => {
                    self.pending.clear();
                    self.problem(line.number, message);
                }
            }
            if self.lines > MAX_LINES {
                self.problem(line.number, "FOR and EQU make this source far too long");
                break;
            }
        }
        let end = self.statements.len() as u32;
        self.place_labels(0, end);
    }

    /// Reads one line. Answers whether the source goes on after it.
    fn statement(&mut self, line: &Line) -> Result<bool, String> {
        if let Some(assert) = line.text.strip_prefix(';') {
            self.asserts.push(Line {
                number: line.number,
                text: assert.to_owned(),
            });
            return Ok(true);
        }
        // Old files may end in Ctrl-Z or a zero byte.
        let mut rest = line
            .text
            .trim_matches(|c: char| c.is_whitespace() || c.is_control());
        while !rest.is_empty() {
            let (word, after) = rest.split_at(name_length(rest));
            if word.is_empty() {
                let c = rest.chars().next().unwrap_or(' ');
                return Err(format!("expected a label or an instruction, not '{c}'"));
            }
            let after = after.trim_start();
            let keyword = word.to_ascii_uppercase();
            if keyword != "EQU" {
                self.open_equ.clear();
            }
            match keyword.as_str() {
                "EQU" => {
                    self.equ(after)?;
                    return Ok(true);
                }
                "ORG" | "END" => {
                    let goes_on = keyword == "ORG";
                    if !after.is_empty() {
                        let start = Line {
                            number: line.number,
                            text: after.to_owned(),
                        };
                        *(if goes_on {
                            &mut self.org
                        } else {
                            &mut self.end
                        }) = Some(start);
                    }
                    return Ok(goes_on);
                }
                "FOR" => {
                    self.repeat(line.number, after)?;
                    return Ok(true);
                }
                "ROF" => return Err("ROF without a FOR".into()),
                "PIN" | "LDP" | "STP" => {
                    return Err(format!(
                        "{keyword} needs P-space, which Segfight does not have"
                    ));
                }
                _ => {}
            }
            let op = if keyword == "CMP" {
                Some(Op::Seq)
            } else {
                Op::parse(word)
            };
            if let Some(op) = op.filter(|op| {
                // Older warriors use our invented names as labels.
                !op.is_extension()
                    || self.rules.extensions
                    || !(after.is_empty() || after.starts_with(':') || name_length(after) > 0)
            }) {
                self.instruction(line.number, op, after)?;
                return Ok(true);
            }
            if let Some(texts) = self.equs.get(word) {
                if after[..name_length(after)].eq_ignore_ascii_case("EQU") {
                    return Err(format!("'{word}' is already defined"));
                }
                let mut lines: Vec<Line> = texts
                    .iter()
                    .map(|text| Line {
                        number: line.number,
                        text: text.clone(),
                    })
                    .collect();
                if let Some(last) = lines.last_mut() {
                    last.text.push(' ');
                    last.text.push_str(after);
                }
                self.requeue(lines);
                return Ok(true);
            }
            self.pending.push(word.to_owned());
            rest = after.strip_prefix(':').unwrap_or(after).trim_start();
        }
        Ok(true)
    }

    /// Puts lines in front of the ones still to be read.
    fn requeue(&mut self, lines: Vec<Line>) {
        self.lines += lines.len();
        for line in lines.into_iter().rev() {
            self.queue.push_front(line);
        }
    }

    fn equ(&mut self, text: &str) -> Result<(), String> {
        if self.pending.is_empty() {
            if self.open_equ.is_empty() {
                return Err("EQU needs a name before it".into());
            }
            for name in &self.open_equ {
                if let Some(texts) = self.equs.get_mut(name) {
                    texts.push(text.to_owned());
                }
            }
            return Ok(());
        }
        let names = std::mem::take(&mut self.pending);
        for name in &names {
            if self.equs.contains_key(name) || self.labels.contains_key(name) {
                return Err(format!("'{name}' is already defined"));
            }
            self.equs.insert(name.clone(), vec![text.to_owned()]);
        }
        self.open_equ = names;
        Ok(())
    }

    /// Unrolls a `FOR` block.
    fn repeat(&mut self, line: u32, count: &str) -> Result<(), String> {
        let index = self.pending.pop();
        let here = self.statements.len() as u32;
        self.place_labels(line, here);
        let count = self.evaluate(count, here);
        let mut body = Vec::new();
        let mut depth = 1;
        loop {
            let Some(next) = self.queue.pop_front() else {
                return Err("this FOR has no ROF".into());
            };
            match block_word(&next.text) {
                Some(Block::For) => depth += 1,
                Some(Block::Rof) => depth -= 1,
                None => {}
            }
            if depth == 0 {
                break;
            }
            body.push(next);
        }
        let count = usize::try_from(count?.max(0)).unwrap_or(usize::MAX);
        if count.saturating_mul(body.len()) > MAX_LINES {
            self.problem(line, format!("FOR {count} makes this source far too long"));
            return Ok(());
        }
        let inside = index
            .as_ref()
            .map_or_else(HashSet::new, |index| self.equs_with(index));
        let mut lines = Vec::with_capacity(count * body.len());
        for i in 1..=count {
            let number = format!("{i:02}");
            for line in &body {
                let Some(index) = &index else {
                    lines.push(line.clone());
                    continue;
                };
                let mut text = String::with_capacity(line.text.len());
                self.substitute(&line.text, index, &number, &inside, 0, &mut text)?;
                // An EQU of several lines becomes several lines here.
                lines.extend(text.split('\n').map(|text| Line {
                    number: line.number,
                    text: text.to_owned(),
                }));
            }
        }
        self.requeue(lines);
        Ok(())
    }

    /// The `EQU` names whose text mentions `index`, directly or through others.
    fn equs_with(&self, index: &str) -> HashSet<String> {
        let mut found = HashSet::new();
        loop {
            let before = found.len();
            for (name, texts) in &self.equs {
                if !found.contains(name)
                    && texts
                        .iter()
                        .any(|text| words(text).any(|word| word == index || found.contains(word)))
                {
                    found.insert(name.clone());
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    /// Replaces the name `index`, and `&index` at the end of a longer name, by `number`, and does so
    /// in the `EQU` texts `inside` as well. Leaves what follows a dot alone: in `mov.i i, i` the
    /// first is a modifier.
    fn substitute(
        &mut self,
        text: &str,
        index: &str,
        number: &str,
        inside: &HashSet<String>,
        depth: u32,
        out: &mut String,
    ) -> Result<(), String> {
        self.expanded += 1;
        if depth > MAX_NESTED_EQU {
            return Err("an EQU here is defined by itself".into());
        }
        if self.expanded > MAX_TOKENS || out.len() > MAX_SOURCE {
            return Err("EQU makes this source far too long".into());
        }
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            if rest.starts_with("&&") {
                out.push_str("&&");
                rest = &rest[2..];
            } else if c == '&' && &rest[1..1 + name_length(&rest[1..])] == index {
                out.push_str(number);
                rest = &rest[1 + index.len()..];
            } else if expr::is_name_part(c) {
                let length = rest.find(|c| !expr::is_name_part(c)).unwrap_or(rest.len());
                let word = &rest[..length];
                rest = &rest[length..];
                if out.ends_with('.') {
                    out.push_str(word);
                } else if word == index {
                    out.push_str(number);
                } else if inside.contains(word) {
                    let text = self.equs[word].join("\n");
                    self.substitute(&text, index, number, inside, depth + 1, out)?;
                } else {
                    out.push_str(word);
                }
            } else {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        Ok(())
    }

    fn instruction(&mut self, line: u32, op: Op, rest: &str) -> Result<(), String> {
        let address = self.statements.len() as u32;
        self.place_labels(line, address);
        let (modifier, operands) = match rest.strip_prefix('.') {
            Some(rest) => {
                let rest = rest.trim_start();
                let (word, operands) = rest.split_at(name_length(rest));
                let modifier = Modifier::parse(word)
                    .ok_or_else(|| format!("there is no modifier '.{word}'"))?;
                (Some(modifier), operands)
            }
            None => (None, rest),
        };
        // Keep an instruction the rules refuse, so that the addresses after it stay right.
        if let Some(refusal) = self.rules.refuses(op) {
            self.problem(line, refusal);
        }
        self.statements.push(Statement {
            line,
            op,
            modifier,
            operands: operands.to_owned(),
        });
        Ok(())
    }

    fn place_labels(&mut self, line: u32, address: u32) {
        for label in std::mem::take(&mut self.pending) {
            // pMARS warns here and drops the whole line, instruction and all. Nobody means that.
            if self.equs.contains_key(&label) || self.labels.contains_key(&label) {
                self.problem(line, format!("'{label}' is already defined"));
            } else {
                self.labels.insert(label, address);
            }
        }
    }

    /// The tokens of `text` with every `EQU` name replaced.
    fn expand(&mut self, text: &str, depth: u32, out: &mut Vec<Token>) -> Result<(), String> {
        for token in tokens(text)? {
            self.expanded += 1;
            if self.expanded > MAX_TOKENS || out.len() > MAX_EXPRESSION {
                return Err("EQU makes this source far too long".into());
            }
            let Token::Name(name) = &token else {
                out.push(token);
                continue;
            };
            match self.equs.get(name).map(Vec::as_slice) {
                None => out.push(token),
                Some([text]) => {
                    if depth >= MAX_NESTED_EQU {
                        return Err(format!("'{name}' is defined by itself"));
                    }
                    let text = text.clone();
                    self.expand(&text, depth + 1, out)?;
                }
                Some(_) => {
                    return Err(format!("'{name}' stands for several lines, not a value"));
                }
            }
        }
        Ok(())
    }

    fn evaluate(&mut self, text: &str, here: u32) -> Result<i64, String> {
        let mut tokens = Vec::new();
        self.expand(text, 0, &mut tokens)?;
        let mut parser = Parser::new(&tokens, self.scope(here));
        let value = parser.expression()?;
        parser.finish()?;
        Ok(value)
    }

    fn scope(&mut self, here: u32) -> Scope<'_> {
        Scope {
            rules: self.rules,
            labels: &self.labels,
            registers: &mut self.registers,
            here,
        }
    }

    fn second_pass(mut self) -> Result<Warrior, Vec<Problem>> {
        for assert in std::mem::take(&mut self.asserts) {
            match self.evaluate(&assert.text, 0) {
                Ok(0) => self.problem(
                    assert.number,
                    format!(
                        "made for other rules: ;assert {} does not hold",
                        assert.text.trim()
                    ),
                ),
                Ok(_) => {}
                Err(message) => self.problem(assert.number, message),
            }
        }

        let statements = std::mem::take(&mut self.statements);
        let mut code = Vec::with_capacity(statements.len().min(self.rules.max_length as usize));
        if statements.is_empty() {
            self.problem(0, "there are no instructions");
        } else if statements.len() > self.rules.max_length as usize {
            self.problem(
                0,
                format!(
                    "{} instructions; these rules allow {}",
                    statements.len(),
                    self.rules.max_length
                ),
            );
        } else {
            for (here, statement) in statements.iter().enumerate() {
                match self.assemble_one(statement, here as u32) {
                    Ok(instr) => code.push(instr),
                    Err(message) => self.problem(statement.line, message),
                }
            }
        }

        // As in pMARS, what follows END counts only if ORG gives 0 or is missing.
        let mut start = 0;
        for line in [self.end.take(), self.org.take()].into_iter().flatten() {
            match self.evaluate(&line.text, 0) {
                Ok(0) => {}
                Ok(value) if (0..statements.len() as i64).contains(&value) => start = value as u32,
                Ok(value) => self.problem(
                    line.number,
                    format!("the warrior would start at {value}, outside its own code"),
                ),
                Err(message) => self.problem(line.number, message),
            }
        }

        if !self.problems.is_empty() {
            self.problems.sort_by_key(|problem| problem.line);
            return Err(self.problems);
        }
        Ok(Warrior {
            name: self.name,
            author: self.author,
            strategy: self.strategy,
            code,
            start,
        })
    }

    fn assemble_one(&mut self, statement: &Statement, here: u32) -> Result<Instr, String> {
        const NONE: (Mode, u16) = (Mode::Direct, 0);
        const NOTHING: (Mode, u16) = (Mode::Immediate, 0);
        let op = statement.op;
        let core_size = self.rules.core_size;
        let mut tokens = Vec::new();
        self.expand(&statement.operands, 0, &mut tokens)?;
        let mut parser = Parser::new(&tokens, self.scope(here));
        let (a, b) = if tokens.is_empty() {
            if op != Op::Nop {
                return Err(format!("{op} needs an operand"));
            }
            (NONE, NONE)
        } else {
            let first = operand(&mut parser, core_size)?;
            if parser.take(&[","]).is_some() {
                (first, operand(&mut parser, core_size)?)
            } else if !parser.is_done() {
                parser.finish()?;
                (first, NONE)
            } else {
                match op {
                    // A lone operand of DAT is its B.
                    Op::Dat => (NOTHING, first),
                    Op::Jmp | Op::Spl | Op::Nop | Op::Grd => (first, NONE),
                    _ => return Err(format!("{op} needs two operands")),
                }
            }
        };
        parser.finish()?;
        Ok(Instr {
            op,
            modifier: statement
                .modifier
                .unwrap_or_else(|| op.default_modifier(a.0, b.0)),
            a_mode: a.0,
            b_mode: b.0,
            a: a.1,
            b: b.1,
        })
    }
}

/// Reads an addressing mode and a value.
fn operand(parser: &mut Parser<'_, Scope<'_>>, core_size: u32) -> Result<(Mode, u16), String> {
    let mode = parser
        .take(&["#", "$", "@", "<", ">", "*", "{", "}"])
        .and_then(Mode::parse)
        .unwrap_or(Mode::Direct);
    let value = parser.expression()?;
    Ok((mode, value.rem_euclid(i64::from(core_size)) as u16))
}

enum Block {
    For,
    Rof,
}

/// Whether a line opens or closes a `FOR` block, after any labels.
fn block_word(text: &str) -> Option<Block> {
    let mut rest = text.trim_start();
    loop {
        let length = rest
            .find(|c| !(expr::is_name_part(c) || c == '&'))
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(length);
        if !word.starts_with(expr::is_name_start)
            || Op::parse(word).is_some_and(|op| !op.is_extension())
        {
            return None;
        }
        match word.to_ascii_uppercase().as_str() {
            "FOR" => return Some(Block::For),
            "ROF" => return Some(Block::Rof),
            "EQU" | "CMP" | "ORG" | "END" => return None,
            _ => {}
        }
        let after = after.trim_start();
        rest = after.strip_prefix(':').unwrap_or(after).trim_start();
    }
}

/// The names and numbers in `text`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c| !expr::is_name_part(c))
        .filter(|word| !word.is_empty())
}
