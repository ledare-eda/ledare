// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of a schematic, the crate `schematic_words`: the vocabulary
//! that a schematic script's host (ledare/schematic/procedural/) reads, and
//! that a drawn schematic's front end is to read, so that a word means one
//! thing in both (proposals/done/schematic_format.md, "The words, shared"); the
//! finish reads its group properties' words. It is on the declarations' and
//! the circuit's protos, Python's formats (`python_format`) for a
//! refusal's float and the references' syntax (`circuit_references`) for a
//! net named by a connection alone, with neither Starlark nor a parser of Python's syntax: reading a word's arguments, and where an error stands,
//! are each front end's.
//!
//! - **The tables:** [`PORT_WORDS`], each port's word with its direction,
//!   its role and whether it takes a complement; [`DEVICE_WORDS`], each
//!   device's word with its kind, its terminals and its sizes, a MOSFET's
//!   `size` with `copies` beside it among them ([`SIZE`], [`COPIES`]);
//!   [`SIZE_WORDS`], the words that give a MOSFET's size at its `size`,
//!   `dummy_switch_size`; [`INTENT_WORDS`],
//!   each intent's word but a group property's, with what it takes by
//!   position and by keyword; and [`GROUP_WORDS`], the twenty properties of
//!   a matched group, each a word of its own, with its class's name and its
//!   property, the geometric first ([`GEOMETRIC`]). Each keyword says what a
//!   call that leaves it out gives ([`Keyword`], [`SizeKeyword`]).
//! - **The constructors,** from plain values to the declarations' messages: a
//!   port ([`PortWord::port`]), a connection ([`connection`], [`open_connection`]), a device
//!   ([`DeviceWord::device`]), an instance ([`instance`]) and each intent
//!   ([`PresetWord::intent`], [`PairWord::intent`], [`NetWord::intent`],
//!   [`GroupWord::intent`], [`parasitic_symmetry`], [`aging_critical`],
//!   [`forward_biased`], [`dummy_switch`]). Each gives what a call leaves out,
//!   `None`, its table's default. With them, the checks that don't depend on a
//!   file's syntax: a name's and a net's form ([`Name`], [`Net`]), a ratio
//!   whose denominator is 0 as written ([`Ratio::new`]) or isn't positive as
//!   read from the parameters ([`Ratio::read`]), a `ledare.MosfetSize` as the
//!   four sizes ([`MosfetSize`]) and its `copies` ([`MosfetSize::copies`]), and
//!   a dummy switch's size from its switch's ([`dummy_switch_size`]). Once a
//!   module's connections are on their nets, a net's one name: a dotted name a
//!   connection's, the first of its net's ([`dotted_net_problem`]), and a net
//!   asked for by another connection on it refused with the name to write
//!   ([`connection_on_net`], [`on_the_net`]).
//! - **The matches** over the declarations' intents ([`word_of`]) and over
//!   the devices' kinds ([`DeviceWord::of`]), with an arm for each and no
//!   `_`, which give each its word: a case or a kind that
//!   declarations.proto gains fails to compile until it has one
//!   (decisions.md, "Code that branches on a device's kind matches every
//!   kind, ...").
//!
//! The host's words are `#[starlark_module]` functions, whose names the
//! `starlark` crate's macro needs when it compiles, so the host can't look
//! its words up in the tables: its test holds them to the tables, every one
//! and no other but its own. [`words`] lists the tables' words for such a
//! test.

#![deny(missing_docs)]

mod devices;
mod dummy_switch_size;
mod groups;
mod intents;
mod keywords;
mod names;
mod nets;
mod parts;
mod ports;

pub use devices::{
    CAPACITOR, COPIES, CopiesRefused, DEVICE_WORDS, DIODE, DeviceWord, MosfetSize, NMOS, PMOS,
    RESISTOR, SIZE, Size, SizeDefault, SizeKeyword, SizeRefused, Sizes, Unset,
};
pub use dummy_switch_size::{
    DUMMY_SWITCH_SIZE, DummySizeRefused, SIZE_WORDS, SizeWord, dummy_switch_size,
};
pub use groups::{GEOMETRIC, GROUP_WORDS, GroupWord, Property};
pub use intents::{
    AGGRESSOR, AGING_CRITICAL, DIFFERENTIAL_PAIR, DUMMY_SWITCH, DenominatorNotPositive,
    FORWARD_BIASED, INTENT_WORDS, IntentWord, MINIMAL_MATCH, MIRRORED, MODERATE_MATCH, NetWord,
    PARASITIC_SYMMETRY, PRECISE_MATCH, PairWord, PresetWord, RESISTANCE_CRITICAL, Ratio, SENSITIVE,
    SPEED_CRITICAL, SYMMETRIC, aging_critical, dummy_switch, forward_biased, parasitic_symmetry,
    word_of,
};
pub use keywords::{DefaultValue, Keyword};
pub use names::{NAME_FORM, NET_FORM, Name, Net, NotOfItsForm, extracted_device_name};
pub use nets::{connection_on_net, dotted_net_problem, on_the_net};
pub use parts::{connection, instance, open_connection};
pub use ports::{BIAS, CLOCK, GROUND, INOUT, INP, OUT, PORT_GROUP, PORT_WORDS, PortWord, SUPPLY};

/// Every word of the tables: the ports', the devices', the sizes', the
/// intents' and the group properties', in that order, each in its table's.
pub fn words() -> impl Iterator<Item = &'static str> {
    PORT_WORDS
        .iter()
        .map(|word| word.word)
        .chain(DEVICE_WORDS.iter().map(|word| word.word))
        .chain(SIZE_WORDS.iter().map(|word| word.word))
        .chain(INTENT_WORDS.iter().map(|word| word.word))
        .chain(GROUP_WORDS.iter().map(|word| word.word))
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
