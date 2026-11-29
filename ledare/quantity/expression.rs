// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The grammar of unit expressions (proposals/done/units.md, "The library"):
//!
//! ```text
//! expression := term ( "/" factor )?
//! term       := factor ( "*" factor )*
//! factor     := primary ( "^" exponent )?
//! primary    := "1" | symbol | "(" expression ")"
//! exponent   := integer | "(" integer "/" integer ")"
//! ```
//!
//! A symbol is a run of ASCII letters, or `%`, read whole where the registry
//! has it, and otherwise as one prefix and a symbol that takes it: `m` is the
//! meter, `mm` the millimeter, `ms` the millisecond. A product is written
//! with `*`, so no symbol is read as two. As SI writes units, a solidus is
//! followed by one factor: `V/(A*s)` or `(V/A)/s`, never `V/A/s` or
//! `V/A*s`, which readers read two ways. An exponent is 2 or more, or a
//! fraction in lowest terms that is no integer, as `Hz^(1/2)`; none is
//! negative, so that `1/s` has no second spelling, and a ratio is written
//! with `/`. A unit has no spaces, is at most `MOST_LENGTH` characters long
//! and nests at most `MOST_DEPTH` groups in parentheses, an exponent's
//! fraction being none, so that reading it,
//! which recurses once for each, has bounded depth.

use std::fmt;

use crate::Error;
use crate::rational::Rational;
use crate::registry::Registry;

/// A symbol as written: the registry's symbol and its prefix, if any.
#[derive(Clone, PartialEq, Debug)]
pub struct Atom {
    pub prefix: Option<Prefix>,
    pub symbol: String,
}

/// A prefix: its symbol and its power of ten.
#[derive(Clone, PartialEq, Debug)]
pub struct Prefix {
    pub symbol: String,
    pub exponent: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Expr {
    /// `1`, the unit of a number.
    One,
    Atom(Atom),
    Power(Box<Expr>, Rational),
    Product(Vec<Expr>),
    Quotient(Box<Expr>, Box<Expr>),
    /// An expression in parentheses, kept so that it prints as written.
    Group(Box<Expr>),
}

impl Expr {
    /// The expression inside any parentheses around it.
    pub fn ungrouped(&self) -> &Expr {
        match self {
            Expr::Group(inner) => inner.ungrouped(),
            other => other,
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::One => write!(f, "1"),
            Expr::Atom(atom) => {
                if let Some(prefix) = &atom.prefix {
                    write!(f, "{}", prefix.symbol)?;
                }
                write!(f, "{}", atom.symbol)
            }
            Expr::Power(base, exponent) if exponent.is_integer() => {
                write!(f, "{base}^{exponent}")
            }
            Expr::Power(base, exponent) => write!(f, "{base}^({exponent})"),
            Expr::Product(factors) => {
                for (i, factor) in factors.iter().enumerate() {
                    if i > 0 {
                        write!(f, "*")?;
                    }
                    write!(f, "{factor}")?;
                }
                Ok(())
            }
            Expr::Quotient(numerator, denominator) => write!(f, "{numerator}/{denominator}"),
            Expr::Group(inner) => write!(f, "({inner})"),
        }
    }
}

/// The largest integer that an exponent states.
const MOST_EXPONENT: i64 = 99;

/// The longest unit, in characters: some 20 symbols, where a figure's unit
/// has a few.
pub const MOST_LENGTH: usize = 100;

/// The most groups in parentheses that a unit nests.
pub const MOST_DEPTH: usize = 8;

/// `text` read by the grammar, each symbol resolved in `registry`.
pub fn parse(text: &str, registry: &Registry) -> Result<Expr, Error> {
    let fail = |reason: &str| Err(Error::unit(text, reason));
    if text.is_empty() {
        return fail("no unit; a number's is 1");
    }
    if text.chars().any(char::is_whitespace) {
        return fail("a unit is written without spaces");
    }
    if !text.is_ascii() {
        return fail("a unit is ASCII, with u for micro and ohm for the ohm");
    }
    if text.len() > MOST_LENGTH {
        return fail(&format!("a unit is at most {MOST_LENGTH} characters long"));
    }
    let mut parser = Parser {
        text,
        pos: 0,
        depth: 0,
        registry,
    };
    let expr = parser.expression()?;
    match parser.peek() {
        None => Ok(expr),
        Some(_) => parser.unexpected(),
    }
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    /// The parentheses open at `pos`.
    depth: usize,
    registry: &'a Registry,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn error<T>(&self, reason: &str) -> Result<T, Error> {
        Err(Error::unit(
            self.text,
            &format!("at column {}, {reason}", self.pos + 1),
        ))
    }

