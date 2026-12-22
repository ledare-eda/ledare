// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A word's keywords, and what a call that leaves one out gives.

/// What a keyword is where a call leaves it out, as the guides write it
/// beside the keyword, `complement = None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultValue {
    /// `None`: unset.
    Unset,
    /// `False` or `True`.
    Bool(bool),
    /// An int, `1`.
    Int(i64),
    /// `[]`: none.
    Empty,
}

impl DefaultValue {
    /// The default as a call writes it: `None`, `False`, `True`, `1` or
    /// `[]`.
    pub fn written(self) -> String {
        match self {
            DefaultValue::Unset => "None".to_string(),
            DefaultValue::Bool(true) => "True".to_string(),
            DefaultValue::Bool(false) => "False".to_string(),
            DefaultValue::Int(value) => value.to_string(),
            DefaultValue::Empty => "[]".to_string(),
        }
    }
}

/// A keyword that a word takes: its name, and its default, `None` where a
/// call gives it always.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyword {
    /// The keyword, `complement`.
    pub name: &'static str,
    /// What a call that leaves it out gives; `None` where it can't.
    pub default: Option<DefaultValue>,
}

impl Keyword {
    /// A keyword that a call gives always.
    pub(crate) const fn required(name: &'static str) -> Keyword {
        Keyword {
            name,
            default: None,
        }
    }

    /// A keyword that a call may leave out, `default` then.
    pub(crate) const fn optional(name: &'static str, default: DefaultValue) -> Keyword {
        Keyword {
            name,
            default: Some(default),
        }
    }

    /// The keyword as the guides write it in a word's signature: `why`, or
    /// `complement = None`.
    pub fn written(&self) -> String {
        match self.default {
            None => self.name.to_string(),
            Some(default) => format!("{} = {}", self.name, default.written()),
        }
    }
}
