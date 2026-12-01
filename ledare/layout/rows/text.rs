// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the rows' declarations read of Python's text and values, as Python
//! reads them, so that a declaration's problem has Python's words: a value
//! as a declaration's argument ([`Value`]), written as code or as Python's
//! repr; the whitespace that `str.split()` splits at; and a frame name's word
//! characters.

use ledare_literals::quoted;

/// An argument of a declaration as Python gave it, which a check may find
/// to be of the wrong type: so that a problem writes it as the code that
/// gave it. An int of a subclass of int's (an `IntEnum`'s among them, a
/// bool's not) is `Other` with its value (`int`), which a check takes as an
/// int, as Python's `isinstance(value, int)` does, and writes by its repr;
/// an int beyond 64 bits is `Other` of no value, which a check refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    None,
    Bool(bool),
    Int(i64),
    Str(String),
    Tuple(Vec<Value>),
    List(Vec<Value>),
    /// Any other value: its repr, its truth, whether it equals 0 and 1, as
    /// a float may, and, of an int of a subclass of int's, its value where
    /// it holds in 64 bits, as its `__index__` gives it.
    Other {
        repr: String,
        truthy: bool,
        zero: bool,
        one: bool,
        int: Option<i64>,
    },
}

#[cfg(test)]
thread_local! {
    /// The bytes that `Value::written` wrote on this thread, which the
    /// tests hold to its output's: each written once.
    static WRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Value {
    /// The value as Python's repr writes it.
    pub fn repr(&self) -> String {
        self.written(|value| match value {
            Value::Str(text) => quoted(text),
            other => other.leaf_code(),
        })
    }

    /// The value as code, as a declaration's argument is written: a str in
    /// double quotes unless it holds some (`quote`), and the strs in a tuple
    /// or a list so too.
    pub fn code(&self) -> String {
        self.written(Value::leaf_code)
    }

    /// The code of a value that holds no other.
    fn leaf_code(&self) -> String {
        match self {
            Value::None => "None".to_string(),
            Value::Bool(true) => "True".to_string(),
            Value::Bool(false) => "False".to_string(),
            Value::Int(n) => n.to_string(),
            Value::Str(text) => quote(text),
            // `written` writes a tuple's and a list's items itself.
            Value::Tuple(_) | Value::List(_) => self.code(),
            Value::Other { repr, .. } => repr.clone(),
        }
    }

    /// The value written, each tuple and list of its items written, and
    /// each other value as `leaf` writes it: by a stack of its own, not by
    /// recursion, so that writing a value of any depth costs the heap alone,
    /// never the thread's stack (the writer's walk alone: `Value`'s derived
    /// traits recurse, which the reader's 1,000 levels bound), and into one
    /// buffer, each piece written once,
    /// where a container that joined its items' text copied it again at
    /// each level, quadratic in the depth.
    fn written(&self, leaf: impl Fn(&Value) -> String) -> String {
        enum Step<'v> {
            Enter(&'v Value),
            Text(&'static str),
        }
        let mut out = String::new();
        let mut write = |text: &str| {
            #[cfg(test)]
            WRITTEN.with(|w| w.set(w.get() + text.len()));
            out.push_str(text);
        };
        let mut steps = vec![Step::Enter(self)];
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter(value @ (Value::Tuple(items) | Value::List(items))) => {
                    let tuple = matches!(value, Value::Tuple(_));
                    write(if tuple { "(" } else { "[" });
                    // A tuple of one item is written with a comma after it,
                    // as Python writes one.
                    steps.push(Step::Text(match (tuple, items.len()) {
                        (true, 1) => ",)",
                        (true, _) => ")",
                        (false, _) => "]",
                    }));
                    for (k, item) in items.iter().enumerate().rev() {
                        steps.push(Step::Enter(item));
                        if k > 0 {
                            steps.push(Step::Text(", "));
                        }
                    }
                }
                Step::Enter(other) => write(&leaf(other)),
                Step::Text(text) => write(text),
            }
        }
        out
    }

    /// Whether Python takes it for true.
    pub fn truthy(&self) -> bool {
        match self {
            Value::None => false,
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Str(text) => !text.is_empty(),
            Value::Tuple(items) | Value::List(items) => !items.is_empty(),
            Value::Other { truthy, .. } => *truthy,
        }
    }

    /// Whether it equals 0, as False does.
    pub fn is_zero(&self) -> bool {
        match self {
            Value::Bool(b) => !*b,
            Value::Int(n) => *n == 0,
            Value::Other { zero, .. } => *zero,
            _ => false,
        }
    }

    /// Whether it equals 1, as True does.
    pub fn is_one(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(n) => *n == 1,
            Value::Other { one, .. } => *one,
            _ => false,
        }
    }

    /// The value if it is an int, of int or of a subclass of int's, not a
    /// bool, as Python's `isinstance(value, int)` and not a bool takes it.
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::Other { int, .. } => *int,
            _ => None,
        }
    }

    /// The value if it is a whole number from 0: an int, not a bool.
    pub fn whole(&self) -> Option<i64> {
        self.int().filter(|n| *n >= 0)
    }

    /// The str, if it is one.
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The value as the code of a choice, "up", or as Python's repr where it
    /// is no str or holds a double quote or a backslash.
    pub fn literal(&self) -> String {
        match self {
            Value::Str(text) if !text.contains('"') && !text.contains('\\') => {
                format!("\"{text}\"")
            }
            _ => self.repr(),
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Str(text.to_string())
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Int(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Value {
        value.map_or(Value::None, Into::into)
    }
}

/// `text` as a string literal: in double quotes unless it holds some, with
/// its backslashes and the ASCII controls and DEL escaped as Ledare quotes
/// them, a single quote as it is; and else quoted in Ledare's words.
pub fn quote(text: &str) -> String {
    if text.contains('"') {
        return quoted(text);
    }
    let literal = quoted(text).replace("\\'", "'");
    format!("\"{}\"", &literal[1..literal.len() - 1])
}

/// The code of a tuple of `items`, themselves code.
pub fn tuple(items: Vec<String>) -> String {
    if items.len() == 1 {
        return format!("({},)", items[0]);
    }
    format!("({})", items.join(", "))
}

/// The code of a list of `items`, themselves code.
pub fn list(items: Vec<String>) -> String {
    format!("[{}]", items.join(", "))
}

/// The code of a tuple of strs, each quoted in Ledare's words.
pub fn strs_repr(items: &[String]) -> String {
    tuple(items.iter().map(|item| quoted(item)).collect())
}

/// The code of a tuple of strs, each in double quotes unless it holds some.
pub fn strs_code(items: &[String]) -> String {
    tuple(items.iter().map(|item| quote(item)).collect())
}

/// Whether `str.split()` splits at `c`: Unicode's whitespace as Python reads
/// it, a character of the category Zs, or of the bidirectional class WS, B
/// or S, which takes in the separators U+001C to U+001F that Rust's
/// `char::is_whitespace` leaves out.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | '\u{1c}'..='\u{20}'
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// `text`'s words, as Python's `text.split()` gives them.
pub fn split(text: &str) -> Vec<&str> {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect()
}

/// Whether `c` is a word character after a frame name's first character:
/// any Unicode alphanumeric character or `_` (`char::is_alphanumeric() ||
/// '_'`), rather than CPython 3.12's frozen Unicode 15.0.0 `\w` table.
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
