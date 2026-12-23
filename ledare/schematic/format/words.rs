// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of a `.schi` file: each call's word looked up in the
//! vocabulary's tables, the crate `schematic_words`, where a script's host
//! states its words itself (proposals/done/schematic_format.md, "The words,
//! shared"), and the format's own words beside them.
//!
//! A port's, a device's and an intent's word is the vocabulary's, with what
//! it takes; the format's own are those that a drawn schematic's file needs
//! and a script doesn't, or states otherwise: `schematic`, `instance` and
//! `child`, which a part's key and the drawing make other than a script's,
//! `wire`, `label`, `x` and `y` for geometry drawings, `box`, `triangle`,
//! `trapezoid`, `drawn` and `symbol_pin` for block symbols, `p`,
//! `preset_match` and `require`; and the words of the kinds of reference
//! that a schematic takes, `net`, `term`, `part` and `port`. The keywords `when` and `doc` are the
//! format's too, which a script states with an `if` and a comment.
//!
//! What a keyword whose value is a literal is where a call leaves it out is
//! its table's default ([`Keyword::default`]), which the reader fills in
//! and the printer leaves out, as it says nothing: neither states one of
//! its own, so that a table's change reaches both.

use reference_kinds::Kind;
use schematic_words::{
    AGING_CRITICAL, DUMMY_SWITCH, DefaultValue, DeviceWord, FORWARD_BIASED, GroupWord, IntentWord,
    Keyword, NetWord, PARASITIC_SYMMETRY, PairWord, PortWord, PresetWord, SIZE_WORDS, SizeWord,
};

/// The default of the keyword `name` of `keywords`, its word's table's:
/// what a call that leaves it out gives.
pub(crate) fn default(keywords: &[Keyword], name: &str) -> DefaultValue {
    keywords
        .iter()
        .find(|keyword| keyword.name == name)
        .and_then(|keyword| keyword.default)
        .unwrap_or_else(|| panic!("`{name}` is a keyword of its word's table, with a default"))
}

/// The value of the keyword `name` of `keywords`, a bool, where a call
/// leaves it out.
pub(crate) fn default_bool(keywords: &[Keyword], name: &str) -> bool {
    match default(keywords, name) {
        DefaultValue::Bool(value) => value,
        other => panic!(
            "`{name}`'s default is {}, and the format reads `{name}` as a bool",
            other.written()
        ),
    }
}

/// Whether the keyword `name` of `keywords` is unset, `None`, where a call
/// leaves it out, as the format reads it, a clock's `complement` or a preset's
/// `electrical`.
pub(crate) fn default_unset(keywords: &[Keyword], name: &str) -> bool {
    default(keywords, name) == DefaultValue::Unset
}

/// Whether the keyword `name` of `keywords` is empty, `[]`, where a call
/// leaves it out, as the format reads it, a list of names.
pub(crate) fn default_empty(keywords: &[Keyword], name: &str) -> bool {
    default(keywords, name) == DefaultValue::Empty
}

/// A literal keyword's value as the model holds it, which the printer
/// compares with its table's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Literal {
    /// `None`.
    Unset,
    /// `True` or `False`.
    Bool(bool),
    /// A list, `[]` where it is empty.
    List {
        /// Whether it is empty.
        empty: bool,
    },
    /// Another value, a string.
    Other,
}

/// Whether `value`, of the keyword `name` of `keywords`, is its table's
/// default, which says nothing, so the printer leaves it out.
pub(crate) fn says_nothing(keywords: &[Keyword], name: &str, value: Literal) -> bool {
    match (default(keywords, name), value) {
        (DefaultValue::Unset, Literal::Unset) => true,
        (DefaultValue::Bool(default), Literal::Bool(value)) => default == value,
        (DefaultValue::Empty, Literal::List { empty }) => empty,
        _ => false,
    }
}

/// The format's own words, which no table of the vocabulary holds, as the
/// words' test holds [`Word::named`] to them.
#[cfg(test)]
pub(crate) const OWN: &[&str] = &[
    "schematic",
    "port_group",
    "instance",
    "child",
    "p",
    "preset_match",
    "require",
    "wire",
    "label",
    "net",
    "term",
    "part",
    "port",
    "x",
    "y",
    "box",
    "triangle",
    "trapezoid",
    "drawn",
    "symbol_pin",
];

/// The kinds of reference that a schematic takes, a port's word by one of
/// its kinds, as the name in it says whose port it is.
const REFERENCES: [Kind; 4] = [Kind::Net, Kind::Terminal, Kind::Part, Kind::OwnPort];

