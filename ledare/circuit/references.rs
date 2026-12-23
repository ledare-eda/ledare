// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The syntax of a reference to something inside a block, the crate
//! `circuit_references` (proposals/done/names_and_terminals.md, "References"):
//! `/` means "inside", `.` "terminal of" and `+` joins a matched group's
//! members. It resolves nothing and needs no circuit: what a leaf names is
//! its place's to say and the circuit's to hold.
//!
//! At two levels:
//!
//! - **A text's path and leaf** ([`Reference::split`]): the text split at its
//!   last `/`, the parts before it the path, outermost first, and the rest
//!   the leaf, whole, for a reader that takes a net by the name that the
//!   circuit has, dotted or not, as the probe walk does
//!   (ledare/sim/compile/probed.rs), and for a reader of a device's
//!   terminal, which splits the leaf at its first dot ([`PinForm::split`]), as a
//!   break's walk does (ledare/sim/compile/terminal.rs).
//! - **A leaf's forms** ([`Leaf::parse`], and a whole text's,
//!   [`Reference::parse`]), for a reader of what an author writes: an
//!   identifier (`mid`, `d[3]`, `M3`), a connection's form (a part, `.`, its
//!   pin: `M1.d`, `XC.outn`) or a group (members at `+`: `M1+M2`); a text of no
//!   form is refused in words that show the forms ([`Refusal`]).
//!
//! Each is written back by its `Display` and by [`join`], [`pin`] and
//! [`group`].

use std::fmt;

use circuit_names::{is_name, is_net_name};
use ledare_literals::quoted;

/// What separates a path's parts, and the path from its leaf: "inside".
/// No name of the circuit's holds it (ledare/circuit/names.rs).
pub const INSIDE: char = '/';

/// What separates a part from its connection in a leaf: "terminal of". A net's
/// name may hold it, as a net named by a connection does (`M1.d`).
pub const TERMINAL: char = '.';

/// What separates a matched group's members in a leaf.
pub const MEMBERS: char = '+';

/// A text split at its last [`INSIDE`]: the parts before it, outermost
/// first, and the rest, whole. `DUT/X1/M1.d` is the path `DUT`, `X1` and
/// the leaf `M1.d`; a text of no `/` is its leaf alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference<'a> {
    pub path: Vec<&'a str>,
    pub leaf: &'a str,
}

impl<'a> Reference<'a> {
    /// `text` split at its last [`INSIDE`]. Takes every text: an empty part
    /// stays a part, for its reader to refuse in its own words.
    pub fn split(text: &'a str) -> Reference<'a> {
        match text.rsplit_once(INSIDE) {
            Some((path, leaf)) => Reference {
                path: path.split(INSIDE).collect(),
                leaf,
            },
            None => Reference {
                path: Vec::new(),
                leaf: text,
            },
        }
    }

    /// Its parts, the path's and then the leaf, as a walk follows them.
    pub fn parts(&self) -> Vec<&'a str> {
        self.path
            .iter()
            .copied()
            .chain(std::iter::once(self.leaf))
            .collect()
    }

    /// `text` split at its last [`INSIDE`], each part of its path an
    /// instance's name (`is_name`) and its leaf of one of [`Leaf`]'s forms.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] of `text`, saying which part is of no form.
    pub fn parse(text: &'a str) -> Result<(Vec<&'a str>, Leaf<'a>), Refusal> {
        let Reference { path, leaf } = Reference::split(text);
        if let Some(part) = path.iter().find(|part| !is_name(part)) {
            return Err(Refusal::new(text, Why::Instance((*part).to_string())));
        }
        let leaf = Leaf::parse(leaf).map_err(|refusal| Refusal {
            text: text.to_string(),
            why: refusal.why,
        })?;
        Ok((path, leaf))
    }
}

impl fmt::Display for Reference<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&join(self.parts()))
    }
}

/// `parts` joined by [`INSIDE`]: a path, or a path and its leaf.
pub fn join<I>(parts: I) -> String
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let mut out = String::new();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            out.push(INSIDE);
        }
        out.push_str(part.as_ref());
    }
    out
}

/// A connection's form: a part, [`TERMINAL`], and its connection, `M1.d` of a
/// device's drain or `XC.outn` of an instance's port. Named apart from the
/// layout's `Pin`, a Python value type's copy, which the layout extension's
/// scan of its crates' sources tells by its name alone
/// (decisions/layout_library.md, "A value type's data may be in both languages,
/// ...").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinForm<'a> {
    pub part: &'a str,
    pub pin: &'a str,
}

impl<'a> PinForm<'a> {
    /// `leaf` split at its first [`TERMINAL`], the part before it and the
    /// rest, without asking either's form; none of a leaf of no dot.
    pub fn split(leaf: &'a str) -> Option<PinForm<'a>> {
        leaf.split_once(TERMINAL)
            .map(|(part, pin)| PinForm { part, pin })
    }
}

impl fmt::Display for PinForm<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&pin(self.part, self.pin))
    }
}

