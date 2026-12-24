// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The kinds of reference that an author writes, `net("tail")` or
//! `term("M1.d")`, the crate `reference_kinds`
//! (proposals/done/explicit_references.md, "What should have a type?"): each
//! kind's word, the form of the name in it, and the refusal of an argument
//! that is another kind's or a bare string.
//!
//! It resolves nothing. A [`Reference`] is a kind and a spelling, which the
//! reader that takes it looks up in the scope that the argument has there.
//! Every front end words a kind and refuses one through this crate: those of
//! the declarative formats, which read a reference from Ruff's tree
//! (`formulas::reference`), and the hosts of scripts, whose references are
//! values (`procedural_host`).

use std::fmt;

use circuit_names::is_name;
use circuit_references::{INSIDE, Leaf, Reference as Path, Refusal, Why};
use ledare_literals::quoted;

/// What a reference identifies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// One connection of a module or a fixture.
    Net,
    /// A terminal of a device, `term("M1.d")`, a fixture's sources and
    /// passives among them.
    Terminal,
    /// A port of a block that the file places, `port("X1.y")`, or by its
    /// path one inside it.
    PartPort,
    /// A device or a use of a child block.
    Part,
    /// A port of the block that the file describes, `port("inp")`. It has
    /// the word of [`Kind::PartPort`], as a port is one thing seen from
    /// inside its block and from outside, and the name says which: a part's
    /// has a dot.
    OwnPort,
    /// An ordered group of the block's own ports.
    PortGroup,
    /// An ordered group of ports of a bench's DUT.
    DutPortGroup,
    /// An independent voltage source of a fixture.
    Source,
    /// A net that only the extracted circuit names.
    ExtractedNet,
}

/// The form of a name of no dot or brackets, as a refusal words it.
const NAME_FORM: &str = "a name is a letter or `_`, then letters, digits and `_`";

/// How far a reference may reach where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The current scope alone: a name of no `/`.
    Local,
    /// Through the instances that hold what it names, `X1/M3`, too.
    Inside,
}

impl Kind {
    /// Every kind, in the order of the enum.
    pub const ALL: [Kind; 9] = [
        Kind::Net,
        Kind::Terminal,
        Kind::PartPort,
        Kind::Part,
        Kind::OwnPort,
        Kind::PortGroup,
        Kind::DutPortGroup,
        Kind::Source,
        Kind::ExtractedNet,
    ];

