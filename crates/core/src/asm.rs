//! Turns Redcode source into a warrior.
//!
//! The first pass goes through the lines in order: it collects labels and `EQU` texts and unrolls
//! `FOR` blocks. The second works out the operands, which may name labels from anywhere.

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::expr::{self, Names, Parser, Token, name_length, tokens};
use crate::instr::{Instr, Mode, Modifier, Op};
use crate::rules::Rules;

/// The longest source accepted, in bytes.
pub const MAX_SOURCE: usize = 64 * 1024;

// Strangers' source runs through here on the server, so nothing may grow without end.
const MAX_LINES: usize = 100_000;
/// Bytes of text that `FOR` and `EQU` may repeat, all together.
const MAX_WORK: usize = 16 << 20;
/// Tokens in one operand or condition.
const MAX_EXPRESSION: usize = 20_000;
const MAX_NESTED_EQU: u32 = 32;
/// `FOR` blocks with a counter inside each other. Every name used in them is looked for in all.
const MAX_NESTED_FOR: u32 = 32;
/// What an entry in a list costs besides its text: the text can be empty or shared.
const ENTRY: usize = 48;
/// Characters of a message; it may quote the source.
const MAX_MESSAGE: usize = 200;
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
    text: Rc<str>,
    loops: Loops,
}

/// The `FOR` blocks with a counter that a line stands in, innermost first.
type Loops = Option<Rc<Loop>>;

struct Loop {
    counter: Rc<str>,
    /// As it is joined to names: 01, 02, and so on.
    number: String,
    outer: Loops,
    depth: u32,
}

/// What `name` counts, if it is the counter of one of `loops`.
fn counted<'l>(loops: &'l Loops, name: &str) -> Option<&'l str> {
    let mut next = loops.as_ref();
    while let Some(this) = next {
        if *this.counter == *name {
            return Some(&this.number);
        }
        next = this.outer.as_ref();
    }
    None
}

struct Statement {
    line: u32,
    op: Op,
    modifier: Option<Modifier>,
    operands: Rc<str>,
    loops: Loops,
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
    /// What is left of [`MAX_WORK`]. Once it is gone, the source is given up.
    work_left: usize,
    given_up: bool,
    equs: HashMap<String, Vec<Rc<str>>>,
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
        if let Some(value) = constant(name, self.rules, self.here) {
            return Ok(value);
        }
        if let Some(&address) = self.labels.get(name) {
            return Ok(i64::from(address) - i64::from(self.here));
        }
        register(name)
            .map(|i| self.registers[i])
            .ok_or_else(|| format!("nothing is called '{name}'"))
    }

    fn assign(&mut self, name: &str, value: i64) -> Result<(), String> {
        let register = register(name)
            .ok_or_else(|| format!("only the names a to z can be assigned to, not '{name}'"))?;
        self.registers[register] = value;
        Ok(())
    }
}