/// `part`'s connection `name`, `M1.d`.
pub fn pin(part: &str, name: &str) -> String {
    format!("{part}{TERMINAL}{name}")
}

/// `members` joined by [`MEMBERS`], `M1+M2`.
pub fn group<I>(members: I) -> String
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let mut out = String::new();
    for (index, member) in members.into_iter().enumerate() {
        if index > 0 {
            out.push(MEMBERS);
        }
        out.push_str(member.as_ref());
    }
    out
}

/// A leaf of one of the forms that an author writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leaf<'a> {
    /// A net's name of no dot, `mid` or `d[3]`, which is also a device's or
    /// an instance's where it has no brackets, `M3`.
    Identifier(&'a str),
    /// A part's connection, `M1.d` or `XC.outn`: the part a device's or an
    /// instance's name and the connection a terminal's or a port's, each an
    /// identifier of no brackets (`is_name`), as the drawing holds a net's name
    /// of a connection's form (ledare/schematic/words/nets.rs,
    /// `dotted_net_problem`); a bus's brackets are a net's alone.
    Pin(PinForm<'a>),
    /// A matched group's members, two or more, each a device's name,
    /// `M1+M2`.
    Group(Vec<&'a str>),
}

impl<'a> Leaf<'a> {
    /// The form of `leaf`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] of a leaf of no form: empty, of a slash, of a member of a
    /// group that is no device's name, of more than one dot, or of a part or a
    /// connection of no name.
    pub fn parse(leaf: &'a str) -> Result<Leaf<'a>, Refusal> {
        let why = if leaf.is_empty() {
            Why::Empty
        } else if leaf.contains(INSIDE) {
            Why::Inside
        } else if leaf.contains(MEMBERS) {
            let members: Vec<&str> = leaf.split(MEMBERS).collect();
            match members.iter().find(|member| !is_name(member)) {
                None => return Ok(Leaf::Group(members)),
                Some(member) => Why::Member((*member).to_string()),
            }
        } else if let Some(found) = PinForm::split(leaf) {
            if !is_name(found.part) {
                Why::Part(found.part.to_string())
            } else if !is_name(found.pin) {
                Why::PinName(found.pin.to_string())
            } else {
                return Ok(Leaf::Pin(found));
            }
        } else if is_identifier(leaf) {
            return Ok(Leaf::Identifier(leaf));
        } else {
            Why::Identifier
        };
        Err(Refusal::new(leaf, why))
    }
}

impl fmt::Display for Leaf<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Leaf::Identifier(name) => f.write_str(name),
            Leaf::Pin(found) => found.fmt(f),
            Leaf::Group(members) => f.write_str(&group(members)),
        }
    }
}

/// Whether `name` is a net's name of no dot, `mid` or `d[3]`.
fn is_identifier(name: &str) -> bool {
    !name.contains(TERMINAL) && is_net_name(name)
}

/// The forms of a reference, as a refusal shows them.
pub const FORMS: &str = "a reference is the instances that hold what it names, outermost first, \
     each followed by /, then a net's name, mid or d[3], a connection as a part and its connection joined by \
     a dot, M1.d, or a group's members joined by +, M1+M2: DUT/X1/mid, X1/M3.g, X1/M1+M2";

/// Why a text is of no form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The leaf is empty.
    Empty,
    /// The leaf holds a slash, as [`Leaf::parse`] of a leaf not split
    /// from a text meets it.
    Inside,
    /// A part of the path is no instance's name.
    Instance(String),
    /// A member of a group is no device's name.
    Member(String),
    /// The part before a connection's dot is no device's or instance's name.
    Part(String),
    /// The connection after a connection's dot is no terminal's or port's name.
    PinName(String),
    /// The leaf, of no dot or `+`, is no net's name.
    Identifier,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Empty => f.write_str("it names nothing after its last /"),
            Why::Inside => f.write_str("a leaf holds no /"),
            Why::Instance(part) => write!(f, "{} is no instance's name", quoted(part)),
            Why::Member(member) => write!(f, "{} is no device's name", quoted(member)),
            Why::Part(part) => write!(
                f,
                "{} before the dot is no device's or instance's name",
                quoted(part)
            ),
            Why::PinName(name) => {
                write!(f, "{} after the dot is no connection's name", quoted(name))
            }
            Why::Identifier => f.write_str("its leaf is no net's name"),
        }
    }
}

/// The refusal of a text of no form, in words that show the forms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub text: String,
    pub why: Why,
}

impl Refusal {
    fn new(text: &str, why: Why) -> Refusal {
        Refusal {
            text: text.to_string(),
            why,
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is of no form: {}; {FORMS}",
            quoted(&self.text),
            self.why
        )
    }
}

impl std::error::Error for Refusal {}

#[cfg(test)]
#[path = "references_tests.rs"]
mod tests;
