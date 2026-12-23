//! Splits operands into tokens and works out expressions.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Number(i64),
    Name(String),
    Sign(&'static str),
}

/// Longer signs first, so that `<=` is not read as `<`.
const SIGNS: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "#", "$", "@", "<", ">", "*", "{", "}", "+", "-", "/", "%",
    "!", "=", "(", ")", ",", "&",
];

pub fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

pub fn is_name_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The length of the name `text` begins with, or 0.
pub fn name_length(text: &str) -> usize {
    if text.starts_with(is_name_start) {
        text.find(|c| !is_name_part(c)).unwrap_or(text.len())
    } else {
        0
    }
}

pub fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(c) = rest.chars().next() {
        let length = if c.is_ascii_digit() {
            let length = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            let digits = &rest[..length];
            let number = digits
                .parse()
                .map_err(|_| format!("{digits} is too large a number"))?;
            out.push(Token::Number(number));
            length
        } else if is_name_start(c) {
            let length = name_length(rest);
            out.push(Token::Name(rest[..length].to_owned()));
            length
        } else if let Some(sign) = SIGNS.iter().find(|s| rest.starts_with(**s)) {
            out.push(Token::Sign(sign));
            sign.len()
        } else {
            return Err(format!("unexpected '{c}'"));
        };
        rest = rest[length..].trim_start();
    }
    Ok(out)
}

/// What an expression can refer to.
pub trait Names {
    fn value(&self, name: &str) -> Result<i64, String>;
    /// Sets one of the registers `a` to `z`.
    fn assign(&mut self, name: &str, value: i64) -> Result<(), String>;
}

/// How deep brackets and signs may nest.
const MAX_DEPTH: u32 = 64;

pub struct Parser<'t, N> {
    tokens: &'t [Token],
    names: N,
    depth: u32,
}

impl<'t, N: Names> Parser<'t, N> {
    pub fn new(tokens: &'t [Token], names: N) -> Parser<'t, N> {
        Parser {
            tokens,
            names,
            depth: 0,
        }
    }

    /// Takes the next token if it is one of `signs`.
    pub fn take(&mut self, signs: &[&'static str]) -> Option<&'static str> {
        let Some(Token::Sign(sign)) = self.tokens.first() else {
            return None;
        };
        if !signs.contains(sign) {
            return None;
        }
        self.tokens = &self.tokens[1..];
        Some(sign)
    }

    pub fn is_done(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Fails if anything is left over.
    pub fn finish(&self) -> Result<(), String> {
        match self.tokens.first() {
            None => Ok(()),
            Some(token) => Err(format!("unexpected {}", describe(token))),
        }
    }

    pub fn expression(&mut self) -> Result<i64, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("this expression nests too deeply".into());
        }
        let value = self.binary(0)?;
        self.depth -= 1;
        Ok(value)
    }

    fn binary(&mut self, level: usize) -> Result<i64, String> {
        const LEVELS: &[&[&str]] = &[
            &["||"],
            &["&&"],
            &["==", "!=", "<", ">", "<=", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        let Some(signs) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(sign) = self.take(signs) {
            let right = self.binary(level + 1)?;
            left = apply(sign, left, right)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<i64, String> {
        // Signs apply from the inside out: `-!x` is `-(!x)`.
        let mut signs = Vec::new();
        while let Some(sign) = self.take(&["+", "-", "!"]) {
            signs.push(sign);
        }
        let mut value = self.atom()?;
        for sign in signs.into_iter().rev() {
            value = match sign {
                "-" => value.checked_neg().ok_or_else(too_large)?,
                "!" => i64::from(value == 0),
                _ => value,
            };
        }
        Ok(value)
    }

    fn atom(&mut self) -> Result<i64, String> {
        let Some((token, rest)) = self.tokens.split_first() else {
            return Err("a value is missing at the end".into());
        };
        self.tokens = rest;
        match token {
            Token::Number(number) => Ok(*number),
            // An assignment takes everything to its right, wherever it stands: `2*r=5+1` is 12.
            Token::Name(name) if self.take(&["="]).is_some() => {
                let value = self.expression()?;
                self.names.assign(name, value)?;
                Ok(value)
            }
            Token::Name(name) => self.names.value(name),
            Token::Sign("(") => {
                let value = self.expression()?;
                match self.take(&[")"]) {
                    Some(_) => Ok(value),
                    None => Err("a ) is missing".into()),
                }
            }
            Token::Sign(sign) => Err(format!("a value is missing before '{sign}'")),
        }
    }
}

fn apply(sign: &str, left: i64, right: i64) -> Result<i64, String> {
    let value = match sign {
        "||" => i64::from(left != 0 || right != 0),
        "&&" => i64::from(left != 0 && right != 0),
        "==" => i64::from(left == right),
        "!=" => i64::from(left != right),
        "<" => i64::from(left < right),
        ">" => i64::from(left > right),
        "<=" => i64::from(left <= right),
        ">=" => i64::from(left >= right),
        "/" | "%" if right == 0 => return Err("division by zero".into()),
        "+" => left.checked_add(right).ok_or_else(too_large)?,
        "-" => left.checked_sub(right).ok_or_else(too_large)?,
        "*" => left.checked_mul(right).ok_or_else(too_large)?,
        "/" => left.checked_div(right).ok_or_else(too_large)?,
        _ => left.checked_rem(right).ok_or_else(too_large)?,
    };
    Ok(value)
}

fn too_large() -> String {
    "this number gets too large".into()
}

fn describe(token: &Token) -> String {
    match token {
        Token::Number(number) => format!("{number}; is a comma missing?"),
        Token::Name(name) => format!("'{name}'; is a comma missing?"),
        Token::Sign(sign) => format!("'{sign}'"),
    }
}
