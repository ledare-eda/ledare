// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Printing: a formula's canonical text (stick_format.md, "Formatting"), on
//! one line where it fits on its page, and else broken after its opening
//! bracket, or in parentheses, one part a line. A string is written as JSON
//! writes it, on one line however long.

use crate::tree::{ArithOp, Expr, LogicOp, Node};

/// The page that a formula is printed on: the lines' width, in characters,
/// that it is broken to fit, and the indentation of each level of a broken
/// formula's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// The lines' width, in characters.
    pub width: usize,
    /// The indentation of a level, as `"    "`.
    pub step: &'static str,
}

/// `value` as a string literal: in double quotes, with `"`, `\` and the
/// control characters escaped, as Python's `json.dumps` writes it with
/// `ensure_ascii=False`.
pub fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn width(line: &str) -> usize {
    line.chars().count()
}

/// `node`'s lines at `indent`, after `prefix` and before `suffix`, on
/// `page`: on one line where it fits, and else broken, a list one member a
/// line, a table one entry a line, an `if` one part a line, and an `and` or
/// an `or` one operand a line. Any other formula is never broken, and its
/// line may be longer.
pub fn lines(node: &Node, page: Page, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let one = format!("{indent}{prefix}{}{suffix}", text(node));
    if width(&one) <= page.width {
        return vec![one];
    }
    let inner = format!("{indent}{}", page.step);
    match &node.expr {
        Expr::List(values) => {
            let mut lines = vec![format!("{indent}{prefix}[")];
            for value in values {
                lines.push(format!("{inner}{},", quote(&value.value)));
            }
            lines.push(format!("{indent}]{suffix}"));
            lines
        }
        Expr::References(values) => {
            let mut lines = vec![format!("{indent}{prefix}[")];
            for value in values {
                lines.push(format!("{inner}{},", value.reference()));
            }
            lines.push(format!("{indent}]{suffix}"));
            lines
        }
        Expr::Table { entries, key } => {
            let mut lines = vec![format!("{indent}{prefix}{{")];
            for (written, value) in entries {
                let prefix = format!("{}: ", quote(&written.value));
                lines.extend(self::lines(value, page, &inner, &prefix, ","));
            }
            lines.push(format!("{indent}}}[{}]{suffix}", formula(key, ANY)));
            lines
        }
        Expr::If { test, body, orelse } => vec![
            format!("{indent}{prefix}("),
            format!("{inner}{}", formula(body, OR)),
            format!("{inner}if {}", formula(test, OR)),
            format!("{inner}else {}", formula(orelse, ANY)),
            format!("{indent}){suffix}"),
        ],
        Expr::Logic { op, operands } => {
            let mut lines = vec![format!("{indent}{prefix}(")];
            for (index, operand) in operands.iter().enumerate() {
                let text = formula(operand, NOT);
                lines.push(if index == 0 {
                    format!("{inner}{text}")
                } else {
                    format!("{inner}{} {text}", op.as_str())
                });
            }
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        _ => vec![one],
    }
}

/// `node` on one line, with the parentheses that its operators' precedence
/// needs.
pub fn text(node: &Node) -> String {
    formula(node, ANY)
}

// The operators' precedences, lowest first, as Python's.
const ANY: u8 = 0;
const IF: u8 = 1;
const OR: u8 = 2;
const AND: u8 = 3;
const NOT: u8 = 4;
const COMPARE: u8 = 5;
const SUM: u8 = 6;
const TERM: u8 = 7;
const NEGATION: u8 = 8;
const ATOM: u8 = 9;

fn precedence(node: &Node) -> u8 {
    match &node.expr {
        Expr::If { .. } => IF,
        Expr::Logic {
            op: LogicOp::Or, ..
        } => OR,
        Expr::Logic {
            op: LogicOp::And, ..
        } => AND,
        Expr::Not(_) => NOT,
        Expr::Compare { .. } => COMPARE,
        Expr::Arith {
            op: ArithOp::Add | ArithOp::Sub,
            ..
        } => SUM,
        Expr::Arith { .. } => TERM,
        Expr::Neg(_) => NEGATION,
        _ => ATOM,
    }
}

/// `node` on one line, in parentheses if its precedence is below `least`.
/// An operand of `and` or `or` that is an `and`, an `or` or an `if` stands in
/// parentheses, whichever its precedence.
fn formula(node: &Node, least: u8) -> String {
    let text = match &node.expr {
        Expr::Bool(true) => "True".to_string(),
        Expr::Bool(false) => "False".to_string(),
        Expr::Int(value) => value.to_string(),
        Expr::Str(value) => quote(value),
        Expr::None => "None".to_string(),
        Expr::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(|value| quote(&value.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Reference(written) => written.reference().to_string(),
        Expr::References(values) => format!(
            "[{}]",
            values
                .iter()
                .map(|value| value.reference().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Name(name) => name.clone(),
        Expr::Parameter(path) => {
            let mut text = "p()".to_string();
            for field in path {
                text.push('.');
                text.push_str(&field.value);
            }
            text
        }
        Expr::Pdk => "pdk()".to_string(),
        Expr::If { test, body, orelse } => format!(
            "{} if {} else {}",
            formula(body, OR),
            formula(test, OR),
            formula(orelse, IF)
        ),
        Expr::Table { entries, key } => format!(
            "{{{}}}[{}]",
            entries
                .iter()
                .map(|(written, value)| format!(
                    "{}: {}",
                    quote(&written.value),
                    formula(value, ANY)
                ))
                .collect::<Vec<_>>()
                .join(", "),
            formula(key, ANY)
        ),
        Expr::Not(operand) => format!("not {}", formula(operand, NOT)),
        Expr::Neg(operand) => format!("-{}", formula(operand, NEGATION)),
        Expr::Arith { op, left, right } => {
            let level = precedence(node);
            format!(
                "{} {} {}",
                formula(left, level),
                op.as_str(),
                formula(right, level + 1)
            )
        }
        Expr::Compare { op, left, right } => format!(
            "{} {} {}",
            formula(left, SUM),
            op.as_str(),
            formula(right, SUM)
        ),
        Expr::Logic { op, operands } => operands
            .iter()
            .map(|operand| formula(operand, NOT))
            .collect::<Vec<_>>()
            .join(&format!(" {} ", op.as_str())),
    };
    if precedence(node) < least {
        format!("({text})")
    } else {
        text
    }
}