/// A call's word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// `schematic(...)`, the file's one call.
    Schematic,
    /// `port_group(name, ports)`, a named ordered group of ports.
    PortGroup,
    /// A port's word, `inp`.
    Port(&'static PortWord),
    /// A device's word, `nmos`.
    Device(&'static DeviceWord),
    /// A word that gives a MOSFET's size at its `size`,
    /// `dummy_switch_size`.
    Size(&'static SizeWord),
    /// `instance(child("field"))`.
    Instance,
    /// `child("field")`, which `instance` takes.
    Child,
    /// An intent's word but a group property's, `symmetric`.
    Intent(IntentKindWord),
    /// A group property's word, `common_centroid`.
    Group(&'static GroupWord),
    /// `preset_match(members, level = ...)`.
    PresetMatch,
    /// `require(test, why = ...)`.
    Require,
    /// `p()`, the parameters, which a formula and a path read.
    P,
    /// `wire(net, steps, when = ..., doc = ...)`.
    Wire,
    /// `label(net, at = ..., side = ..., when = ..., doc = ...)`.
    Label,
    /// A reference's kind, as `net("tail")` states it.
    Reference(Kind),
    /// `x(n)`, a vertical routing track step in a wire.
    TrackX,
    /// `y(n)`, a horizontal routing track step in a wire.
    TrackY,
    /// `box(...)`, rectangular block symbol outline.
    SymbolBox,
    /// `triangle(...)`, amplifier triangle block symbol outline.
    SymbolTriangle,
    /// `trapezoid(...)`, multiplexer/converter trapezoid block symbol outline.
    SymbolTrapezoid,
    /// `drawn(box = ..., pins = ..., art = ...)`, custom block symbol.
    SymbolDrawn,
    /// `symbol_pin((x, y), "dir")`, a pin inside `drawn(pins = {...})`.
    SymbolPin,
}

/// An intent's word but a group property's, by what it states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntentKindWord {
    /// A matching preset.
    Preset(PresetWord),
    /// A pair of parts.
    Pair(PairWord),
    /// `parasitic_symmetry`.
    ParasiticSymmetry,
    /// `aging_critical`.
    AgingCritical,
    /// A net's classification.
    Net(NetWord),
    /// `forward_biased`.
    ForwardBiased,
    /// `dummy_switch`.
    DummySwitch,
}

impl IntentKindWord {
    /// Its entry of the vocabulary's table, with what it takes.
    pub fn table(self) -> &'static IntentWord {
        match self {
            IntentKindWord::Preset(word) => word.word(),
            IntentKindWord::Pair(word) => word.word(),
            IntentKindWord::ParasiticSymmetry => &PARASITIC_SYMMETRY,
            IntentKindWord::AgingCritical => &AGING_CRITICAL,
            IntentKindWord::Net(word) => word.word(),
            IntentKindWord::ForwardBiased => &FORWARD_BIASED,
            IntentKindWord::DummySwitch => &DUMMY_SWITCH,
        }
    }

    /// The word whose table's entry is `table`.
    fn of(table: &'static IntentWord) -> IntentKindWord {
        let word = table.word;
        if let Some(preset) = PresetWord::ALL.into_iter().find(|w| w.word().word == word) {
            return IntentKindWord::Preset(preset);
        }
        if let Some(pair) = PairWord::ALL.into_iter().find(|w| w.word().word == word) {
            return IntentKindWord::Pair(pair);
        }
        if let Some(net) = NetWord::ALL.into_iter().find(|w| w.word().word == word) {
            return IntentKindWord::Net(net);
        }
        if word == PARASITIC_SYMMETRY.word {
            IntentKindWord::ParasiticSymmetry
        } else if word == AGING_CRITICAL.word {
            IntentKindWord::AgingCritical
        } else if word == FORWARD_BIASED.word {
            IntentKindWord::ForwardBiased
        } else if word == DUMMY_SWITCH.word {
            IntentKindWord::DummySwitch
        } else {
            // The words' test holds every intent's word of the table to one
            // of these.
            unreachable!("`{word}` is an intent's word of no kind")
        }
    }
}

impl Word {
    /// The word `name`, if it is one of the format's: its own, or one of the
    /// vocabulary's tables.
    pub fn named(name: &str) -> Option<Word> {
        let own = match name {
            "schematic" => Some(Word::Schematic),
            "port_group" => Some(Word::PortGroup),
            "instance" => Some(Word::Instance),
            "child" => Some(Word::Child),
            "p" => Some(Word::P),
            "preset_match" => Some(Word::PresetMatch),
            "require" => Some(Word::Require),
            "wire" => Some(Word::Wire),
            "label" => Some(Word::Label),
            "x" => Some(Word::TrackX),
            "y" => Some(Word::TrackY),
            "box" => Some(Word::SymbolBox),
            "triangle" => Some(Word::SymbolTriangle),
            "trapezoid" => Some(Word::SymbolTrapezoid),
            "drawn" => Some(Word::SymbolDrawn),
            "symbol_pin" => Some(Word::SymbolPin),
            _ => (REFERENCES.into_iter())
                .find(|kind| kind.word() == name)
                .map(Word::Reference),
        };
        own.or_else(|| PortWord::named(name).map(Word::Port))
            .or_else(|| DeviceWord::named(name).map(Word::Device))
            .or_else(|| {
                SIZE_WORDS
                    .iter()
                    .find(|word| word.word == name)
                    .map(Word::Size)
            })
            .or_else(|| {
                IntentWord::named(name).map(|table| Word::Intent(IntentKindWord::of(table)))
            })
            .or_else(|| GroupWord::named(name).map(Word::Group))
    }

    /// The word as written.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Word::Schematic => "schematic",
            Word::PortGroup => "port_group",
            Word::Port(word) => word.word,
            Word::Device(word) => word.word,
            Word::Size(word) => word.word,
            Word::Instance => "instance",
            Word::Child => "child",
            Word::Intent(word) => word.table().word,
            Word::Group(word) => word.word,
            Word::PresetMatch => "preset_match",
            Word::Require => "require",
            Word::P => "p",
            Word::Wire => "wire",
            Word::Label => "label",
            Word::Reference(kind) => kind.word(),
            Word::TrackX => "x",
            Word::TrackY => "y",
            Word::SymbolBox => "box",
            Word::SymbolTriangle => "triangle",
            Word::SymbolTrapezoid => "trapezoid",
            Word::SymbolDrawn => "drawn",
            Word::SymbolPin => "symbol_pin",
        }
    }
}

/// Every word that the reader reads: the vocabulary's, in its tables'
/// order, then the format's own.
#[cfg(test)]
pub(crate) fn every() -> impl Iterator<Item = &'static str> {
    schematic_words::words().chain(OWN.iter().copied())
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