    /// The error where an expression ends before the text, or before its
    /// ")".
    fn unexpected<T>(&self) -> Result<T, Error> {
        match self.peek() {
            None => self.error("a \"(\" without its \")\""),
            Some(b')') => self.error("a \")\" without its \"(\""),
            Some(b'^') => self.error("a factor takes one exponent"),
            Some(b'*' | b'/') => self.error(
                "after \"/\" comes one factor, as SI writes units: put a product or a \
                 quotient after it in parentheses",
            ),
            Some(_) => self.error("a product is written with \"*\""),
        }
    }

    fn expression(&mut self) -> Result<Expr, Error> {
        let numerator = self.term()?;
        if !self.eat(b'/') {
            return Ok(numerator);
        }
        let denominator = self.factor()?;
        Ok(Expr::Quotient(Box::new(numerator), Box::new(denominator)))
    }

    fn term(&mut self) -> Result<Expr, Error> {
        let mut factors = vec![self.factor()?];
        while self.eat(b'*') {
            factors.push(self.factor()?);
        }
        Ok(if factors.len() == 1 {
            factors.remove(0)
        } else {
            Expr::Product(factors)
        })
    }

    fn factor(&mut self) -> Result<Expr, Error> {
        let base = self.primary()?;
        if !self.eat(b'^') {
            return Ok(base);
        }
        if *base.ungrouped() == Expr::One {
            return self.error("1 takes no exponent");
        }
        let exponent = self.exponent()?;
        Ok(Expr::Power(Box::new(base), exponent))
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        match self.peek() {
            Some(b'(') => {
                if self.depth == MOST_DEPTH {
                    return self.error(&format!(
                        "a unit nests at most {MOST_DEPTH} groups in parentheses"
                    ));
                }
                self.pos += 1;
                self.depth += 1;
                let inner = self.expression()?;
                if !self.eat(b')') {
                    return self.unexpected();
                }
                self.depth -= 1;
                Ok(Expr::Group(Box::new(inner)))
            }
            Some(b'1') if !matches!(self.text.as_bytes().get(self.pos + 1), Some(b'0'..=b'9')) => {
                self.pos += 1;
                Ok(Expr::One)
            }
            Some(b'0'..=b'9') => self.error("a number is no unit, but 1, the unit of a number"),
            Some(b'%') => {
                self.pos += 1;
                self.atom("%")
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let start = self.pos;
                while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                    self.pos += 1;
                }
                let symbol = &self.text[start..self.pos];
                self.atom(symbol)
            }
            Some(_) => self.error("a symbol, 1 or \"(\" is expected"),
            None => self.error("the unit ends where a symbol, 1 or \"(\" is expected"),
        }
    }

    fn atom(&self, token: &str) -> Result<Expr, Error> {
        match self.registry.resolve(token) {
            Ok(atom) => Ok(Expr::Atom(atom)),
            Err(reason) => Err(Error::unit(self.text, &reason)),
        }
    }

    fn exponent(&mut self) -> Result<Rational, Error> {
        if self.peek() == Some(b'-') {
            return self.error("an exponent is positive: write 1/s, not s^-1");
        }
        if !self.eat(b'(') {
            let n = self.integer()?;
            if n < 2 {
                return self.error("an exponent is 2 or more, or a fraction, as ^(1/2)");
            }
            return Ok(Rational::integer(n));
        }
        if self.peek() == Some(b'-') {
            return self.error("an exponent is positive: write 1/s, not s^-1");
        }
        let num = self.integer()?;
        if !self.eat(b'/') {
            return self.error("an exponent in parentheses is a fraction, as ^(1/2)");
        }
        let den = self.integer()?;
        if !self.eat(b')') {
            return self.error("a \"(\" without its \")\"");
        }
        match Rational::new(num, den) {
            Some(exponent) if num > 0 && den > 1 && exponent.den() == den => Ok(exponent),
            _ => self.error("an exponent's fraction is in lowest terms and no integer, as ^(1/2)"),
        }
    }

    fn integer(&mut self) -> Result<i64, Error> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let digits = &self.text[start..self.pos];
        if digits.is_empty() {
            return self.error("an exponent is an integer, or a fraction in parentheses");
        }
        match digits.parse::<i64>() {
            Ok(n) if !(digits.len() > 1 && digits.starts_with('0')) && n <= MOST_EXPONENT => Ok(n),
            _ => self.error(&format!(
                "an exponent is an integer from 1 to {MOST_EXPONENT}, without leading zeros"
            )),
        }
    }
}

#[cfg(test)]
#[path = "expression_tests.rs"]
mod tests;