    /// The word that writes a reference of the kind.
    pub const fn word(self) -> &'static str {
        match self {
            Kind::Net => "net",
            Kind::Terminal => "term",
            Kind::Part => "part",
            Kind::PartPort | Kind::OwnPort => "port",
            Kind::PortGroup => "port_group",
            Kind::DutPortGroup => "dut_port_group",
            Kind::Source => "source",
            Kind::ExtractedNet => "extracted_net",
        }
    }

    /// Whether `word` writes a reference.
    pub fn is_word(word: &str) -> bool {
        Kind::ALL.into_iter().any(|kind| kind.word() == word)
    }

    /// The kind of the reference that `word` around `name` writes. A `port`
    /// of a dotted name is a part's, whether or not the name is of its form.
    pub fn named(word: &str, name: &str) -> Option<Kind> {
        if word == Kind::PartPort.word() {
            return Some(if name.contains('.') {
                Kind::PartPort
            } else {
                Kind::OwnPort
            });
        }
        Kind::ALL.into_iter().find(|kind| kind.word() == word)
    }

    /// Whether it is a connection of a part, a device's terminal or a port of
    /// a part.
    pub const fn is_connection(self) -> bool {
        matches!(self, Kind::Terminal | Kind::PartPort)
    }

    /// The kind of a connection of a part, which is a block or a device.
    pub fn connection(block: bool) -> Kind {
        if block {
            Kind::PartPort
        } else {
            Kind::Terminal
        }
    }

    /// Why `name`, of this kind, isn't what the part `part` has, which is a
    /// block or a device, and what to write; None of a kind that is no
    /// connection of a part's, or that is what the part has.
    pub fn mistaken(self, name: &str, part: &str, block: bool) -> Option<String> {
        let had = Kind::connection(block);
        if self == had || !self.is_connection() {
            return None;
        }
        let (what, whose) = if block {
            ("a block", "ports")
        } else {
            ("a device", "terminals")
        };
        Some(format!(
            "`{}`: {part} is {what}, whose connections are {whose}: write `{}`",
            self.written(name),
            had.written(name)
        ))
    }

    /// The kind with its article, as a message names one: "a net".
    pub const fn described(self) -> &'static str {
        match self {
            Kind::Net => "a net",
            Kind::Terminal => "a terminal",
            Kind::PartPort => "a port of a part",
            Kind::Part => "a part",
            Kind::OwnPort => "a port of the block",
            Kind::PortGroup => "a port group",
            Kind::DutPortGroup => "a port group of the DUT",
            Kind::Source => "a source",
            Kind::ExtractedNet => "an extracted net",
        }
    }

    /// The kind in the plural: "nets".
    pub const fn plural(self) -> &'static str {
        match self {
            Kind::Net => "nets",
            Kind::Terminal => "terminals",
            Kind::PartPort => "ports of parts",
            Kind::Part => "parts",
            Kind::OwnPort => "ports of the block",
            Kind::PortGroup => "port groups",
            Kind::DutPortGroup => "port groups of the DUT",
            Kind::Source => "sources",
            Kind::ExtractedNet => "extracted nets",
        }
    }

    /// A name of the kind's form, for a message where the author wrote none
    /// that could be one.
    pub const fn example(self) -> &'static str {
        match self {
            Kind::Net => "tail",
            Kind::Terminal => "M1.d",
            Kind::PartPort => "X1.y",
            Kind::Part => "M1",
            Kind::OwnPort => "inp",
            Kind::PortGroup | Kind::DutPortGroup => "outputs",
            Kind::Source => "VDD",
            Kind::ExtractedNet => "DUT/bias.t1",
        }
    }

    /// A reference of the kind as an author writes it: `net("tail")`.
    pub fn written(self, name: &str) -> String {
        format!("{}({})", self.word(), literal(name))
    }

    /// Holds `name` to the form of a name of the kind, where a reference may
    /// reach as far as `reach`. What it names is for its reader to find.
    ///
    /// # Errors
    ///
    /// Why `name` is none, as a reader of the file sees it.
    pub fn check(self, name: &str, reach: Reach) -> Result<(), String> {
        let refused = |why: String| {
            Err(format!(
                "`{}` names no {}: {why}",
                self.written(name),
                self.described()
                    .split_once(' ')
                    .expect("a kind has an article")
                    .1
            ))
        };
        // The names that validation takes may end in a newline
        // (circuit/names.rs), which no reference holds.
        if name.contains('\n') {
            return refused("a name is one line".to_string());
        }
        if name.is_empty() {
            return refused("it is empty".to_string());
        }
        let Path { path, leaf } = Path::split(name);
        if !path.is_empty() && reach == Reach::Local {
            return refused(format!(
                "`{INSIDE}` reaches inside a part, and what stands here is of the scope that the \
                 file describes"
            ));
        }
        if let Some(part) = path.iter().find(|part| !is_name(part)) {
            return refused(format!("{} is no instance's name", quoted(part)));
        }
        let formed = match self {
            // A net's name may be a connection's, `M1.d`, and which one's may
            // name it is the circuit's to say.
            Kind::Net => match Leaf::parse(leaf) {
                Ok(Leaf::Identifier(_) | Leaf::Connection(_)) => Ok(()),
                Ok(Leaf::Group(_)) => Err("`+` joins a matched group's members".to_string()),
                Err(Refusal { why, .. }) => Err(match why {
                    Why::Part(_) | Why::ConnectionName(_) => {
                        "it has a dot only where a terminal or a port names it, `M1.d`".to_string()
                    }
                    Why::Identifier => {
                        "a name is a letter or `_`, then letters, digits, `_`, `[` and `]`"
                            .to_string()
                    }
                    other => other.to_string(),
                }),
            },
            Kind::Terminal | Kind::PartPort => match Leaf::parse(leaf) {
                Ok(Leaf::Connection(_)) => Ok(()),
                Ok(_) => Err(if self == Kind::Terminal {
                    "a terminal is its device, a dot and its name, `M1.d`".to_string()
                } else {
                    "a port of a part is the part, a dot and its name, `X1.y`".to_string()
                }),
                Err(Refusal { why, .. }) => Err(why.to_string()),
            },
            Kind::Part | Kind::OwnPort | Kind::PortGroup | Kind::DutPortGroup | Kind::Source => {
                if is_name(leaf) {
                    Ok(())
                } else {
                    Err(NAME_FORM.to_string())
                }
            }
            // The extraction's own names, of which nothing here knows the
            // form.
            Kind::ExtractedNet => {
                if path.is_empty() {
                    Err("it is inside a block, by its path, `DUT/bias.t1`".to_string())
                } else if leaf.is_empty() || leaf.chars().any(char::is_whitespace) {
                    Err("a net's name is one word".to_string())
                } else {
                    Ok(())
                }
            }
        };
        formed.or_else(refused)
    }
}

/// `text` as a string literal of the authored formats, in double quotes, as
/// every formatter of theirs writes one.
fn literal(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    written.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                written.push('\\');
                written.push(c);
            }
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            '\u{8}' => written.push_str("\\b"),
            '\u{c}' => written.push_str("\\f"),
            _ if (c as u32) < 0x20 => written.push_str(&format!("\\u{:04x}", c as u32)),
            _ => written.push(c),
        }
    }
    written.push('"');
    written
}

