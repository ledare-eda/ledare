// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The formulas' tree as written, each node with its text range: a formula's
//! [`Node`], a formula bound to a name at the top of a file, [`Binding`], and
//! a formula at a position of a type, [`Formula<T>`].

use std::fmt;
use std::marker::PhantomData;

use crate::reference::Written;

/// A range of the text, in bytes: `start..end`.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// The first byte.
    pub start: u32,
    /// The byte after the last.
    pub end: u32,
}

impl Span {
    /// The range `start..end`.
    pub fn new(start: u32, end: u32) -> Span {
        Span { start, end }
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}..{}", self.start, self.end)
    }
}

/// A value and its range in the text: a literal string, such as a net, a
/// `why` or a key, or a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spanned<T> {
    /// The value.
    pub value: T,
    /// Where the text writes it.
    pub range: Span,
}

/// A named formula, `name = formula`.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    /// The name that it binds.
    pub name: Spanned<String>,
    /// The formula, of whatever type it has.
    pub value: Node,
    /// The whole line, name to formula.
    pub range: Span,
}

/// A formula at a position of type `T`, which it fits.
pub struct Formula<T> {
    /// The formula's tree.
    pub node: Node,
    ty: PhantomData<fn() -> T>,
}

impl<T> Formula<T> {
    /// The formula of `node`, at a position of type `T`.
    pub fn new(node: Node) -> Formula<T> {
        Formula {
            node,
            ty: PhantomData,
        }
    }
}

impl<T> Clone for Formula<T> {
    fn clone(&self) -> Self {
        Formula::new(self.node.clone())
    }
}

impl<T> PartialEq for Formula<T> {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
    }
}

impl<T> fmt::Debug for Formula<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "F({:?})", self.node)
    }
}

/// A formula's node: an expression and its range.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// What it computes.
    pub expr: Expr,
    /// Where the text writes it, without the parentheses around it.
    pub range: Span,
}

/// A formula's expression. Parentheses aren't kept: the printer writes those
/// that the operators' precedence needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// `True` or `False`.
    Bool(bool),
    /// An integer: a length in nm, or a count.
    Int(i64),
    /// A string.
    Str(String),
    /// `None`.
    None,
    /// A list of string literals, `["R1", "R2"]`.
    List(Vec<Spanned<String>>),
    /// A reference to a circuit's object, `net("tail")`, where the format's
    /// formulas choose among them ([`Host::references`](crate::read::Host::references)).
    Reference(Written),
    /// A list of references, `[net("inp"), net("inn")]`, one or more: an
    /// empty list is a [`List`](Expr::List).
    References(Vec<Written>),
    /// The name of a formula bound above.
    Name(String),
    /// A parameter, `p().field.field`: the fields' names.
    Parameter(Vec<Spanned<String>>),
    /// `pdk()`.
    Pdk,
    /// `body if test else orelse`.
    If {
        /// The condition, a `Bool`.
        test: Box<Node>,
        /// The value where it holds.
        body: Box<Node>,
        /// The value where it doesn't.
        orelse: Box<Node>,
    },
    /// A table, `{"a": x, "b": y}[key]`. Its entries are in the order of their
    /// keys, alphabetical, which is how the printer writes them.
    Table {
        /// Each key and its value.
        entries: Vec<(Spanned<String>, Node)>,
        /// The formula that chooses the entry.
        key: Box<Node>,
    },
    /// `not operand`.
    Not(Box<Node>),
    /// `-operand`.
    Neg(Box<Node>),
    /// `left op right`, on integers.
    Arith {
        /// The operator.
        op: ArithOp,
        /// The left operand.
        left: Box<Node>,
        /// The right operand.
        right: Box<Node>,
    },
    /// `left op right`, a comparison, never chained.
    Compare {
        /// The operator.
        op: CompareOp,
        /// The left operand.
        left: Box<Node>,
        /// The right operand.
        right: Box<Node>,
    },
    /// `a and b and ...`, or `a or b or ...`.
    Logic {
        /// `and` or `or`.
        op: LogicOp,
        /// Two or more operands.
        operands: Vec<Node>,
    },
}

/// An arithmetic operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `//`
    FloorDiv,
    /// `%`
    Mod,
}

impl ArithOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            ArithOp::Add => "+",
            ArithOp::Sub => "-",
            ArithOp::Mul => "*",
            ArithOp::FloorDiv => "//",
            ArithOp::Mod => "%",
        }
    }
}

/// A comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareOp {
    /// `==`
    Eq,
    /// `!=`
    NotEq,
    /// `<`
    Lt,
    /// `<=`
    LtE,
    /// `>`
    Gt,
    /// `>=`
    GtE,
}

impl CompareOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            CompareOp::Eq => "==",
            CompareOp::NotEq => "!=",
            CompareOp::Lt => "<",
            CompareOp::LtE => "<=",
            CompareOp::Gt => ">",
            CompareOp::GtE => ">=",
        }
    }
}

/// `and` or `or`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOp {
    /// `and`
    And,
    /// `or`
    Or,
}

impl LogicOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            LogicOp::And => "and",
            LogicOp::Or => "or",
        }
    }
}