/// The names every warrior can use.
fn constant(name: &str, rules: &Rules, here: u32) -> Option<i64> {
    Some(match name {
        "CORESIZE" | "READLIMIT" | "WRITELIMIT" => rules.core_size.into(),
        "MAXPROCESSES" => rules.max_processes.into(),
        "MAXCYCLES" => rules.max_turns.into(),
        "MAXLENGTH" => rules.max_length.into(),
        "MINDISTANCE" => rules.min_distance.into(),
        "PSPACESIZE" => (rules.core_size / 16).into(),
        "WARRIORS" => rules.fighters.into(),
        "ROUNDS" => 1,
        "VERSION" => 96,
        "CURLINE" => here.into(),
        _ => return None,
    })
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
            work_left: MAX_WORK,
            given_up: false,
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

    /// Pays for copying or searching `bytes` of text.
    fn charge(&mut self, bytes: usize) -> Result<(), String> {
        match self.work_left.checked_sub(bytes) {
            Some(left) => {
                self.work_left = left;
                Ok(())
            }
            None => Err(self.too_long()),
        }
    }

    fn too_long(&mut self) -> String {
        self.given_up = true;
        "FOR and EQU make this source far too long".into()
    }

    fn problem(&mut self, line: u32, message: impl Into<String>) {
        if self.problems.len() < MAX_PROBLEMS {
            let mut message = message.into();
            if let Some((end, _)) = message.char_indices().nth(MAX_MESSAGE) {
                message.truncate(end);
                message.push('…');
            }
            self.problems.push(Problem { line, message });
        }
    }

    /// Splits the source into lines and picks up what its comments say.
    fn read(&mut self, source: &str) {
        let mut begun = false;
        for (i, text) in source.lines().enumerate() {
            let number = i as u32 + 1;
            let line = |text: &str| Line {
                number,
                text: text.into(),
                loops: None,
            };
            let Some(at) = text.find(';') else {
                self.queue.push_back(line(text));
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
            self.queue.push_back(line(&text[..at]));
            // After an instruction they are ordinary comments.
            if !text[..at].trim().is_empty() {
                continue;
            }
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
                "assert" => {
                    let condition = said.split(';').next().unwrap_or("");
                    self.queue.push_back(line(&format!(";{condition}")));
                }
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
            if self.given_up {
                break;
            }
        }
        let end = self.statements.len() as u32;
        self.place_labels(0, end);
    }

    /// Reads one line. Answers whether the source goes on after it.
    fn statement(&mut self, line: &Line) -> Result<bool, String> {
        let part = |text: &str| Line {
            text: text.into(),
            ..line.clone()
        };
        if let Some(assert) = line.text.strip_prefix(';') {
            self.asserts.push(part(assert));
            return Ok(true);
        }
        // Old files may end in Ctrl-Z or a zero byte.
        let mut rest = line
            .text
            .trim_matches(|c: char| c.is_whitespace() || c.is_control());
        while !rest.is_empty() {
            let (word, after) = joined_name(rest, &line.loops)?;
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
                        *(if goes_on {
                            &mut self.org
                        } else {
                            &mut self.end
                        }) = Some(part(after));
                    }
                    return Ok(goes_on);
                }
                "FOR" => {
                    self.repeat(line, after)?;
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
                Op::parse(&word)
            };
            if let Some(op) = op.filter(|op| {
                // Older warriors use our invented names as labels.
                !op.is_extension()
                    || self.rules.extensions
                    || !(after.is_empty() || after.starts_with(':') || name_length(after) > 0)
            }) {
                self.instruction(line, op, after)?;
                return Ok(true);
            }
            if let Some(texts) = self.equs.get(word.as_ref()) {
                if after[..name_length(after)].eq_ignore_ascii_case("EQU") {
                    return Err(format!("'{word}' is already defined"));
                }
                // What follows the name belongs to the last line of its text.
                let mut lines: Vec<Line> = texts
                    .iter()
                    .map(|text| Line {
                        text: text.clone(),
                        ..line.clone()
                    })
                    .collect();
                let mut bytes: usize = texts.iter().map(|text| text.len()).sum();
                if let Some(last) = lines.last_mut()
                    && !after.is_empty()
                {
                    bytes += after.len();
                    self.charge(bytes)?;
                    last.text = format!("{} {after}", last.text).into();
                } else {
                    self.charge(bytes)?;
                }
                self.requeue(lines)?;
                return Ok(true);
            }
            self.charge(word.len() + ENTRY)?;
            self.pending.push(word.into_owned());
            rest = after.strip_prefix(':').unwrap_or(after).trim_start();
        }
        Ok(true)
    }

    /// Puts lines in front of the ones still to be read.
    fn requeue(&mut self, lines: Vec<Line>) -> Result<(), String> {
        self.lines += lines.len();
        if self.lines > MAX_LINES {
            return Err(self.too_long());
        }
        for line in lines.into_iter().rev() {
            self.queue.push_front(line);
        }
        Ok(())
    }

    fn equ(&mut self, text: &str) -> Result<(), String> {
        // A line that goes on an EQU looks every one of its names up again.
        let names = self.pending.iter().chain(&self.open_equ);
        let bytes: usize = names.map(|name| name.len() + ENTRY).sum();
        self.charge(text.len() + bytes)?;
        let text: Rc<str> = text.into();
        if self.pending.is_empty() {
            if self.open_equ.is_empty() {
                return Err("EQU needs a name before it".into());
            }
            for name in &self.open_equ {
                if let Some(texts) = self.equs.get_mut(name) {
                    texts.push(text.clone());
                }
            }
            return Ok(());
        }
        let names = std::mem::take(&mut self.pending);
        for name in &names {
            self.check_new(name)?;
            self.equs.insert(name.clone(), vec![text.clone()]);
        }
        self.open_equ = names;
        Ok(())
    }

    /// Unrolls a `FOR` block.
    fn repeat(&mut self, line: &Line, count: &str) -> Result<(), String> {
        let counter: Option<Rc<str>> = self.pending.pop().map(Into::into);
        let here = self.statements.len() as u32;
        self.place_labels(line.number, here);
        let count = self.evaluate(count, &line.loops, here);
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
        if count == 0 || body.is_empty() {
            return Ok(());
        }
        let depth = 1 + line.loops.as_ref().map_or(0, |outer| outer.depth);
        if counter.is_some() && depth > MAX_NESTED_FOR {
            self.given_up = true;
            return Err("too many FOR blocks inside each other".into());
        }
        let bytes: usize = body.iter().map(|line| line.text.len() + ENTRY).sum();
        self.charge((bytes + ENTRY).saturating_mul(count))?;
        if count.saturating_mul(body.len()) > MAX_LINES {
            return Err(self.too_long());
        }
        let mut lines = Vec::with_capacity(count * body.len());
        for i in 1..=count {
            // Every line of the body stood in the same loops as the FOR itself.
            let loops = match &counter {
                Some(counter) => Some(Rc::new(Loop {
                    counter: counter.clone(),
                    number: format!("{i:02}"),
                    outer: line.loops.clone(),
                    depth,
                })),
                None => line.loops.clone(),
            };
            lines.extend(body.iter().map(|line| Line {
                loops: loops.clone(),
                ..line.clone()
            }));
        }
        self.requeue(lines)
    }

    fn instruction(&mut self, line: &Line, op: Op, rest: &str) -> Result<(), String> {
        let address = self.statements.len() as u32;
        self.place_labels(line.number, address);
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
        if self.problems.len() < MAX_PROBLEMS
            && let Some(refusal) = self.rules.refuses(op)
        {
            self.problem(line.number, refusal);
        }
        self.statements.push(Statement {
            line: line.number,
            op,
            modifier,
            // Past the limit only the number of instructions still matters.
            operands: if address < self.rules.max_length {
                operands.into()
            } else {
                "".into()
            },
            loops: line.loops.clone(),
        });
        Ok(())
    }

    /// Refuses a second meaning. pMARS drops such a line, instruction and all; nobody means that.
    fn check_new(&self, name: &str) -> Result<(), String> {
        if constant(name, self.rules, 0).is_some() {
            Err(format!("'{name}' already means something in every warrior"))
        } else if self.equs.contains_key(name) || self.labels.contains_key(name) {
            Err(format!("'{name}' is already defined"))
        } else {
            Ok(())
        }
    }

    fn place_labels(&mut self, line: u32, address: u32) {
        for label in std::mem::take(&mut self.pending) {
            match self.check_new(&label) {
                Ok(()) => {
                    self.labels.insert(label, address);
                }
                Err(message) => self.problem(line, message),
            }
        }
    }

    /// The tokens of `text`, which stands in `loops`: names joined, counters and `EQU`s replaced. The
    /// text of an `EQU` counts as standing where it is used.
    fn expand(
        &mut self,
        text: &str,
        loops: &Loops,
        depth: u32,
        out: &mut Vec<Token>,
    ) -> Result<(), String> {
        self.charge(text.len())?;
        let mut tokens = tokens(text)?.into_iter().peekable();
        while let Some(token) = tokens.next() {
            if out.len() > MAX_EXPRESSION {
                return Err(self.too_long());
            }
            let Token::Name(mut name) = token else {
                out.push(token);
                continue;
            };
            while tokens.next_if_eq(&Token::Sign("&")).is_some() {
                match tokens.next() {
                    Some(Token::Name(counter)) => name.push_str(number_of(loops, &counter)?),
                    _ => return Err("& needs the counter of a FOR after it".into()),
                }
            }
            if let Some(number) = counted(loops, &name) {
                out.push(Token::Number(number.parse().unwrap_or(i64::MAX)));
                continue;
            }
            match self.equs.get(&name).map(Vec::as_slice) {
                None => out.push(Token::Name(name)),
                Some([text]) => {
                    if depth >= MAX_NESTED_EQU {
                        return Err(format!("'{name}' is defined by itself"));
                    }
                    let text = text.clone();
                    self.expand(&text, loops, depth + 1, out)?;
                }
                Some(_) => {
                    return Err(format!("'{name}' stands for several lines, not a value"));
                }
            }
        }
        Ok(())
    }

    fn evaluate(&mut self, text: &str, loops: &Loops, here: u32) -> Result<i64, String> {
        let mut tokens = Vec::new();
        self.expand(text, loops, 0, &mut tokens)?;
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
            match self.evaluate(&assert.text, &assert.loops, 0) {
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
            match self.evaluate(&line.text, &line.loops, 0) {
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
        self.expand(&statement.operands, &statement.loops, 0, &mut tokens)?;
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

/// The number that `&counter` joins to a name.
fn number_of<'l>(loops: &'l Loops, counter: &str) -> Result<&'l str, String> {
    counted(loops, counter).ok_or_else(|| format!("'{counter}' counts no FOR around this line"))
}

/// Splits off the name `text` begins with, joined to the counters after `&`.
fn joined_name<'t>(text: &'t str, loops: &Loops) -> Result<(Cow<'t, str>, &'t str), String> {
    let (word, mut rest) = text.split_at(name_length(text));
    if word.is_empty() {
        let c = text.chars().next().unwrap_or(' ');
        return Err(format!("expected a label or an instruction, not '{c}'"));
    }
    let mut name = Cow::Borrowed(word);
    while let Some(after) = rest.strip_prefix('&') {
        let (counter, after) = after.split_at(name_length(after));
        name.to_mut().push_str(number_of(loops, counter)?);
        rest = after;
    }
    Ok((name, rest))
}