/// A kind and the spelling of what it identifies.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reference {
    /// What it identifies.
    pub kind: Kind,
    /// Its spelling, of the kind's form ([`Kind::check`]).
    pub name: String,
}

impl fmt::Display for Reference {
    /// As an author writes it: `net("tail")`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.kind.written(&self.name))
    }
}

/// What an argument takes: a reference of one of `kinds`, which may reach as
/// far as `reach`.
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    /// The argument, as a message names it: "`symmetric`'s `a`".
    pub what: &'a str,
    /// The kinds that it takes, one or more.
    pub kinds: &'a [Kind],
    /// How far a reference may reach there.
    pub reach: Reach,
}

/// What stands where a reference belongs.
#[derive(Clone, Copy, Debug)]
pub enum Given<'a> {
    /// A string, by its value: the name without its kind.
    Str(&'a str),
    /// A reference, of a kind that the argument doesn't take.
    Reference(&'a Reference),
    /// `pin("M1.g")`, by its name, as designers call the connections of a
    /// part, which no kind of reference is.
    Pin(&'a str),
    /// Anything else, as a message names it, "an int".
    Other(&'a str),
}

impl Wanted<'_> {
    /// The kinds with their articles: "a net", "a net or a terminal".
    fn described(&self) -> String {
        alternatives(self.kinds.iter().map(|kind| kind.described().to_string()))
    }

    /// Why `given` isn't what the argument takes, and what to write.
    pub fn refusal(&self, given: Given) -> String {
        let what = self.what;
        let wanted = self.described();
        let examples = || {
            alternatives(
                (self.kinds.iter()).map(|kind| format!("`{}`", kind.written(kind.example()))),
            )
        };
        // The kinds whose form a name has, or an example of each where it has
        // none's.
        let fitting = |name: &str| {
            let fitting = alternatives(
                (self.kinds.iter())
                    .filter(|kind| kind.check(name, self.reach).is_ok())
                    .map(|kind| format!("`{}`", kind.written(name))),
            );
            if fitting.is_empty() {
                examples()
            } else {
                fitting
            }
        };
        match given {
            Given::Str(name) => format!(
                "{what} takes {wanted}, not a string: write {}",
                fitting(name)
            ),
            Given::Pin(name) => {
                let words = if self.kinds.iter().any(|kind| kind.is_connection()) {
                    ": a device has terminals and a block has ports, so"
                } else {
                    ":"
                };
                format!(
                    "{what} takes {wanted}, and a pin is none{words} write {}",
                    fitting(name)
                )
            }
            // No suggestion with its name: a name that is one kind's is no
            // evidence that another has it.
            Given::Reference(reference) => format!(
                "{what} takes {wanted}, and `{reference}` is {}",
                reference.kind.described()
            ),
            Given::Other(other) => {
                format!("{what} takes {wanted}, not {other}: write {}", examples())
            }
        }
    }

    /// Holds a reference that stands where the argument does to its kinds
    /// and to its kind's form.
    ///
    /// # Errors
    ///
    /// Why it isn't what the argument takes.
    pub fn check(&self, reference: &Reference) -> Result<(), String> {
        if !self.kinds.contains(&reference.kind) {
            return Err(self.refusal(Given::Reference(reference)));
        }
        reference.kind.check(&reference.name, self.reach)
    }
}

/// Why a layout refuses `pin("M1.g")`, `name` in it, whose `pin` takes a port
/// of a part: designers call the part's connections pins, so what to write
/// for the connection itself.
pub fn pin_of_name(name: &str) -> String {
    let written = |kind: Kind| {
        kind.written(match kind.check(name, Reach::Inside) {
            Ok(()) => name,
            Err(_) => kind.example(),
        })
    };
    let port = written(Kind::PartPort);
    format!(
        "`pin` takes a port, `pin({port})`, and is its metal: for the connection itself write \
         `{}` of a device or `{port}` of a block",
        written(Kind::Terminal)
    )
}

/// The name of `known` that `name`, which is none of them, may have been meant
/// for: the nearest, within two insertions, removals or replacements of a
/// character.
pub fn nearest<'n>(name: &str, known: impl IntoIterator<Item = &'n str>) -> Option<&'n str> {
    known
        .into_iter()
        .filter(|other| *other != name)
        .map(|other| (edits(name, other), other))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, other)| other)
}

/// The insertions, removals and replacements of a character that make `b` of
/// `a`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut before: Vec<usize> = (0..=b.len()).collect();
    for (i, of_a) in a.chars().enumerate() {
        let mut row = vec![i + 1];
        for (j, of_b) in b.iter().enumerate() {
            let replaced = before[j] + usize::from(of_a != *of_b);
            row.push(replaced.min(before[j + 1] + 1).min(row[j] + 1));
        }
        before = row;
    }
    before[b.len()]
}

/// `items` as alternatives: "a", "a or b", "a, b or c".
fn alternatives(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "reference_kinds_tests.rs"]
mod tests;
