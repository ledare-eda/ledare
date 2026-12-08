// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The statements that a layout states, and the checks of them that the
//! routing lowering calls, as statements.py writes them (proposals/done/
//! lowering_in_rust.md, "Helpers outside the package"): what is wrong with
//! a statement as written (`stated_problem`), with one stated in a block
//! (`block_width_problem`, `block_same_metal_problem`, `spaced_from_shield`,
//! the routed problems) and with a shape drawn as its routing
//! (`generated_problem`); what a block's statements state (`single_nets`,
//! `single_vias`, `stated_two_cut_vias`, `cut_mode`); a schematic's MOSFETs
//! and a matched group's gates and shares of them under metal (`mosfets`,
//! `gates`, `shares`, `covered_area`) and the conductors on which those
//! shares are further apart than equal metal allows (`unequal_shares`);
//! and how a cell's shapes break the statements that shield a net
//! (`unshielded_columns`); and `Layout.state`'s check of statements against
//! the layout that they are stated of ([`state_problem`], the module
//! `state`), with the rows that a statement keeps clear ([`cleared_rows`]).
//! Canonical Rust, which layout.py, techniques.py, the routing's authoring
//! and the pictures call through `_core`.
//!
//! The checks read [`Stated`], records that mirror statements.py's, each
//! field typed and each word of a fixed set an enum, rather than
//! statements.proto's messages: the lowering decodes its request's
//! statements once ([`from_message`], with statements_messages.py's
//! refusals and then `stated_problem`'s) and reads typed values, and no
//! check reads the wire's form; a Rust front end that states records
//! writes their messages by [`to_message`], which reads back the same. A statement that `_core` reads of Python's
//! is as written ([`Written`]), each field the [`Value`] given, of any type,
//! which the written check ([`checked`]) reads where and as often as the
//! Python's did, a value of no type of the crate's through its caller's
//! own operations ([`Object`]), each of which may raise as Python's does
//! ([`Failure`]); it refuses a statement in the Python's words, and makes
//! the record of one that it passes, but of what the Python passes and no
//! record holds (an int past 64 bits, an order's layers that aren't strs,
//! a word's equal that is no str), which it refuses after the Python's
//! checks. A record's own check and text are its written form's
//! ([`written`]), its text its Python class's `__str__`. The checks of a
//! statement against others read the records of those that type, and
//! compare their values as the caller's do (`block_width_problem_by`,
//! `spaced_from_shield_by`).
//!
//! Each gives what the Python gives, in its order: sets sorted where the
//! Python sorts them, dicts in their order of insertion, and the first of
//! equal keys where the Python's `max` takes it. Python's `str.isspace` and
//! `strip` read the Unicode spaces that it does (`blank`). Where Python
//! raised, on any value that a caller can give, a `checked_` function
//! answers its exception, and the function of its name, which the lowering
//! calls on what its request holds, panics in its words.
//!
//! Of another net's column between a shielded column and its shield whose
//! net's name or layer's holds a space, which a circuit's validation
//! refuses of a net, the shields' check refuses the cell, a `LayoutError`
//! in its own words (`with_a_space`).

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

use circuit_rust_proto::ledare::{
    MatchGroup, Module, Mosfet, Netlist, device, intent, match_group, module, port,
};
use devices::Error as DrawError;
use devices::primitives::{Stack, via};
use geometry::{Rect, union_area};
use ledare_literals::quoted;
use num_bigint::{BigInt, BigUint, Sign};
use num_integer::Integer;
use num_traits::{ToPrimitive, Zero};
use python_format::{format_g, format_general, true_divide};
use spacing::Shape;
use statements_rust_proto::ledare as messages;
use statements_rust_proto::ledare::{cut_choices, ordered, same_metal, statement, two_cuts};
use tech::{Error, Tech};

mod state;

pub use state::{
    Given, Kind, Layout, NoRows, Raised, Raising, Row, RowKind, Said, Typed, cleared_rows,
    images_problem, state_problem, state_problem_but_images, stating, stating_but_images,
};

/// The conductors over a gate that the matching test's same metal reads,
/// each a layer of its own (`COVERING`).
pub const COVERING: [&str; 7] = ["li", "m1", "m2", "m3", "m4", "m5", "capm"];

/// The conductors below the metals that GF180MCU's MP.10, "no unrelated
/// conductors", counts over or under a matched device's gates where they
/// are a net's, as the matching test reads them (its `UNDER_METALS`):
/// diffusion, taps and poly (`UNDER_COVERING`). A channel's own diffusion
/// has no net, nor has a resistor's body, so neither counts.
pub const UNDER_COVERING: [&str; 3] = ["diff", "tap", "poly"];

/// Whether a shape on `layer` of `net` counts over a matched member's
/// gates (`counts_over_gate`): one predicate for the routing lowering's
/// keep-off before its solve and at its drawing, and for `finish`'s check
/// of the same metal (matched_gates.rs's `covered_gates`). Under the same
/// metal, `own` None, every shape on a conductor of [`COVERING`], of any
/// net, the members' own included, as the matching test's same metal reads
/// them. Under no unrelated conductors, a shape of a net other than the
/// member's own nets, `own`, on a conductor of `COVERING`, or of
/// [`UNDER_COVERING`] where it has a net, as the matching test's MP.10
/// reads them: metal of no net, as a fill's, is another net's.
pub fn counts_over_gate(layer: &str, net: &str, own: Option<&BTreeSet<String>>) -> bool {
    match own {
        None => COVERING.contains(&layer),
        Some(own) => {
            (COVERING.contains(&layer) || (UNDER_COVERING.contains(&layer) && !net.is_empty()))
                && !own.contains(net)
        }
    }
}

/// A matched group of a block that the layout's rows of cells place, as a
/// statement names it by its members' paths (`PlacedGroup`), from the
/// rows' record of it (placed.proto's `MatchedGroup`): its name as the
/// matching test names it, "XC:M1/M2"; every member by its path, MOSFET or
/// not; its MOSFET members; and whether it asks for no unrelated conductors
/// and for the same metal over their gates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedGroup {
    pub group: String,
    pub members: Vec<String>,
    pub mosfets: Vec<String>,
    pub no_unrelated_conductors: bool,
    pub equal_metal_coverage: bool,
}

/// Whether `member` names a device by its path, the instances from the
/// stating layout's own cell joined by "/" and ending in the device, of a
/// block that the layout's rows of cells place ("XC/M1", "X1/X3/M3"), as a
/// statement of the same metal or a waiver of a group's keep-off names a
/// placed block's group (`by_path`): a name that holds a "/", which no
/// device's name of a module's does. A layout's own devices, its subcells'
/// among them, are named by their bare names.
pub fn by_path(member: &str) -> bool {
    member.contains('/')
}

/// Why `statement`, a statement of the same metal or a waiver of a matched
/// group's keep-off, can't be stated of block `name`, whose schematic's
/// module is `module`, finished where `frozen`, whose rows of cells place
/// the blocks whose matched groups are `groups` (`Rows.matched_groups`),
/// stated in the drawing of a subcell, a cut of the block's circuit, where
/// `cut`, which its caller says, never inferred from the members; None if it
/// can be, and for a statement of another kind (`matched_statement_problem`).
/// The one check of a statement's members for the routing lowering and for
/// `Layout.state`, so that the two never disagree. A statement names one
/// group whole, its members in any order, but a cut's of the same metal at
/// coverage "none", which may name part of one ([`block_same_metal_problem`]):
///
/// - **By bare names**, the layout's own devices, a subcell's among them:
///   of the same metal, [`block_same_metal_problem`]'s; of a waiver, that
///   they aren't all the members of one of `module`'s matched groups that
///   asks for no unrelated conductors.
/// - **By paths** ([`by_path`]), a placed block's group, its members
///   compared with each group's by their whole set, as written in its
///   record (`MatchedGroup.members`): of the same metal, `name` finished, a
///   member that is no MOSFET of a placed block's group, members that
///   aren't all of one, or one that doesn't ask for the same metal; of a
///   waiver, members that aren't all of one that asks for no unrelated
///   conductors.
/// - **Both**, refused: a group is one module's, the layout's own or one
///   placed block's, as groups are module-local.
pub fn matched_statement_problem(
    module: &Module,
    name: &str,
    frozen: bool,
    statement: &Stated,
    groups: &[PlacedGroup],
    cut: bool,
) -> Option<String> {
    let members = match statement {
        Stated::SameMetal(same) => &same.members,
        Stated::AllowUnrelatedConductors(waiver) => &waiver.members,
        _ => return None,
    };
    let paths: Vec<&str> = members
        .iter()
        .filter(|m| by_path(m))
        .map(String::as_str)
        .collect();
    let bare: Vec<&str> = members
        .iter()
        .filter(|m| !by_path(m))
        .map(String::as_str)
        .collect();
    if !paths.is_empty() && !bare.is_empty() {
        return Some(format!(
            "{statement}: names {} by their names and {} by their paths, where a matched group \
             is one block's, the layout's own devices by their names or one placed block's by \
             their paths",
            bare.join(" and "),
            paths.join(" and ")
        ));
    }
    let listed = |asking: Vec<&str>| {
        if asking.is_empty() {
            "none".to_string()
        } else {
            asking.join(", ")
        }
    };
    let set: BTreeSet<&str> = members.iter().map(String::as_str).collect();
    let whole = |of: &[String]| of.iter().map(String::as_str).collect::<BTreeSet<_>>() == set;
    match statement {
        Stated::SameMetal(same) if paths.is_empty() => {
            block_same_metal_problem(module, name, frozen, same, cut)
        }
        Stated::AllowUnrelatedConductors(_) if paths.is_empty() => {
            let asks = match_group::Geometry::NO_UNRELATED_CONDUCTORS as i32;
            let asking: Vec<&MatchGroup> = netlist(module)
                .intents
                .iter()
                .filter_map(|i| match &i.kind {
                    Some(intent::Kind::Match(group)) => Some(&**group),
                    _ => None,
                })
                .filter(|g| g.geometry.iter().any(|k| k.to_i32() == asks))
                .collect();
            if asking.iter().any(|g| whole(&g.members)) {
                return None;
            }
            let named: Vec<String> = asking.iter().map(|g| g.members.join("/")).collect();
            Some(format!(
                "{statement}: its devices aren't all the members of one matched group of \
                 {name}'s that asks for no unrelated conductors (those that do: {})",
                listed(named.iter().map(String::as_str).collect())
            ))
        }
        Stated::AllowUnrelatedConductors(_) => {
            let asking: Vec<&PlacedGroup> = groups
                .iter()
                .filter(|g| g.no_unrelated_conductors)
                .collect();
            if asking.iter().any(|g| whole(&g.members)) {
                return None;
            }
            Some(format!(
                "{statement}: its devices aren't all the members of one matched group of a block \
                 that the rows of cells place that asks for no unrelated conductors (those that \
                 do: {})",
                listed(asking.iter().map(|g| g.group.as_str()).collect())
            ))
        }
        Stated::SameMetal(same) => {
            if frozen {
                return Some(format!("{statement}: {name} is finished"));
            }
            let unknown: Vec<&str> = same
                .members
                .iter()
                .filter(|m| !groups.iter().any(|g| g.mosfets.contains(m)))
                .map(String::as_str)
                .collect();
            if !unknown.is_empty() {
                let are = if unknown.len() == 1 {
                    "is not a MOSFET"
                } else {
                    "are not MOSFETs"
                };
                return Some(format!(
                    "{statement}: {} {are} of a block that the rows of cells place",
                    unknown.join(" and ")
                ));
            }
            let found: Vec<&PlacedGroup> = groups.iter().filter(|g| whole(&g.members)).collect();
            if found.is_empty() {
                let asking = groups
                    .iter()
                    .filter(|g| g.equal_metal_coverage)
                    .map(|g| g.group.as_str())
                    .collect();
                return Some(format!(
                    "{statement}: {} aren't a matched group of a block that the rows of cells \
                     place, whose intent it serves (those that ask for the same metal: {})",
                    same.members.join(" and "),
                    listed(asking)
                ));
            }
            if !found.iter().any(|g| g.equal_metal_coverage) {
                return Some(format!(
                    "{statement}: the group {} doesn't ask for the same metal \
                     (EqualMetalCoverage, which the moderate and precise presets include), the \
                     intent that it serves",
                    found[0].group
                ));
            }
            None
        }
        _ => None,
    }
}

/// The matching test's tolerance of the same metal, in parts of 10,000
/// (`EQUAL_METAL_PARTS`), which the routing lowering's rows compute in whole
/// numbers.
pub const EQUAL_METAL_PARTS: i64 = 100;

/// The matching test's tolerance of the same metal: the members' shares of
/// their gate area under each conductor within this of each other
/// (`EQUAL_METAL`), `EQUAL_METAL_PARTS` as a fraction, the same float as
/// 0.01.
pub const EQUAL_METAL: f64 = EQUAL_METAL_PARTS as f64 / 10_000.0;

/// `net`'s columns flanked by `by`'s (`Shielded`).
///
/// Mirrored: `ledare.layout.statements.Shielded`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shielded {
    pub net: String,
    pub by: String,
}

/// Native rows over which no other net's metal crosses (`Cleared`).
///
/// Mirrored: `ledare.layout.statements.Cleared`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cleared {
    pub rows: Vec<String>,
}

/// Gaps between native rows held equal, each by the row above it and the
/// row below it (`Alike`).
///
/// Mirrored: `ledare.layout.statements.Alike`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Alike {
    pub gaps: Vec<(String, String)>,
    pub why: String,
}

/// Two sets of nets kept `times` each metal's least spacing apart
/// (`Spaced`).
///
/// Mirrored: `ledare.layout.statements.Spaced`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spaced {
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub times: i64,
}

/// Nets' wires drawn `nm` wide, on every metal from "m2" up or on `layers`
/// (`Widened`).
///
/// Mirrored: `ledare.layout.statements.Widened`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Widened {
    pub nets: Vec<String>,
    pub nm: i64,
    pub layers: Vec<String>,
}

/// How a statement of the same metal holds it: no metal over any member's
/// gate, or the members' shares alike (the old statements.py's `COVERAGES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Coverage {
    Nothing,
    Equal,
}

impl Coverage {
    pub fn word(self) -> &'static str {
        match self {
            Coverage::Nothing => "none",
            Coverage::Equal => "equal",
        }
    }
}

/// The same metal over matched devices' gates (`SameMetal`).
///
/// Mirrored: `ledare.layout.statements.SameMetal`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SameMetal {
    pub members: Vec<String>,
    pub coverage: Coverage,
}

/// Nets whose connections keep single cuts, or the vias `at` of them
/// (`SingleCuts`).
///
/// Mirrored: `ledare.layout.statements.SingleCuts`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SingleCuts {
    pub nets: Vec<String>,
    pub why: String,
    pub at: Vec<String>,
}

/// The axis along which a via's two cuts stand (`TwoCuts.along`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn word(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
        }
    }
}

/// Vias whose cuts stand two side by side along `along` (`TwoCuts`).
///
/// Mirrored: `ledare.layout.statements.TwoCuts`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TwoCuts {
    pub at: Vec<String>,
    pub along: Axis,
}

/// The modes of the cuts' choice (the old statements.py's `CUT_MODES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Auto,
    Heuristic,
}

impl Mode {
    pub fn word(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Heuristic => "heuristic",
        }
    }
}

/// How the lowering chooses its vias' cuts (`CutChoices`).
///
/// Mirrored: `ledare.layout.statements.CutChoices`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutChoices {
    pub mode: Mode,
}

/// The six statements that keep one of G13's minima (`RELAXATIONS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relaxed {
    LeastWidths,
    NoEndPads,
    NoNotchFill,
    LeastEndCaps,
    LeastEnclosures,
    LeastSpaces,
}

impl Relaxed {
    /// The name that a block states it by, its class's `__str__`'s.
    pub fn name(self) -> &'static str {
        match self {
            Relaxed::LeastWidths => "least_widths",
            Relaxed::NoEndPads => "no_end_pads",
            Relaxed::NoNotchFill => "no_notch_fill",
            Relaxed::LeastEndCaps => "least_end_caps",
            Relaxed::LeastEnclosures => "least_enclosures",
            Relaxed::LeastSpaces => "least_spaces",
        }
    }
}

/// Nets and metal layers that keep one of G13's minima for `why`
/// (`LeastWidths`, `NoEndPads`, ..., `LeastSpaces`).
///
/// Mirrored: `ledare.layout.statements.LeastWidths`.
/// Mirrored: `ledare.layout.statements.NoEndPads`.
/// Mirrored: `ledare.layout.statements.NoNotchFill`.
/// Mirrored: `ledare.layout.statements.LeastEndCaps`.
/// Mirrored: `ledare.layout.statements.LeastEnclosures`.
/// Mirrored: `ledare.layout.statements.LeastSpaces`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Relaxation {
    pub kind: Relaxed,
    pub nets: Vec<String>,
    pub layers: Vec<String>,
    pub why: String,
    /// A `NoEndPads`'s routing vias, by name, whose cuts alone it covers;
    /// empty for every cut, and for every other kind.
    pub at: Vec<String>,
}

impl Relaxation {
    /// Whether the pair of nets `a` and `b` on `layer` may stand at the
    /// least space by this statement, a `LeastSpaces` (`covers`).
    pub fn covers(&self, a: &str, b: &str, layer: &str) -> bool {
        let nets = self.nets.is_empty() || self.nets.iter().any(|n| n == a || n == b);
        nets && (self.layers.is_empty() || self.layers.iter().any(|l| l == layer))
    }
}

/// Matched devices whose cuts keep their least enclosures
/// (`NoMatchedEnclosures`).
///
/// Mirrored: `ledare.layout.statements.NoMatchedEnclosures`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoMatchedEnclosures {
    pub devices: Vec<String>,
    pub why: String,
}

/// The relations of an order (the old statements.py's `RELATIONS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
    LeftOf,
    RightOf,
    Below,
    Above,
}

impl Relation {
    pub fn word(self) -> &'static str {
        match self {
            Relation::LeftOf => "left of",
            Relation::RightOf => "right of",
            Relation::Below => "below",
            Relation::Above => "above",
        }
    }
}

/// An order between two objects of the routing (`Ordered`).
///
/// Mirrored: `ledare.layout.statements.Ordered`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ordered {
    pub first: String,
    pub second: String,
    pub relation: Relation,
    pub layers: Vec<String>,
}

/// The side of a shape of `other` that the pads of via `via` on `layer`
/// stand on, `via` `relation` `other` (`Sided`): the value of the
/// lowering's choice of a larger pad's side, which holds each of those
/// pads apart from `other`'s shapes on `layer`, and on each layer that the
/// rules keep a space from it, on that side: of the shapes drawn before
/// the routing that `other` holds, the one at place `shape` among them,
/// row by row and then by their rectangles' left, bottom and right edges,
/// which no offsets of the rows change (assembly.rs's `held_shapes`),
/// where it holds several there; else each.
///
/// Mirrored: `ledare.layout.statements.Sided`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sided {
    pub via: String,
    pub other: String,
    pub relation: Relation,
    pub layer: String,
    pub shape: Option<i64>,
}

/// A matched group over whose gates other nets' conductors are allowed
/// (`AllowUnrelatedConductors`).
///
/// Mirrored: `ledare.layout.statements.AllowUnrelatedConductors`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AllowUnrelatedConductors {
    pub members: Vec<String>,
    pub why: String,
}

/// What a layout states (`Stated`), each kind statements.py's class.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stated {
    Shielded(Shielded),
    Cleared(Cleared),
    Alike(Alike),
    Spaced(Spaced),
    Widened(Widened),
    SameMetal(SameMetal),
    SingleCuts(SingleCuts),
    Relaxation(Relaxation),
    NoMatchedEnclosures(NoMatchedEnclosures),
    AllowUnrelatedConductors(AllowUnrelatedConductors),
    Ordered(Ordered),
    TwoCuts(TwoCuts),
    CutChoices(CutChoices),
    Sided(Sided),
}

/// A field's value as Python holds it, which only a statement's written
/// check and text read ([`Written`]), as statements.py reads it: a str, an
/// int of int's own within 64 bits, a bool apart from it (as `type(value)
/// is int` tells them apart), a tuple and a list of values, which a typed
/// record's text reads, and any other as its caller holds it
/// ([`Object`]), a tuple, a set or an int past 64 bits among them, read
/// where the Python read it. Iterating a str gives its characters, each a
/// str; an int or a bool isn't iterable and has no length.
#[derive(Clone, Debug)]
pub enum Value {
    Str(Text),
    Int(i64),
    Bool(bool),
    Tuple(Vec<Value>),
    List(Vec<Value>),
    Object(Rc<dyn Object>),
}

/// A str's text, and the object of its caller's that holds it, where its
/// caller gave it: a call of Python's that a check makes on the value takes
/// that object itself, as the Python's check passed it, not a copy. Equal
/// where the texts are.
#[derive(Clone, Debug)]
pub struct Text {
    pub text: String,
    pub given: Option<Rc<dyn Object>>,
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl From<String> for Text {
    fn from(text: String) -> Text {
        Text { text, given: None }
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        text.to_string().into()
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.text == other.text
    }
}

/// A value that its caller holds, of which a check asks Python's
/// operations only where the Python's check asked them, in its order: each
/// may raise what Python's operation raises (`Failure::Raised`).
pub trait Object: fmt::Debug {
    /// `quoted(value)`.
    fn repr(&self) -> Result<String, Failure>;
    /// `format(value, "")`, as an f-string writes it.
    fn text(&self) -> Result<String, Failure>;
    /// `bool(value)`.
    fn truthy(&self) -> Result<bool, Failure>;
    /// `iter(value)`, its items read as they come.
    fn items(&self) -> Result<Items<'_>, Failure>;
    /// `len(value)`.
    fn length(&self) -> Result<usize, Failure>;
    /// Of a str, whether it is no name, as `form` reads it.
    fn blank(&self, form: Blank) -> Result<bool, Failure>;
    /// `word == value`, as `value in (word, ...)` compares it.
    fn is_word(&self, word: &str) -> Result<bool, Failure>;
    /// `value == other`, or, `reflected`, `other == value`.
    fn equals(&self, other: &Value, reflected: bool) -> Result<bool, Failure>;
    /// `len(set(value))`.
    fn distinct(&self) -> Result<usize, Failure>;
    /// `sorted(set(first) & set(second))`, of two values of which it is
    /// one.
    fn common(&self, first: &Value, second: &Value) -> Result<Vec<Value>, Failure>;
    /// `sorted({v for v in value if value.count(v) > 1})`, or, `listed`,
    /// `sorted({str(v) for v in value if list(value).count(v) > 1})`.
    fn twice(&self, listed: bool) -> Result<Vec<Value>, Failure>;
    /// `type(value).__name__`, as Python's TypeErrors name it.
    fn type_name(&self) -> Result<String, Failure>;
    /// Its contents, where it is a str (`isinstance(value, str)`) and they
    /// are UTF-8.
    fn str(&self) -> Option<&str>;
    /// `isinstance(value, tuple)`.
    fn is_tuple(&self) -> bool;
    /// Where it is an int of int's own, past 64 bits: whether it is less
    /// than 0.
    fn wide(&self) -> Option<bool>;
    /// Itself, for its caller to know again (`equals`, `common`).
    fn as_any(&self) -> &dyn Any;
}

/// How a check of the Python's tells that a str `n` names nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blank {
    /// `not n or n.isspace()`.
    Spaces,
    /// `not n.strip()`.
    Stripped,
}

/// A value's items as they come, each read or what reading it raised.
pub type Items<'a> = Box<dyn Iterator<Item = Result<Value, Failure>> + 'a>;

/// What Python raises where a statement's check or text reads its values:
/// a TypeError of a value that the crate holds, an int or a bool iterated
/// or measured, or a ValueError of an unpacking, in Python's words; or
/// what an [`Object`]'s operation raised, which its caller keeps and
/// raises again. None is ever dropped.
pub enum Failure {
    Type(String),
    /// A ValueError, in Python's words: a gap that unpacks to other than
    /// its two rows.
    Value(String),
    Raised(Box<dyn Any>),
}

impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string())
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Type(words) => write!(f, "TypeError: {words}"),
            Failure::Value(words) => write!(f, "ValueError: {words}"),
            Failure::Raised(_) => f.write_str("an exception of a value's own"),
        }
    }
}

impl Value {
    /// A tuple of strs, as a typed record's field is written.
    pub fn tuple(items: &[String]) -> Value {
        Value::Tuple(
            items
                .iter()
                .map(|item| Value::Str(item.clone().into()))
                .collect(),
        )
    }

    /// The value as Python's repr writes it.
    pub fn repr(&self) -> Result<String, Failure> {
        let join = |items: &[Value]| -> Result<String, Failure> {
            Ok(items
                .iter()
                .map(Value::repr)
                .collect::<Result<Vec<_>, _>>()?
                .join(", "))
        };
        Ok(match self {
            Value::Str(text) => quoted(text),
            Value::Int(n) => n.to_string(),
            Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
            Value::Tuple(items) if items.len() == 1 => format!("({},)", join(items)?),
            Value::Tuple(items) => format!("({})", join(items)?),
            Value::List(items) => format!("[{}]", join(items)?),
            Value::Object(o) => o.repr()?,
        })
    }

    /// The value as an f-string writes it: a str's text, an object's own,
    /// and any other's repr.
    pub fn text(&self) -> Result<String, Failure> {
        match self {
            Value::Str(text) => Ok(text.to_string()),
            Value::Object(o) => o.text(),
            _ => self.repr(),
        }
    }

    /// Whether Python takes it for true.
    pub fn truthy(&self) -> Result<bool, Failure> {
        Ok(match self {
            Value::Str(text) => !text.is_empty(),
            Value::Int(n) => *n != 0,
            Value::Bool(b) => *b,
            Value::Tuple(items) | Value::List(items) => !items.is_empty(),
            Value::Object(o) => o.truthy()?,
        })
    }

    /// Its items, as Python iterates it; a TypeError where it isn't
    /// iterable.
    pub fn items(&self) -> Result<Items<'_>, Failure> {
        match self {
            Value::Str(text) => Ok(Box::new(
                text.chars().map(|c| Ok(Value::Str(String::from(c).into()))),
            )),
            Value::Tuple(items) | Value::List(items) => Ok(Box::new(items.iter().cloned().map(Ok))),
            Value::Object(o) => o.items(),
            Value::Int(_) | Value::Bool(_) => Err(Failure::Type(format!(
                "'{}' object is not iterable",
                self.kind()
            ))),
        }
    }

    /// Its length, as Python's `len` gives it; a TypeError where it has
    /// none.
    fn len(&self) -> Result<usize, Failure> {
        match self {
            Value::Str(text) => Ok(text.chars().count()),
            Value::Tuple(items) | Value::List(items) => Ok(items.len()),
            Value::Object(o) => o.length(),
            Value::Int(_) | Value::Bool(_) => Err(Failure::Type(format!(
                "object of type '{}' has no len()",
                self.kind()
            ))),
        }
    }

    /// The type's name of a value that the crate holds, as Python's
    /// TypeErrors write it.
    fn kind(&self) -> &'static str {
        match self {
            Value::Str(_) => "str",
            Value::Int(_) => "int",
            Value::Bool(_) => "bool",
            Value::Tuple(_) => "tuple",
            Value::List(_) => "list",
            Value::Object(_) => "object",
        }
    }

    /// The str, if it is one.
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            Value::Object(o) => o.str(),
            _ => None,
        }
    }

    /// The str, if it is one and not blank as `form` reads it, as the
    /// checks take a name: Python's `isinstance(value, str) and not (not
    /// value or value.isspace())`, or `... and value.strip()`, a str of
    /// str's own read as str reads it, of a subclass's by its own methods.
    fn name(&self, form: Blank) -> Result<Option<&str>, Failure> {
        let Some(text) = self.str() else {
            return Ok(None);
        };
        let blank = match self {
            Value::Object(o) => o.blank(form)?,
            _ => blank(text),
        };
        Ok((!blank).then_some(text))
    }

    /// Whether it is an int of int's own at least `least`, as Python's
    /// `type(value) is int and value >= least` takes it, past 64 bits too.
    fn whole(&self, least: i64) -> bool {
        match self {
            Value::Int(n) => *n >= least,
            Value::Object(o) => o.wide() == Some(false),
            _ => false,
        }
    }

    /// `isinstance(value, tuple)`.
    fn is_tuple(&self) -> bool {
        match self {
            Value::Tuple(_) => true,
            Value::Object(o) => o.is_tuple(),
            _ => false,
        }
    }

    /// Whether it is `word`, as `value in (word, ...)` finds it.
    fn is(&self, word: &str) -> Result<bool, Failure> {
        match self {
            Value::Str(text) => Ok(**text == *word),
            Value::Object(o) => o.is_word(word),
            _ => Ok(false),
        }
    }

    /// Python's `self == other`.
    fn equals(&self, other: &Value) -> Result<bool, Failure> {
        match (self, other) {
            (Value::Object(o), _) => o.equals(other, false),
            (_, Value::Object(o)) => o.equals(self, true),
            _ => Ok(self.same(other)),
        }
    }

    /// Python's `==` of two values that the crate holds, an object only
    /// itself.
    fn same(&self, other: &Value) -> bool {
        let number = |v: &Value| match v {
            Value::Int(n) => Some(*n),
            Value::Bool(b) => Some(i64::from(*b)),
            _ => None,
        };
        match (self, other) {
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Tuple(a), Value::Tuple(b)) | (Value::List(a), Value::List(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
            }
            (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
            _ => number(self).is_some_and(|n| number(other) == Some(n)),
        }
    }

    /// Its items' names, as `form` reads them, read up to the first that
    /// isn't one: None there, as Python's `any(not isinstance(n, str) or
    /// not n.strip() for n in value)` stops; a TypeError where it isn't
    /// iterable.
    fn names(&self, form: Blank) -> Result<Option<Vec<String>>, Failure> {
        let mut found = Vec::new();
        for item in self.items()? {
            match item?.name(form)? {
                Some(name) => found.push(name.to_string()),
                None => return Ok(None),
            }
        }
        Ok(Some(found))
    }

    /// A value of the crate's own as Python orders it, a str, or a tuple
    /// of strs, as the typed side holds them.
    fn key(&self) -> Vec<String> {
        match self {
            Value::Tuple(items) | Value::List(items) => items.iter().flat_map(Value::key).collect(),
            _ => vec![
                self.str()
                    .map_or_else(|| self.kind().to_string(), str::to_string),
            ],
        }
    }

    /// Its items, each once, sorted, as the crate's own values (`key`).
    fn sorted_set(items: impl IntoIterator<Item = Value>) -> Vec<Value> {
        let mut found: Vec<Value> = Vec::new();
        for item in items {
            if !found.iter().any(|known| known.same(&item)) {
                found.push(item);
            }
        }
        found.sort_by_key(Value::key);
        found
    }

    /// Python's `len(set(value))`.
    fn distinct(&self) -> Result<usize, Failure> {
        match self {
            Value::Object(o) => o.distinct(),
            _ => Ok(Value::sorted_set(self.items()?.collect::<Result<Vec<_>, _>>()?).len()),
        }
    }

    /// Python's `sorted(set(first) & set(second))`.
    fn common(first: &Value, second: &Value) -> Result<Vec<Value>, Failure> {
        match (first, second) {
            (Value::Object(o), _) | (_, Value::Object(o)) => o.common(first, second),
            _ => {
                let a: Vec<Value> = first.items()?.collect::<Result<_, _>>()?;
                let b: Vec<Value> = second.items()?.collect::<Result<_, _>>()?;
                let both = a.into_iter().filter(|x| b.iter().any(|y| x.same(y)));
                Ok(Value::sorted_set(both))
            }
        }
    }

    /// Python's `sorted({v for v in value if value.count(v) > 1})`, or,
    /// `listed`, `sorted({str(v) for v in value if list(value).count(v) >
    /// 1})`.
    fn twice(&self, listed: bool) -> Result<Vec<Value>, Failure> {
        if let Value::Object(o) = self {
            return o.twice(listed);
        }
        let items: Vec<Value> = self.items()?.collect::<Result<_, _>>()?;
        let mut again = Vec::new();
        for item in &items {
            if items.iter().filter(|other| other.same(item)).count() > 1 {
                again.push(if listed {
                    Value::Str(item.text()?.into())
                } else {
                    item.clone()
                });
            }
        }
        Ok(Value::sorted_set(again))
    }

    /// Python's `sep.join(items)`: a TypeError where one isn't a str.
    fn joined(items: &[Value], sep: &str) -> Result<String, Failure> {
        let mut found = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let Some(text) = item.str() else {
                let kind = match item {
                    Value::Object(o) => o.type_name()?,
                    _ => item.kind().to_string(),
                };
                return Err(Failure::Type(format!(
                    "sequence item {i}: expected str instance, {kind} found"
                )));
            };
            found.push(text);
        }
        Ok(found.join(sep))
    }

    /// Its items' strs, read up to the first that isn't one: None there;
    /// what iterating it raises where it raises.
    fn strs(&self) -> Result<Option<Vec<String>>, Failure> {
        let mut found = Vec::new();
        for item in self.items()? {
            match item?.str() {
                Some(text) => found.push(text.to_string()),
                None => return Ok(None),
            }
        }
        Ok(Some(found))
    }

    /// A str in double quotes, as `f'"{value}"'` writes it, any other value
    /// by its repr.
    fn quoted(&self) -> Result<String, Failure> {
        match self.str() {
            Some(_) => Ok(format!("\"{}\"", self.text()?)),
            None => self.repr(),
        }
    }

    /// Nets, or layers, as a block writes them (`_side_text`): each item
    /// `quoted`, one bare and more as a tuple; a TypeError where it isn't
    /// iterable.
    fn side_text(&self) -> Result<String, Failure> {
        let quoted = self
            .items()?
            .map(|item| item?.quoted())
            .collect::<Result<Vec<_>, _>>()?;
        Ok(match &quoted[..] {
            [one] => one.clone(),
            _ => format!("({})", quoted.join(", ")),
        })
    }
}

/// A statement as Python holds it (`Stated`), each field the [`Value`]
/// given, which a check may find of the wrong type: the written check
/// ([`written_problem`]) and the text (`text`) read it as statements.py
/// does, and [`typed`] makes the typed record of one that the check
/// passes. Each kind is statements.py's class, the six relaxations one, by
/// their kind.
///
/// Mirrored: `ledare.layout.statements.Stated`.
#[derive(Clone, Debug)]
pub enum Written {
    Shielded {
        net: Value,
        by: Value,
    },
    Cleared {
        rows: Value,
    },
    Alike {
        gaps: Value,
        why: Value,
    },
    Spaced {
        a: Value,
        b: Value,
        times: Value,
    },
    Widened {
        nets: Value,
        nm: Value,
        layers: Value,
    },
    SameMetal {
        members: Value,
        coverage: Value,
    },
    SingleCuts {
        nets: Value,
        why: Value,
        at: Value,
    },
    Relaxation {
        kind: Relaxed,
        nets: Value,
        layers: Value,
        why: Value,
        at: Value,
    },
    NoMatchedEnclosures {
        devices: Value,
        why: Value,
    },
    AllowUnrelatedConductors {
        members: Value,
        why: Value,
    },
    Ordered {
        first: Value,
        second: Value,
        relation: Value,
        layers: Value,
    },
    TwoCuts {
        at: Value,
        along: Value,
    },
    CutChoices {
        mode: Value,
    },
    Sided {
        via: Value,
        other: Value,
        relation: Value,
        layer: Value,
        /// None where Python holds None, the item's one shape.
        shape: Option<Value>,
    },
}

/// Python's `str.isspace` of one character: a Unicode space by its
/// category, Zs, or its bidirectional class, WS, B or S, which takes in the
/// information separators U+001C to U+001F that Rust's `is_whitespace`
/// leaves out.
fn space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Whether `text` is empty or spaces alone: Python's `not text or
/// text.isspace()`, and so `not text.strip()`.
fn blank(text: &str) -> bool {
    text.chars().all(space)
}

/// A length in nm as um, as statements.py's `_um` writes it.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// `um` of a length past 64 bits, a sum or a difference of two 64-bit
/// coordinates or the rules' widths.
fn um_wide(nm: i128) -> String {
    format_g(quotient(&BigInt::from(nm), &BigInt::from(1000)))
}

/// A rectangle's width and height, exact, past 64 bits too, as Python's
/// int.
fn extent(r: &Rect) -> (i128, i128) {
    (
        i128::from(r.x1) - i128::from(r.x0),
        i128::from(r.y1) - i128::from(r.y0),
    )
}

impl Written {
    /// Its kind, statements.py's class.
    pub fn kind(&self) -> Kind {
        match self {
            Written::Shielded { .. } => Kind::Shielded,
            Written::Cleared { .. } => Kind::Cleared,
            Written::Alike { .. } => Kind::Alike,
            Written::Spaced { .. } => Kind::Spaced,
            Written::Widened { .. } => Kind::Widened,
            Written::SameMetal { .. } => Kind::SameMetal,
            Written::SingleCuts { .. } => Kind::SingleCuts,
            Written::Relaxation { kind, .. } => Kind::Relaxation(*kind),
            Written::NoMatchedEnclosures { .. } => Kind::NoMatchedEnclosures,
            Written::AllowUnrelatedConductors { .. } => Kind::AllowUnrelatedConductors,
            Written::Ordered { .. } => Kind::Ordered,
            Written::TwoCuts { .. } => Kind::TwoCuts,
            Written::CutChoices { .. } => Kind::CutChoices,
            Written::Sided { .. } => Kind::Sided,
        }
    }

    /// Its values, in its class's fields' order, as the dataclass compares
    /// them: a NoEndPads's vias (`at`) last, the other relaxations having
    /// none; and a Sided's shape, None where Python holds None.
    pub fn values(&self) -> Vec<Option<&Value>> {
        match self {
            Written::Shielded { net, by } => vec![Some(net), Some(by)],
            Written::Cleared { rows } => vec![Some(rows)],
            Written::Alike { gaps, why } => vec![Some(gaps), Some(why)],
            Written::Spaced { a, b, times } => vec![Some(a), Some(b), Some(times)],
            Written::Widened { nets, nm, layers } => vec![Some(nets), Some(nm), Some(layers)],
            Written::SameMetal { members, coverage } => vec![Some(members), Some(coverage)],
            Written::SingleCuts { nets, why, at } => vec![Some(nets), Some(why), Some(at)],
            Written::Relaxation {
                kind,
                nets,
                layers,
                why,
                at,
            } => {
                let mut found = vec![Some(nets), Some(layers), Some(why)];
                if *kind == Relaxed::NoEndPads {
                    found.push(Some(at));
                }
                found
            }
            Written::NoMatchedEnclosures { devices, why } => vec![Some(devices), Some(why)],
            Written::AllowUnrelatedConductors { members, why } => vec![Some(members), Some(why)],
            Written::Ordered {
                first,
                second,
                relation,
                layers,
            } => vec![Some(first), Some(second), Some(relation), Some(layers)],
            Written::TwoCuts { at, along } => vec![Some(at), Some(along)],
            Written::CutChoices { mode } => vec![Some(mode)],
            Written::Sided {
                via,
                other,
                relation,
                layer,
                shape,
            } => vec![
                Some(via),
                Some(other),
                Some(relation),
                Some(layer),
                shape.as_ref(),
            ],
        }
    }

    /// The statement's text, as its class's `__str__` writes it, of any
    /// values; what Python raises where it reads one, a TypeError where it
    /// iterates one that isn't iterable.
    pub fn text(&self) -> Result<String, Failure> {
        // A field that the text writes only where it is true, its side
        // text between `before` and `after`.
        let given = |value: &Value, before: &str, after: &str| -> Result<String, Failure> {
            Ok(if value.truthy()? {
                format!("{before}{}{after}", value.side_text()?)
            } else {
                String::new()
            })
        };
        let each = |value: &Value,
                    write: fn(&Value) -> Result<String, Failure>|
         -> Result<Vec<String>, Failure> {
            value.items()?.map(|item| write(&item?)).collect()
        };
        Ok(match self {
            Written::Shielded { net, by } => {
                format!("shield(\"{}\", by=\"{}\")", net.text()?, by.text()?)
            }
            Written::Cleared { rows } => {
                let rows = each(rows, |row| Ok(format!("\"{}\"", row.text()?)))?;
                format!("clear({})", rows.join(", "))
            }
            Written::Alike { gaps, why } => {
                let gaps = each(gaps, Value::repr)?;
                format!("alike({}, why={})", gaps.join(", "), why.repr()?)
            }
            Written::Spaced { a, b, times } => format!(
                "spacing({}, {}, times={})",
                a.side_text()?,
                b.side_text()?,
                times.text()?
            ),
            Written::Widened { nets, nm, layers } => {
                let layers = given(layers, ", layers=", "")?;
                format!("width({}, {}{layers})", nets.side_text()?, nm.repr()?)
            }
            Written::SameMetal { members, coverage } => {
                let names = each(members, Value::quoted)?;
                format!(
                    "same_metal({}, coverage={})",
                    names.join(", "),
                    coverage.quoted()?
                )
            }
            Written::SingleCuts { nets, why, at } => {
                let at = given(at, ", at=", "")?;
                format!(
                    "single_cuts({}{at}, why={})",
                    nets.side_text()?,
                    why.repr()?
                )
            }
            Written::Relaxation {
                kind,
                nets,
                layers,
                why,
                at,
            } => {
                let nets = given(nets, "nets=", ", ")?;
                // A cap is poly: least_end_caps writes no layers.
                let layers = if *kind == Relaxed::LeastEndCaps {
                    String::new()
                } else {
                    given(layers, "layers=", ", ")?
                };
                let at = given(at, "at=", ", ")?;
                format!("{}({nets}{layers}{at}why={})", kind.name(), why.repr()?)
            }
            Written::NoMatchedEnclosures { devices, why } => format!(
                "no_matched_enclosures({}why={})",
                given(devices, "", ", ")?,
                why.repr()?
            ),
            Written::AllowUnrelatedConductors { members, why } => {
                let members = each(members, |m| Ok(format!("{}, ", m.repr()?)))?;
                format!(
                    "allow_unrelated_conductors({}why={})",
                    members.concat(),
                    why.repr()?
                )
            }
            Written::Ordered {
                first,
                second,
                relation,
                layers,
            } => {
                let layers = if layers.truthy()? {
                    format!(", layers={}", layers.repr()?)
                } else {
                    String::new()
                };
                format!(
                    "order({}, {}, {}{layers})",
                    first.repr()?,
                    second.repr()?,
                    relation.repr()?
                )
            }
            Written::TwoCuts { at, along } => {
                format!("two_cuts(at={}, along={})", at.side_text()?, along.repr()?)
            }
            Written::CutChoices { mode } => format!("cut_choices({})", mode.repr()?),
            Written::Sided {
                via,
                other,
                relation,
                layer,
                shape,
            } => {
                let shape = match shape {
                    Some(shape) => format!(", shape={}", shape.repr()?),
                    None => String::new(),
                };
                format!(
                    "side({}, {}, {}, layer={}{shape})",
                    via.repr()?,
                    other.repr()?,
                    relation.repr()?,
                    layer.repr()?
                )
            }
        })
    }
}

impl fmt::Display for Stated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A typed record's sequences are tuples, which its text iterates.
        f.write_str(&written(self).text().map_err(|_| fmt::Error)?)
    }
}

impl fmt::Display for Shielded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Shielded(self.clone()).fmt(f)
    }
}

impl fmt::Display for Cleared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Cleared(self.clone()).fmt(f)
    }
}

impl fmt::Display for Alike {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Alike(self.clone()).fmt(f)
    }
}

impl fmt::Display for Spaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Spaced(self.clone()).fmt(f)
    }
}

impl fmt::Display for Widened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Widened(self.clone()).fmt(f)
    }
}

impl fmt::Display for SameMetal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::SameMetal(self.clone()).fmt(f)
    }
}

impl fmt::Display for SingleCuts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::SingleCuts(self.clone()).fmt(f)
    }
}

impl fmt::Display for TwoCuts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::TwoCuts(self.clone()).fmt(f)
    }
}

impl fmt::Display for CutChoices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::CutChoices(*self).fmt(f)
    }
}

impl fmt::Display for Relaxation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Relaxation(self.clone()).fmt(f)
    }
}

impl fmt::Display for NoMatchedEnclosures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::NoMatchedEnclosures(self.clone()).fmt(f)
    }
}

impl fmt::Display for Ordered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Ordered(self.clone()).fmt(f)
    }
}

impl fmt::Display for Sided {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::Sided(self.clone()).fmt(f)
    }
}

impl fmt::Display for AllowUnrelatedConductors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Stated::AllowUnrelatedConductors(self.clone()).fmt(f)
    }
}

/// `statement` as Python holds it, each sequence a tuple and each word of
/// a fixed set a str.
pub fn written(statement: &Stated) -> Written {
    let s = |text: &str| Value::Str(text.into());
    let t = Value::tuple;
    match statement {
        Stated::Shielded(x) => Written::Shielded {
            net: s(&x.net),
            by: s(&x.by),
        },
        Stated::Cleared(x) => Written::Cleared { rows: t(&x.rows) },
        Stated::Alike(x) => Written::Alike {
            gaps: Value::Tuple(
                x.gaps
                    .iter()
                    .map(|(upper, lower)| Value::Tuple(vec![s(upper), s(lower)]))
                    .collect(),
            ),
            why: s(&x.why),
        },
        Stated::Spaced(x) => Written::Spaced {
            a: t(&x.a),
            b: t(&x.b),
            times: Value::Int(x.times),
        },
        Stated::Widened(x) => Written::Widened {
            nets: t(&x.nets),
            nm: Value::Int(x.nm),
            layers: t(&x.layers),
        },
        Stated::SameMetal(x) => Written::SameMetal {
            members: t(&x.members),
            coverage: s(x.coverage.word()),
        },
        Stated::SingleCuts(x) => Written::SingleCuts {
            nets: t(&x.nets),
            why: s(&x.why),
            at: t(&x.at),
        },
        Stated::Relaxation(x) => Written::Relaxation {
            kind: x.kind,
            nets: t(&x.nets),
            layers: t(&x.layers),
            why: s(&x.why),
            at: t(&x.at),
        },
        Stated::NoMatchedEnclosures(x) => Written::NoMatchedEnclosures {
            devices: t(&x.devices),
            why: s(&x.why),
        },
        Stated::AllowUnrelatedConductors(x) => Written::AllowUnrelatedConductors {
            members: t(&x.members),
            why: s(&x.why),
        },
        Stated::Ordered(x) => Written::Ordered {
            first: s(&x.first),
            second: s(&x.second),
            relation: s(x.relation.word()),
            layers: t(&x.layers),
        },
        Stated::TwoCuts(x) => Written::TwoCuts {
            at: t(&x.at),
            along: s(x.along.word()),
        },
        Stated::CutChoices(x) => Written::CutChoices {
            mode: s(x.mode.word()),
        },
        Stated::Sided(x) => Written::Sided {
            via: s(&x.via),
            other: s(&x.other),
            relation: s(x.relation.word()),
            layer: s(&x.layer),
            shape: x.shape.map(Value::Int),
        },
    }
}

/// The typed record of `statement`, or its refusal: the written check's
/// words where it refuses it, a TypeError's where it raises one. The check
/// refuses what passes Python's checks but no record holds, an int past
/// 64 bits among them, so that only a statement that it passes types.
pub fn typed(statement: &Written) -> Result<Stated, String> {
    match checked(statement) {
        Ok(Ok(Some(record))) => Ok(record),
        Ok(Ok(None)) => Err("a statement that no record holds".to_string()),
        Ok(Err(refusal)) => Err(refusal.of(statement).map_err(|f| f.to_string())?),
        Err(failure) => Err(failure.to_string()),
    }
}

/// Each side of a spacing or width as `_side` writes it: sorted, each
/// once.
fn side(items: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = items.iter().collect();
    set.into_iter().cloned().collect()
}

impl Spaced {
    /// `Spaced` with each set sorted, each net once, and the two sets in
    /// order (`spaced`, on strs).
    pub fn sorted(a: &[String], b: &[String], times: i64) -> Spaced {
        let side = |items: &[String]| -> Vec<String> {
            let set: BTreeSet<&String> = items.iter().collect();
            set.into_iter().cloned().collect()
        };
        let (a, b) = (side(a), side(b));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        Spaced { a, b, times }
    }
}

impl Widened {
    /// `Widened` with the nets, and `layers` where given, sorted, each once
    /// (`widened`, on strs).
    pub fn sorted(nets: &[String], nm: i64, layers: &[String]) -> Widened {
        let side = |items: &[String]| -> Vec<String> {
            let set: BTreeSet<&String> = items.iter().collect();
            set.into_iter().cloned().collect()
        };
        Widened {
            nets: side(nets),
            nm,
            layers: side(layers),
        }
    }
}

/// `Spaced::sorted`, by its Python name (`spaced`).
pub fn spaced(a: &[String], b: &[String], times: i64) -> Spaced {
    Spaced::sorted(a, b, times)
}

/// `Widened::sorted`, by its Python name (`widened`).
pub fn widened(nets: &[String], nm: i64, layers: &[String]) -> Widened {
    Widened::sorted(nets, nm, layers)
}

/// The statement that `message` holds: refused where its kind is unset or
/// an enum is UNSPECIFIED or unknown, naming the field, or where
/// `Layout.state` would refuse it, in `stated_problem`'s words, as
/// statements_messages.py's `statement_of_message` refuses them.
pub fn from_message(message: &messages::Statement) -> Result<Stated, String> {
    let found = statement_of(message)?;
    match stated_problem(&found) {
        Some(wrong) => Err(wrong),
        None => Ok(found),
    }
}

/// `statement` as its message, which [`from_message`] reads back as it
/// is: each field as the record holds it, an empty reason of a single cut
/// or a least enclosure set, as statements_messages.py writes a statement.
pub fn to_message(statement: &Stated) -> messages::Statement {
    use cell_rust_proto::ledare::RelaxationStatement;
    use parameters_rust_proto::ledare as parameters;
    let relation = |relation: Relation| match relation {
        Relation::LeftOf => ordered::Relation::LEFT_OF,
        Relation::RightOf => ordered::Relation::RIGHT_OF,
        Relation::Below => ordered::Relation::BELOW,
        Relation::Above => ordered::Relation::ABOVE,
    };
    let kind = match statement {
        Stated::Shielded(s) => statement::Kind::Shielded(Box::new(messages::Shielded {
            net: s.net.clone(),
            by: s.by.clone(),
            ..Default::default()
        })),
        Stated::Cleared(c) => statement::Kind::Cleared(Box::new(messages::Cleared {
            rows: c.rows.clone(),
            ..Default::default()
        })),
        Stated::Alike(a) => statement::Kind::Alike(Box::new(messages::Alike {
            gaps: a
                .gaps
                .iter()
                .map(|(upper, lower)| messages::AlikeGap {
                    upper: upper.clone(),
                    lower: lower.clone(),
                    ..Default::default()
                })
                .collect(),
            why: a.why.clone(),
            ..Default::default()
        })),
        Stated::Spaced(s) => statement::Kind::Spaced(Box::new(messages::Spaced {
            a: s.a.clone(),
            b: s.b.clone(),
            times: s.times,
            ..Default::default()
        })),
        Stated::Widened(w) => statement::Kind::Widened(Box::new(messages::Widened {
            nets: w.nets.clone(),
            nm: w.nm,
            layers: w.layers.clone(),
            ..Default::default()
        })),
        Stated::SameMetal(s) => statement::Kind::SameMetal(Box::new(messages::SameMetal {
            members: s.members.clone(),
            coverage: match s.coverage {
                Coverage::Nothing => same_metal::Coverage::NONE,
                Coverage::Equal => same_metal::Coverage::EQUAL,
            }
            .into(),
            ..Default::default()
        })),
        Stated::SingleCuts(c) => statement::Kind::SingleCuts(Box::new(parameters::SingleCuts {
            nets: c.nets.clone(),
            why: Some(c.why.clone()),
            at: c.at.clone(),
            ..Default::default()
        })),
        Stated::Relaxation(r) => {
            let relaxed = Box::new(RelaxationStatement {
                nets: r.nets.clone(),
                layers: r.layers.clone(),
                why: r.why.clone(),
                at: r.at.clone(),
                ..Default::default()
            });
            match r.kind {
                Relaxed::LeastWidths => statement::Kind::LeastWidths(relaxed),
                Relaxed::NoEndPads => statement::Kind::NoEndPads(relaxed),
                Relaxed::NoNotchFill => statement::Kind::NoNotchFill(relaxed),
                Relaxed::LeastEndCaps => statement::Kind::LeastEndCaps(relaxed),
                Relaxed::LeastEnclosures => statement::Kind::LeastEnclosures(relaxed),
                Relaxed::LeastSpaces => statement::Kind::LeastSpaces(relaxed),
            }
        }
        Stated::NoMatchedEnclosures(n) => {
            statement::Kind::NoMatchedEnclosures(Box::new(parameters::NoMatchedEnclosures {
                devices: n.devices.clone(),
                why: Some(n.why.clone()),
                ..Default::default()
            }))
        }
        Stated::AllowUnrelatedConductors(a) => statement::Kind::AllowUnrelatedConductors(Box::new(
            cell_rust_proto::ledare::AllowUnrelatedConductors {
                members: a.members.clone(),
                why: a.why.clone(),
                ..Default::default()
            },
        )),
        Stated::Ordered(o) => statement::Kind::Ordered(Box::new(messages::Ordered {
            first: o.first.clone(),
            second: o.second.clone(),
            relation: relation(o.relation).into(),
            layers: o.layers.clone(),
            ..Default::default()
        })),
        Stated::TwoCuts(t) => statement::Kind::TwoCuts(Box::new(messages::TwoCuts {
            at: t.at.clone(),
            along: match t.along {
                Axis::X => two_cuts::Axis::X,
                Axis::Y => two_cuts::Axis::Y,
            }
            .into(),
            ..Default::default()
        })),
        Stated::CutChoices(c) => statement::Kind::CutChoices(Box::new(messages::CutChoices {
            mode: match c.mode {
                Mode::Auto => cut_choices::Mode::AUTO,
                Mode::Heuristic => cut_choices::Mode::HEURISTIC,
            }
            .into(),
            ..Default::default()
        })),
        Stated::Sided(d) => statement::Kind::Sided(Box::new(messages::Sided {
            via: d.via.clone(),
            other: d.other.clone(),
            relation: relation(d.relation).into(),
            layer: d.layer.clone(),
            shape: d.shape,
            ..Default::default()
        })),
    };
    messages::Statement {
        kind: Some(kind),
        ..Default::default()
    }
}

/// The word of an enum's number, refused where it is UNSPECIFIED (0) or
/// unknown, in statements_messages.py's words (`_back`).
fn word<T: Copy>(number: i32, known: &[(i32, T)], field: &str) -> Result<T, String> {
    if let Some(&(_, word)) = known.iter().find(|(n, _)| *n == number) {
        return Ok(word);
    }
    if number == 0 {
        Err(format!("{field}: unspecified"))
    } else {
        Err(format!("{field}: unknown value {number}"))
    }
}

fn strings(items: &[String]) -> Vec<String> {
    items.to_vec()
}

/// `message`'s record, before `stated_problem` (`_statement`): a
/// relaxation's vias (`at`) of a no_end_pads alone, the one of statements.py's
/// relaxations that holds them, which reads none of the others'.
fn statement_of(message: &messages::Statement) -> Result<Stated, String> {
    let relaxed = |kind: Relaxed, r: &cell_rust_proto::ledare::RelaxationStatement| {
        Stated::Relaxation(Relaxation {
            kind,
            nets: strings(&r.nets),
            layers: strings(&r.layers),
            why: r.why.clone(),
            at: if kind == Relaxed::NoEndPads {
                strings(&r.at)
            } else {
                Vec::new()
            },
        })
    };
    Ok(match &message.kind {
        Some(statement::Kind::Shielded(s)) => Stated::Shielded(Shielded {
            net: s.net.clone(),
            by: s.by.clone(),
        }),
        Some(statement::Kind::Cleared(c)) => Stated::Cleared(Cleared {
            rows: strings(&c.rows),
        }),
        Some(statement::Kind::Alike(a)) => Stated::Alike(Alike {
            gaps: a
                .gaps
                .iter()
                .map(|g| (g.upper.clone(), g.lower.clone()))
                .collect(),
            why: a.why.clone(),
        }),
        Some(statement::Kind::Spaced(s)) => Stated::Spaced(Spaced {
            a: strings(&s.a),
            b: strings(&s.b),
            times: s.times,
        }),
        Some(statement::Kind::Widened(w)) => Stated::Widened(Widened {
            nets: strings(&w.nets),
            nm: w.nm,
            layers: strings(&w.layers),
        }),
        Some(statement::Kind::SameMetal(s)) => {
            let known = [
                (same_metal::Coverage::NONE as i32, Coverage::Nothing),
                (same_metal::Coverage::EQUAL as i32, Coverage::Equal),
            ];
            Stated::SameMetal(SameMetal {
                members: strings(&s.members),
                coverage: word(s.coverage.to_i32(), &known, "statement.same_metal.coverage")?,
            })
        }
        Some(statement::Kind::SingleCuts(c)) => Stated::SingleCuts(SingleCuts {
            nets: strings(&c.nets),
            why: c.why.clone().unwrap_or_default(),
            at: strings(&c.at),
        }),
        Some(statement::Kind::NoMatchedEnclosures(n)) => {
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: strings(&n.devices),
                why: n.why.clone().unwrap_or_default(),
            })
        }
        Some(statement::Kind::AllowUnrelatedConductors(a)) => {
            Stated::AllowUnrelatedConductors(AllowUnrelatedConductors {
                members: strings(&a.members),
                why: a.why.clone(),
            })
        }
        Some(statement::Kind::Ordered(o)) => {
            let known = [
                (ordered::Relation::LEFT_OF as i32, Relation::LeftOf),
                (ordered::Relation::RIGHT_OF as i32, Relation::RightOf),
                (ordered::Relation::BELOW as i32, Relation::Below),
                (ordered::Relation::ABOVE as i32, Relation::Above),
            ];
            Stated::Ordered(Ordered {
                first: o.first.clone(),
                second: o.second.clone(),
                relation: word(o.relation.to_i32(), &known, "statement.ordered.relation")?,
                layers: strings(&o.layers),
            })
        }
        Some(statement::Kind::Sided(d)) => {
            let known = [
                (ordered::Relation::LEFT_OF as i32, Relation::LeftOf),
                (ordered::Relation::RIGHT_OF as i32, Relation::RightOf),
                (ordered::Relation::BELOW as i32, Relation::Below),
                (ordered::Relation::ABOVE as i32, Relation::Above),
            ];
            Stated::Sided(Sided {
                via: d.via.clone(),
                other: d.other.clone(),
                relation: word(d.relation.to_i32(), &known, "statement.sided.relation")?,
                layer: d.layer.clone(),
                shape: d.shape,
            })
        }
        Some(statement::Kind::TwoCuts(t)) => {
            let known = [
                (two_cuts::Axis::X as i32, Axis::X),
                (two_cuts::Axis::Y as i32, Axis::Y),
            ];
            Stated::TwoCuts(TwoCuts {
                at: strings(&t.at),
                along: word(t.along.to_i32(), &known, "statement.two_cuts.along")?,
            })
        }
        Some(statement::Kind::CutChoices(c)) => {
            let known = [
                (cut_choices::Mode::AUTO as i32, Mode::Auto),
                (cut_choices::Mode::HEURISTIC as i32, Mode::Heuristic),
            ];
            Stated::CutChoices(CutChoices {
                mode: word(c.mode.to_i32(), &known, "statement.cut_choices.mode")?,
            })
        }
        Some(statement::Kind::LeastWidths(r)) => relaxed(Relaxed::LeastWidths, r),
        Some(statement::Kind::NoEndPads(r)) => relaxed(Relaxed::NoEndPads, r),
        Some(statement::Kind::NoNotchFill(r)) => relaxed(Relaxed::NoNotchFill, r),
        Some(statement::Kind::LeastEndCaps(r)) => relaxed(Relaxed::LeastEndCaps, r),
        Some(statement::Kind::LeastEnclosures(r)) => relaxed(Relaxed::LeastEnclosures, r),
        Some(statement::Kind::LeastSpaces(r)) => relaxed(Relaxed::LeastSpaces, r),
        None => return Err("statement: its kind is unset".to_string()),
    })
}

/// A check's answer of typed values, which are iterable wherever it
/// iterates them: a TypeError's words would be its refusal.
fn held(answer: Result<Option<String>, Failure>) -> Option<String> {
    answer.unwrap_or_else(|failure| Some(failure.to_string()))
}

/// What is wrong with keeping the metal over devices `members`' gates, as
/// a statement of the same metal writes it, its coverage a word of its
/// set; None if nothing is (`same_metal_problem`).
pub fn same_metal_problem(members: &[String]) -> Option<String> {
    let coverage = Value::Str(Coverage::Nothing.word().into());
    held(written_same_metal_problem(
        &Value::tuple(members),
        &coverage,
    ))
}

/// What is wrong with drawing nets `nets`' wires `nm` wide, on every metal
/// from "m2" up or on `layers`, as a width statement writes it; None if
/// nothing is (`width_problem`).
pub fn width_problem(nets: &[String], nm: i64, layers: &[String]) -> Option<String> {
    held(written_width_problem(
        &Value::tuple(nets),
        &Value::Int(nm),
        &Value::tuple(layers),
    ))
}

/// What is wrong with keeping nets `a` from nets `b` `times` the least
/// spacing apart, as a spacing statement writes it; None if nothing is
/// (`spacing_problem`).
pub fn spacing_problem(a: &[String], b: &[String], times: i64) -> Option<String> {
    held(written_spacing_problem(
        &Value::tuple(a),
        &Value::tuple(b),
        &Value::Int(times),
    ))
}

/// What is wrong with `statement` as written, whatever it is stated on;
/// None if nothing is (`stated_problem`): the written check of its
/// written form.
pub fn stated_problem(statement: &Stated) -> Option<String> {
    held(written_problem(&written(statement)))
}

/// What is wrong with keeping the metal over devices `members`' gates by
/// `coverage`, of any values, as the old statements.py's `same_metal_problem`
/// found it; None if nothing is; what Python raises where it raised.
pub fn written_same_metal_problem(
    members: &Value,
    coverage: &Value,
) -> Result<Option<String>, Failure> {
    Ok(same_metal(members, coverage)?.err())
}

/// [`written_same_metal_problem`]: the members' names, as the check read
/// them first, or its words.
fn same_metal(members: &Value, coverage: &Value) -> Result<Result<Vec<String>, String>, Failure> {
    let refused = |words: &str| Ok(Err(words.to_string()));
    let Some(names) = members.names(Blank::Spaces)? else {
        return refused("name each member, a device of the schematic's");
    };
    // One device at least: a subcell's drawing may name the one member of
    // a group that it draws (`block_same_metal_problem`).
    if members.distinct()? < 1 {
        return refused("name the members of a matched group, at least one device");
    }
    let repeated = members.twice(true)?;
    if !repeated.is_empty() {
        let repeated = Value::joined(&repeated, " and ")?;
        return Ok(Err(format!("names {repeated} twice")));
    }
    if !(coverage.is("none")? || coverage.is("equal")?) {
        return Ok(Err(format!(
            "coverage={}: say \"none\", no metal over any member's gates, or \"equal\", the \
             same share of each member's gates under each metal",
            coverage.repr()?
        )));
    }
    Ok(Ok(names))
}

/// What is wrong with drawing nets `nets`' wires `nm` wide, on every metal
/// from "m2" up or on `layers`, of any values, as the old statements.py's
/// `width_problem` found it; None if nothing is; what Python raises where
/// it raised.
pub fn written_width_problem(
    nets: &Value,
    nm: &Value,
    layers: &Value,
) -> Result<Option<String>, Failure> {
    Ok(width(nets, nm, layers)?.err())
}

/// [`written_width_problem`]: the nets' and the layers' names, as the
/// check read them, or its words.
#[allow(clippy::type_complexity)]
fn width(
    nets: &Value,
    nm: &Value,
    layers: &Value,
) -> Result<Result<(Vec<String>, Vec<String>), String>, Failure> {
    let names = if nets.truthy()? {
        nets.names(Blank::Spaces)?
    } else {
        None
    };
    let Some(names) = names else {
        return Ok(Err("name a net, or nets".to_string()));
    };
    if !nm.whole(1) {
        return Ok(Err(format!(
            "{}: a width is a whole number of nm, more than 0",
            nm.repr()?
        )));
    }
    let Some(on) = layers.names(Blank::Spaces)? else {
        return Ok(Err(format!(
            "layers={}: name a metal, or metals, from m2 up",
            layers.side_text()?
        )));
    };
    Ok(Ok((names, on)))
}

/// What is wrong with keeping nets `a` from nets `b` `times` the least
/// spacing apart, of any values, as the old statements.py's `spacing_problem`
/// found it; None if nothing is; what Python raises where it raised.
pub fn written_spacing_problem(
    a: &Value,
    b: &Value,
    times: &Value,
) -> Result<Option<String>, Failure> {
    Ok(spacing(a, b, times)?.err())
}

/// [`written_spacing_problem`]: each side's names, as the check read them
/// first, or its words.
#[allow(clippy::type_complexity)]
fn spacing(
    a: &Value,
    b: &Value,
    times: &Value,
) -> Result<Result<(Vec<String>, Vec<String>), String>, Failure> {
    let side = |nets: &Value| {
        if nets.truthy()? {
            nets.names(Blank::Spaces)
        } else {
            Ok(None)
        }
    };
    let unnamed = || Ok(Err("name a net, or nets, on each side".to_string()));
    let Some(a_names) = side(a)? else {
        return unnamed();
    };
    let Some(b_names) = side(b)? else {
        return unnamed();
    };
    let both = Value::common(a, b)?;
    if !both.is_empty() {
        let is = if both.len() == 1 { "is" } else { "are" };
        let both = Value::joined(&both, " and ")?;
        return Ok(Err(format!("{both} {is} on both sides")));
    }
    if !times.whole(2) {
        return Ok(Err(format!(
            "times={}: a whole number of times each layer's least spacing, at least 2 (once is \
             the rule's own)",
            times.repr()?
        )));
    }
    Ok(Ok((a_names, b_names)))
}

/// A refusal of a statement by its own check: its words, after the
/// statement's text where the Python wrote `f"{statement}: {words}"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub of_text: bool,
    pub words: String,
}

impl Refusal {
    /// The refusal's words of `statement`, after its text (`Written::text`)
    /// where it has it.
    fn of(self, statement: &Written) -> Result<String, Failure> {
        Ok(if self.of_text {
            format!("{}: {}", statement.text()?, self.words)
        } else {
            self.words
        })
    }
}

/// What is wrong with `statement` as written, of any values, as
/// statements.py's `stated_problem` finds it, in its order; None if
/// nothing is; what Python raises where it raises. After Python's checks
/// it refuses what they pass but no typed record holds ([`checked`]).
pub fn written_problem(statement: &Written) -> Result<Option<String>, Failure> {
    match checked(statement)? {
        Ok(_) => Ok(None),
        Err(refusal) => Ok(Some(refusal.of(statement)?)),
    }
}

/// The word of `known` that `value` is the str of; None where it is no
/// str of one, as a value that equals a word by `==` may be.
fn of<T: Copy>(value: &Value, known: &[T], word: fn(T) -> &'static str) -> Option<T> {
    known
        .iter()
        .copied()
        .find(|k| value.str() == Some(word(*k)))
}

/// Python's `value in words`, which compares each word with it by `==`.
fn among(value: &Value, words: &[&str]) -> Result<bool, Failure> {
    for word in words {
        if value.is(word)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The two items of `value` as Python's `upper, lower = value` gives them,
/// iterating it; its ValueError where it holds more or fewer.
fn unpacked(value: &Value) -> Result<(Value, Value), Failure> {
    let mut items = value.items()?;
    let mut next = || items.next().transpose();
    let short = |got: usize| {
        Failure::Value(format!(
            "not enough values to unpack (expected 2, got {got})"
        ))
    };
    let upper = next()?.ok_or_else(|| short(0))?;
    let lower = next()?.ok_or_else(|| short(1))?;
    if next()?.is_some() {
        return Err(Failure::Value(
            "too many values to unpack (expected 2)".to_string(),
        ));
    }
    Ok((upper, lower))
}

/// statements.py's `stated_problem` of `statement`, in its order, reading
/// each value where and as often as the Python did: its refusal, or the
/// typed record of the names that it read, each field's first reading;
/// what Python raises where it raises. It then refuses what the Python
/// passes but no typed record holds: a spacing's times and a width's nm
/// past 64 bits, which a statement's message can't hold, an order's layers
/// that aren't strs, which the Python doesn't read, and read here once,
/// and a word's equal that is no str of it. A statement whose record would
/// need a reading that the Python didn't make, of a gap whose iteration
/// gives more or fewer than its two rows, passes with none (None).
pub fn checked(statement: &Written) -> Result<Result<Option<Stated>, Refusal>, Failure> {
    type Checked = Result<Result<Option<Stated>, Refusal>, Failure>;
    let wrong = |words: &str| -> Checked {
        Ok(Err(Refusal {
            of_text: true,
            words: words.to_string(),
        }))
    };
    let unheld = || wrong("a value of no type that a statement's message holds");
    let past = |value: String| {
        wrong(&format!(
            "{value} passes the 64 bits that a statement's message holds"
        ))
    };
    let typed = |record: Stated| -> Checked { Ok(Ok(Some(record))) };
    let named_twice = |items: &Value| -> Result<Option<Checked>, Failure> {
        let again = items.twice(false)?;
        Ok(match again.is_empty() {
            true => None,
            false => Some(wrong(&format!(
                "names {} twice",
                Value::joined(&again, " and ")?
            ))),
        })
    };
    let why_of = |why: &Value| -> Result<Option<String>, Failure> {
        Ok(why.name(Blank::Stripped)?.map(str::to_string))
    };
    match statement {
        Written::Spaced { a, b, times } => {
            let (a, b) = match spacing(a, b, times)? {
                Ok(sides) => sides,
                Err(words) => return wrong(&words),
            };
            let Value::Int(times) = times else {
                return past(format!("times={}", times.repr()?));
            };
            typed(Stated::Spaced(Spaced {
                a,
                b,
                times: *times,
            }))
        }
        Written::Widened { nets, nm, layers } => {
            let (nets, layers) = match width(nets, nm, layers)? {
                Ok(read) => read,
                Err(words) => return wrong(&words),
            };
            let Value::Int(nm) = nm else {
                return past(nm.repr()?);
            };
            typed(Stated::Widened(Widened {
                nets,
                nm: *nm,
                layers,
            }))
        }
        Written::SameMetal { members, coverage } => {
            let members = match same_metal(members, coverage)? {
                Ok(members) => members,
                Err(words) => return wrong(&words),
            };
            let known = [Coverage::Nothing, Coverage::Equal];
            let Some(coverage) = of(coverage, &known, Coverage::word) else {
                return unheld();
            };
            typed(Stated::SameMetal(SameMetal { members, coverage }))
        }
        Written::SingleCuts { nets, why, at } => {
            let names = if nets.truthy()? {
                nets.names(Blank::Spaces)?
            } else {
                None
            };
            let Some(nets) = names else {
                return wrong("name a net, or nets, that keep single cuts");
            };
            let Some(why) = why_of(why)? else {
                return wrong(
                    "say why the nets keep single cuts (why=...), which the sign-off table names",
                );
            };
            let Some(vias) = at.names(Blank::Spaces)? else {
                return wrong(
                    "name each via that keeps one cut (at=...) by its routing object's name",
                );
            };
            if let Some(refused) = named_twice(at)? {
                return refused;
            }
            typed(Stated::SingleCuts(SingleCuts {
                nets,
                why,
                at: vias,
            }))
        }
        Written::TwoCuts { at, along } => {
            let names = if at.truthy()? {
                at.names(Blank::Spaces)?
            } else {
                None
            };
            let Some(vias) = names else {
                return wrong(
                    "name each via whose cuts stand two (at=...) by its routing object's name",
                );
            };
            if !among(along, &["x", "y"])? {
                return wrong("along=\"x\" or along=\"y\", the axis of the two cuts");
            }
            if let Some(refused) = named_twice(at)? {
                return refused;
            }
            let Some(along) = of(along, &[Axis::X, Axis::Y], Axis::word) else {
                return unheld();
            };
            typed(Stated::TwoCuts(TwoCuts { at: vias, along }))
        }
        Written::CutChoices { mode } => {
            if !among(mode, &["auto", "heuristic"])? {
                return wrong(
                    "\"auto\", one cut or two along either axis, or \"heuristic\", one cut or \
                     two along the wires' axis",
                );
            }
            let Some(mode) = of(mode, &[Mode::Auto, Mode::Heuristic], Mode::word) else {
                return unheld();
            };
            typed(Stated::CutChoices(CutChoices { mode }))
        }
        Written::Ordered {
            first,
            second,
            relation,
            layers,
        } => {
            if !among(relation, &["left of", "right of", "below", "above"])? {
                return wrong("relate the two by 'left of', 'right of', 'below', 'above'");
            }
            let Some(one) = first.name(Blank::Stripped)? else {
                return wrong("name two objects of the routing");
            };
            let Some(other) = second.name(Blank::Stripped)? else {
                return wrong("name two objects of the routing");
            };
            if first.equals(second)? {
                return wrong(&format!("names {} twice", first.text()?));
            }
            let relations = [
                Relation::LeftOf,
                Relation::RightOf,
                Relation::Below,
                Relation::Above,
            ];
            let Some(relation) = of(relation, &relations, Relation::word) else {
                return unheld();
            };
            let Some(on) = layers.strs()? else {
                return wrong(&format!(
                    "layers={}: name each layer by its name",
                    layers.repr()?
                ));
            };
            typed(Stated::Ordered(Ordered {
                first: one.to_string(),
                second: other.to_string(),
                relation,
                layers: on,
            }))
        }
        Written::Sided {
            via,
            other,
            relation,
            layer,
            shape,
        } => {
            if !among(relation, &["left of", "right of", "below", "above"])? {
                return wrong(
                    "relate the via's pads to the other item by 'left of', 'right of', \
                     'below', 'above'",
                );
            }
            let Some(at) = via.name(Blank::Stripped)? else {
                return wrong("name the via whose pads stand on a side");
            };
            let Some(near) = other.name(Blank::Stripped)? else {
                return wrong("name the item of the routing that the via's pads come near");
            };
            if via.equals(other)? {
                return wrong(&format!("names {} twice", via.text()?));
            }
            let Some(on) = layer.name(Blank::Stripped)? else {
                return wrong(&format!(
                    "layer={}: name the pads' layer by its name",
                    layer.repr()?
                ));
            };
            let relations = [
                Relation::LeftOf,
                Relation::RightOf,
                Relation::Below,
                Relation::Above,
            ];
            let shape = match shape {
                None => None,
                Some(place) => {
                    if !place.whole(0) {
                        return wrong(&format!(
                            "shape={}: name the item's shape by its place among them, a \
                             whole number from 0",
                            place.repr()?
                        ));
                    }
                    let Value::Int(place) = place else {
                        return past(place.repr()?);
                    };
                    Some(*place)
                }
            };
            let Some(relation) = of(relation, &relations, Relation::word) else {
                return unheld();
            };
            typed(Stated::Sided(Sided {
                via: at.to_string(),
                other: near.to_string(),
                relation,
                layer: on.to_string(),
                shape,
            }))
        }
        Written::AllowUnrelatedConductors { members, why } => {
            let Some(why) = why_of(why)? else {
                return wrong(
                    "say why the layout allows other nets' conductors over the group's gates \
                     (why=...), which the sign-off table names",
                );
            };
            let Some(names) = members.names(Blank::Stripped)? else {
                return wrong("name valid devices");
            };
            if members.len()? < 2 {
                return wrong("name the matched group by all its members");
            }
            if let Some(refused) = named_twice(members)? {
                return refused;
            }
            typed(Stated::AllowUnrelatedConductors(AllowUnrelatedConductors {
                members: names,
                why,
            }))
        }
        Written::NoMatchedEnclosures { devices, why } => {
            let Some(why) = why_of(why)? else {
                return wrong(
                    "say why the devices keep their cuts' least enclosures (why=...), which \
                     the sign-off table names",
                );
            };
            let Some(devices) = devices.names(Blank::Stripped)? else {
                return wrong("name valid devices");
            };
            typed(Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices,
                why,
            }))
        }
        Written::Relaxation {
            kind,
            nets,
            layers,
            why,
            at,
        } => {
            let Some(why) = why_of(why)? else {
                return wrong("say why the block keeps this minimum rule");
            };
            let Some(nets) = nets.names(Blank::Stripped)? else {
                return wrong("name valid nets");
            };
            let Some(layers) = layers.names(Blank::Stripped)? else {
                return wrong("name valid metal layers");
            };
            let Some(at) = at.names(Blank::Stripped)? else {
                return wrong("name valid routing vias");
            };
            if !at.is_empty() && *kind != Relaxed::NoEndPads {
                return wrong("name no vias: only no_end_pads names them");
            }
            typed(Stated::Relaxation(Relaxation {
                kind: *kind,
                nets,
                layers,
                why,
                at,
            }))
        }
        Written::Alike { gaps, why } => {
            if gaps.len()? < 2 {
                return wrong("name two gaps or more, each by its two rows");
            }
            // Each gap a tuple of two by `len`, its rows names as its
            // iteration gives them, which a record holds where they are
            // two.
            let mut pairs = Some(Vec::new());
            for gap in gaps.items()? {
                let gap = gap?;
                let names = if gap.is_tuple() && gap.len()? == 2 {
                    gap.names(Blank::Stripped)?
                } else {
                    None
                };
                let Some(names) = names else {
                    return wrong(&format!(
                        "{}: name a gap by the row above it and the row below it",
                        gap.repr()?
                    ));
                };
                pairs = pairs.and_then(|mut pairs| match &names[..] {
                    [upper, lower] => {
                        pairs.push((upper.clone(), lower.clone()));
                        Some(pairs)
                    }
                    _ => None,
                });
            }
            // `sorted({g for g in gaps if gaps.count(g) > 1})`, each gap
            // that it holds unpacked to its two rows once, in its order.
            let again = gaps.twice(false)?;
            if !again.is_empty() {
                let mut named = Vec::new();
                for gap in &again {
                    let (upper, lower) = unpacked(gap)?;
                    named.push(format!("{} to {}", upper.text()?, lower.text()?));
                }
                return wrong(&format!("names {} twice", named.join(" and ")));
            }
            let Some(why) = why_of(why)? else {
                return wrong("say why the gaps are held equal (why=...)");
            };
            Ok(Ok(pairs.map(|gaps| Stated::Alike(Alike { gaps, why }))))
        }
        Written::Shielded { net, by } => {
            let Some(shielded) = net.name(Blank::Spaces)? else {
                return wrong("name the net to shield");
            };
            let Some(shield) = by.name(Blank::Spaces)? else {
                return wrong("name the net that shields it");
            };
            if net.equals(by)? {
                return wrong("a net can't shield itself; choose a supply or ground");
            }
            typed(Stated::Shielded(Shielded {
                net: shielded.to_string(),
                by: shield.to_string(),
            }))
        }
        Written::Cleared { rows } => {
            if !rows.truthy()? {
                return Ok(Err(Refusal {
                    of_text: false,
                    words: "clear(): name the rows to keep clear".to_string(),
                }));
            }
            let mut names = Vec::new();
            for row in rows.items()? {
                let row = row?;
                let Some(name) = row.name(Blank::Spaces)? else {
                    return wrong(&format!("{} names no row", row.repr()?));
                };
                names.push(name.to_string());
            }
            if let Some(refused) = named_twice(rows)? {
                return refused;
            }
            typed(Stated::Cleared(Cleared { rows: names }))
        }
    }
}

/// The descriptor's metals, in its order (`Tech.metals`).
fn metals(tech: &Tech) -> &[String] {
    &tech.pdk().layout.metals
}

/// Why `statement`'s layers aren't metals that a width sizes on `tech`:
/// each from the second metal up; None if they are, or if it names none
/// (`layers_problem`). A descriptor with no metals cannot size a named
/// layer; the lowering refuses it here. The Python extension uses
/// [`checked_layers_problem`] to preserve its exception interface.
pub fn layers_problem(tech: &Tech, statement: &Widened) -> Option<String> {
    checked_layers_problem(tech, statement).unwrap_or_else(|NoMetals| {
        Some(format!(
            "{statement}: {}'s descriptor has no metals",
            tech.name()
        ))
    })
}

/// That `tech` has no metals, where the Python read its first, as a width
/// names a layer: Python's IndexError, in its words (`WORDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoMetals;

impl NoMetals {
    pub const WORDS: &str = "tuple index out of range";
}

/// [`layers_problem`], or the IndexError that Python raises where `tech`
/// has no metals and `statement` names a layer.
pub fn checked_layers_problem(
    tech: &Tech,
    statement: &Widened,
) -> Result<Option<String>, NoMetals> {
    let metals = metals(tech);
    for layer in &statement.layers {
        if metals.first().ok_or(NoMetals)? == layer {
            return Ok(Some(format!(
                "{statement}: {layer} is no layer that a width sizes: its wires are the \
                 contacts' stubs and straps, which keep their least, and a rail's height is \
                 place_rows's rail_widths"
            )));
        }
        if !metals.contains(layer) {
            let kind = if tech.is_cut(layer) {
                "a cut, not a metal".to_string()
            } else {
                format!("no metal of {}", tech.name())
            };
            return Ok(Some(format!(
                "{statement}: {layer} is {kind}; a width sizes {}",
                metals[1..].join(", ")
            )));
        }
    }
    Ok(None)
}

/// The metals whose wires `statement` sizes on `tech`: those that it names,
/// or every metal from "m2" up (`sized_layers`).
pub fn sized_layers(tech: &Tech, statement: &Widened) -> Vec<String> {
    if statement.layers.is_empty() {
        metals(tech).get(1..).unwrap_or_default().to_vec()
    } else {
        statement.layers.clone()
    }
}

/// The distance that `times` `layer`'s least spacing is, on the grid
/// (`least_spacing`).
pub fn least_spacing(tech: &Tech, layer: &str, times: i64) -> Result<i64, Error> {
    let space = tech.space(layer, None)?;
    tech.snap_up(times.checked_mul(space).ok_or(Error::Overflow)?)
}

/// Why `statement` isn't stated with `stated`, which includes it, in block
/// `name`, whose schematic's module is `module`, on `tech`: a layer that
/// isn't a metal from "m2" up, a net that the module hasn't
/// ([`nets_problem`]), or one that another width statement sizes
/// otherwise; None if it can be stated (`block_width_problem`).
pub fn block_width_problem(
    tech: &Tech,
    statement: &Widened,
    stated: &[Stated],
    module: &Module,
    name: &str,
) -> Option<String> {
    let same = |k: usize| {
        Ok(
            matches!(stated.get(k), Some(Stated::Widened(other)) if other.layers == statement.layers),
        )
    };
    sure(block_width_problem_by(
        tech, statement, stated, module, name, same,
    ))
}

/// [`block_width_problem`], where `same_layers(k)` is whether `stated[k]`'s
/// layers are `statement`'s, as the caller's values compare: Python's
/// `other.layers == statement.layers`, which tells a tuple from a list.
pub fn block_width_problem_by<E>(
    tech: &Tech,
    statement: &Widened,
    stated: &[Stated],
    module: &Module,
    name: &str,
    mut same_layers: impl FnMut(usize) -> Result<bool, E>,
) -> Result<Option<String>, E> {
    if let Some(wrong) = layers_problem(tech, statement) {
        return Ok(Some(wrong));
    }
    let named = side(&statement.nets);
    if let Some(wrong) = nets_problem(module, name, named.iter().map(String::as_str)) {
        return Ok(Some(format!("{statement}: {wrong}")));
    }
    for (k, other) in stated.iter().enumerate() {
        let Stated::Widened(other) = other else {
            continue;
        };
        if other.nm == statement.nm && same_layers(k)? {
            continue;
        }
        let both: Vec<String> = side(&other.nets)
            .into_iter()
            .filter(|n| statement.nets.contains(n))
            .collect();
        if both.is_empty() {
            continue;
        }
        let are = if both.len() == 1 { "is" } else { "are" };
        if other.nm != statement.nm {
            return Ok(Some(format!(
                "{statement}: {} {are} already {} um wide ({other}): a net's wires are one width",
                both.join(" and "),
                um(other.nm)
            )));
        }
        let layers = if other.layers.is_empty() {
            "every metal from m2 up".to_string()
        } else {
            other.layers.join(", ")
        };
        return Ok(Some(format!(
            "{statement}: {} {are} already sized on {layers} ({other}): one statement sizes a \
             net's wires",
            both.join(" and ")
        )));
    }
    Ok(None)
}

/// Why `statement`, a shield or a spacing, isn't stated with `stated`,
/// which includes it: a spacing of a net from its own shield; None if it
/// can be stated (`spaced_from_shield`).
pub fn spaced_from_shield(statement: &Stated, stated: &[Stated]) -> Option<String> {
    let is = |k: usize| Ok(stated.get(k) == Some(statement));
    let holds = |k: usize, b: bool, h: usize, by: bool| {
        Ok(match (stated.get(k), stated.get(h)) {
            (Some(Stated::Spaced(s)), Some(Stated::Shielded(shield))) => {
                let net = if by { &shield.by } else { &shield.net };
                (if b { &s.b } else { &s.a }).contains(net)
            }
            _ => false,
        })
    };
    sure(spaced_from_shield_by(stated, is, holds))
}

/// [`spaced_from_shield`] of the statement that `is(k)` finds `stated[k]`
/// equal to, as the caller's values compare (Python's `stated[k] ==
/// statement`), where `holds(k, b, h, by)` is whether `stated[h]`'s net, or
/// its `by` where `by`, is in `stated[k]`'s `b` side, or else its `a`
/// (Python's `held.net in apart.b`): Python's comparisons of the values
/// that the statements were given.
pub fn spaced_from_shield_by<E>(
    stated: &[Stated],
    mut is: impl FnMut(usize) -> Result<bool, E>,
    mut holds: impl FnMut(usize, bool, usize, bool) -> Result<bool, E>,
) -> Result<Option<String>, E> {
    for (h, held) in stated.iter().enumerate() {
        let Stated::Shielded(shield) = held else {
            continue;
        };
        for (k, apart) in stated.iter().enumerate() {
            let Stated::Spaced(spacing) = apart else {
                continue;
            };
            if !(is(h)? || is(k)?) {
                continue;
            }
            let (net, by) = (&shield.net, &shield.by);
            if (holds(k, false, h, false)? && holds(k, true, h, true)?)
                || (holds(k, true, h, false)? && holds(k, false, h, true)?)
            {
                return Ok(Some(format!(
                    "{spacing}: {by} shields {net} ({shield}) within room for another wire of it, \
                     which a spacing of the two contradicts once it asks for that room (from 3 \
                     times the least spacing, where a layer's wires are as wide as its \
                     spacing) and short of it narrows: state one or the other"
                )));
            }
        }
    }
    Ok(None)
}

/// The answer of a check whose comparisons can't fail.
fn sure<T>(answer: Result<T, std::convert::Infallible>) -> T {
    match answer {
        Ok(found) => found,
        Err(never) => match never {},
    }
}

/// The nets whose connections keep single cuts, as `stated` states them
/// whole (`single_cuts` without `at`), sorted (`single_nets`).
pub fn single_nets(stated: &[Stated]) -> BTreeSet<String> {
    stated
        .iter()
        .filter_map(|s| match s {
            Stated::SingleCuts(cuts) if cuts.at.is_empty() => Some(cuts.nets.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// `(key, value)` set in a list as a Python dict sets it: at its first
/// place, the later value kept.
fn set_in<K: PartialEq, V>(found: &mut Vec<(K, V)>, key: K, value: V) {
    match found.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => found.push((key, value)),
    }
}

/// The routing's vias that `stated` names to keep one cut, by name, each
/// with the statement that names it, in the Python's dict's order
/// (`single_vias`).
pub fn single_vias(stated: &[Stated]) -> Vec<(String, &SingleCuts)> {
    let mut found = Vec::new();
    for statement in stated {
        if let Stated::SingleCuts(cuts) = statement {
            for via in &cuts.at {
                set_in(&mut found, via.clone(), cuts);
            }
        }
    }
    found
}

/// The routing's vias that `stated` names to stand two cuts, by name, each
/// with its axis and the statement that names it, in the Python's dict's
/// order (`stated_two_cut_vias`).
pub fn stated_two_cut_vias(stated: &[Stated]) -> Vec<(String, (Axis, &TwoCuts))> {
    let mut found = Vec::new();
    for statement in stated {
        if let Stated::TwoCuts(two) = statement {
            for via in &two.at {
                set_in(&mut found, via.clone(), (two.along, two));
            }
        }
    }
    found
}

/// The mode in which the lowering chooses the vias' cuts, as `stated`
/// states it, auto where it doesn't (`cut_mode`).
pub fn cut_mode(stated: &[Stated]) -> Mode {
    stated
        .iter()
        .find_map(|s| match s {
            Stated::CutChoices(c) => Some(c.mode),
            _ => None,
        })
        .unwrap_or(Mode::Auto)
}

/// `module`'s netlist, an empty one where it is SPICE text, as Python reads
/// an unset field of the oneof.
fn netlist(module: &Module) -> &Netlist {
    static EMPTY: std::sync::OnceLock<Netlist> = std::sync::OnceLock::new();
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => EMPTY.get_or_init(Netlist::default),
    }
}

/// The MOSFETs of a schematic's `module`, by name, in its devices' order
/// (`mosfets`).
pub fn mosfets(module: &Module) -> Vec<(String, Mosfet)> {
    let mut found = Vec::new();
    for d in &netlist(module).devices {
        if let Some(device::Kind::Mosfet(m)) = &d.kind {
            set_in(&mut found, d.name.clone(), (**m).clone());
        }
    }
    found
}

/// Why the pin of port `port` can't be placed along its edge in block
/// `name`, whose module is `module`, the ports of `placed` placed before it
/// in the same call, and `at` whether it states its place, as
/// `Layout.pins_at` refuses it, in its order: a port that the module lacks,
/// one that declares no edge, one placed twice, a place left out; None if it
/// can be. Its place's grid is [`pin_grid_problem`]'s, which the caller asks
/// once it has read the place in nm. A procedural layout's host asks them of
/// each pin at `pins_at`'s call, so that the drawing's `Layout.pins_at`,
/// which asks them too, refuses none of them.
pub fn pin_problem(
    module: &Module,
    name: &str,
    port: &str,
    placed: &[String],
    at: bool,
) -> Option<String> {
    let Some(found) = module.ports.iter().find(|p| p.name == port) else {
        return Some(format!(
            "{name} has no port {} to state the place of",
            quoted(port)
        ));
    };
    let edged = matches!(
        found.edge.as_known(),
        Some(port::Edge::TOP | port::Edge::BOTTOM | port::Edge::LEFT | port::Edge::RIGHT)
    );
    if !edged {
        return Some(format!(
            "the schematic declares no edge for {port}, so it promises a parent none: where its \
             pin stands along an edge means nothing; declare edge= on the port, or don't state \
             {port}"
        ));
    }
    if placed.iter().any(|p| p == port) {
        return Some(format!("the place of {port}'s pin is stated twice"));
    }
    if !at {
        return Some(format!("{port}'s pin states no place: give at"));
    }
    None
}

/// Why the pin of port `port` can't stand `nm` nm along its edge on a grid
/// of `grid` nm: off the grid; None if it can (`Layout.pins_at`).
pub fn pin_grid_problem(port: &str, nm: i64, grid: i64) -> Option<String> {
    (grid != 0 && nm.rem_euclid(grid) != 0)
        .then(|| format!("{port}'s pin is stated at {nm} nm, off the {grid} nm grid"))
}

/// Why `statement` isn't stated of block `name`, whose schematic's module
/// is `module`, finished where `frozen`, in a subcell's drawing where `cut`:
/// a member that isn't its MOSFET, or members that aren't one of its
/// matched groups that asks for the same metal; None if it can be stated
/// (`block_same_metal_problem`).
///
/// A subcell's drawing may name part of such a group, the members that it
/// draws, where other drawings of the block draw the rest, at coverage
/// "none" alone: it holds its own routing off them, and the block's own
/// layout states the group whole, which holds the block's routing and
/// checks the whole group's coverage (decisions/routing.md, "A statement
/// of the same metal over a matched group's gates, ..."; the front ends
/// hold the block to it). Part of a group at `"equal"` is refused: the
/// members' shares compared across separate solves can't be held by
/// either solve. A block's own layout, not a cut, names a group whole. Which
/// group the members mean is the crate `cuts`' one resolution
/// (`cuts::same_metal_group`), which Stick's front end and the call tree's
/// checks make too, in these words.
pub fn block_same_metal_problem(
    module: &Module,
    name: &str,
    frozen: bool,
    statement: &SameMetal,
    cut: bool,
) -> Option<String> {
    if frozen {
        return Some(format!("{statement}: {name} is finished"));
    }
    let devices = mosfets(module);
    let unknown: Vec<&str> = statement
        .members
        .iter()
        .filter(|m| !devices.iter().any(|(n, _)| n == *m))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        let are = if unknown.len() == 1 {
            "is not a MOSFET"
        } else {
            "are not MOSFETs"
        };
        return Some(format!(
            "{statement}: {} {are} of {name}",
            unknown.join(" and ")
        ));
    }
    let members: BTreeSet<&str> = statement.members.iter().map(String::as_str).collect();
    let equal = match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
    let groups: Vec<cuts::MatchedGroup> = netlist(module)
        .intents
        .iter()
        .filter_map(|i| match &i.kind {
            Some(intent::Kind::Match(group)) => Some(cuts::MatchedGroup {
                members: group.members.iter().map(String::as_str).collect(),
                same_metal: group.geometry.iter().any(|k| k.to_i32() == equal),
            }),
            _ => None,
        })
        .collect();
    let none = statement.coverage == Coverage::Nothing;
    let joined = |g: &BTreeSet<&str>| g.iter().copied().collect::<Vec<_>>().join("/");
    match cuts::same_metal_group(&members, &groups, cut, none) {
        cuts::Meant::Whole | cuts::Meant::Part(_) => None,
        cuts::Meant::NotAsking(group) => Some(format!(
            "{statement}: the group {} doesn't ask for the same metal (EqualMetalCoverage, \
             which the moderate and precise presets include), the intent that it serves",
            joined(group)
        )),
        cuts::Meant::PartNotAsking(group) => Some(format!(
            "{statement}: the group {}, of which it names part, doesn't ask for the same metal \
             (EqualMetalCoverage, which the moderate and precise presets include), the intent \
             that it serves",
            joined(group)
        )),
        cuts::Meant::PartEqual(group) => Some(format!(
            "{statement}: names part of the matched group {}, which a subcell states at \
             coverage \"none\" alone: the members' shares compared across separate solves \
             can't be held by either solve, so the block's own layout states the group's equal \
             coverage whole",
            joined(group)
        )),
        cuts::Meant::PartOutsideCut(group) => Some(format!(
            "{statement}: names part of the matched group {}: a block's own layout states the \
             same metal of a group whole, and only a subcell's drawing states it of part of \
             one, the members that it draws",
            joined(group)
        )),
        cuts::Meant::NoGroup => Some(format!(
            "{statement}: {} aren't a matched group of {name}'s, whose intent it serves",
            statement.members.join(" and ")
        )),
    }
}

/// Why the routing lowering can't keep `statement` in block `name`'s
/// layout, finished where `frozen`, with `stated`; None if it can
/// (`routed_spacing_problem`).
pub fn routed_spacing_problem(
    name: &str,
    frozen: bool,
    stated: &[Stated],
    statement: &Spaced,
) -> Option<String> {
    if frozen {
        return Some(format!("{statement}: {name} is finished"));
    }
    let statement = Stated::Spaced(statement.clone());
    let mut all = stated.to_vec();
    all.push(statement.clone());
    spaced_from_shield(&statement, &all)
}

/// Why the routing lowering can't draw `statement` in block `name`'s
/// layout, whose schematic's module is `module`, finished where `frozen`,
/// with `stated`; None if it can (`routed_width_problem`).
pub fn routed_width_problem(
    tech: &Tech,
    module: &Module,
    name: &str,
    frozen: bool,
    stated: &[Stated],
    statement: &Widened,
) -> Option<String> {
    if frozen {
        return Some(format!("{statement}: {name} is finished"));
    }
    let mut all = stated.to_vec();
    all.push(Stated::Widened(statement.clone()));
    block_width_problem(tech, statement, &all, module, name)
}

/// Why `shape` can't be drawn as routing in block `name`'s layout, whose
/// schematic's module is `module`, on `tech`: a layer that the PDK hasn't,
/// or a net that the schematic hasn't ([`net_problem`]); None if it can
/// (`generated_problem`).
pub fn generated_problem(
    tech: &Tech,
    module: &Module,
    name: &str,
    shape: &Shape<'_>,
) -> Option<String> {
    if !tech.has(shape.layer) {
        return Some(format!(
            "{} has no layer {}",
            tech.name(),
            quoted(shape.layer)
        ));
    }
    // A shape of no net, as a well is, is drawable.
    if shape.net.is_empty() {
        return None;
    }
    net_problem(module, name, shape.net)
}

/// Why block `name`'s layout, whose schematic's module is `module`, can't
/// draw on `net`: a net that the schematic hasn't, "blk has no net 'zz'",
/// no net, "", among them, of which [`generated_problem`] spares a shape;
/// None for one of its nets. The test of [`generated_problem`], which the
/// rows' placement makes of each tap row's net as it places the rows
/// (rows/checking.rs's `unknown_nets`), a statement's checks of the nets
/// that it names ([`nets_problem`]) and Stick's front end of each net that
/// a diagram names (`Facts::net_problem`), so that a net that the
/// schematic hasn't is refused in these words at whichever step finds it
/// first (decisions/routing.md, "A net that the schematic hasn't is
/// refused in one wording, ...").
pub fn net_problem(module: &Module, name: &str, net: &str) -> Option<String> {
    if netlist(module).nets.iter().any(|n| n == net) {
        return None;
    }
    Some(format!("{name} has no net {}", quoted(net)))
}

/// Why block `name`'s layout, whose schematic's module is `module`, can't
/// name `nets`, a statement's: [`net_problem`] of each that the module
/// hasn't, in their order, joined by "; ", "blk has no net 'yy'; blk has
/// no net 'zz'"; None where it has every one.
pub fn nets_problem<'a>(
    module: &Module,
    name: &str,
    nets: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let wrong: Vec<String> = (nets.into_iter())
        .filter_map(|net| net_problem(module, name, net))
        .collect();
    (!wrong.is_empty()).then(|| wrong.join("; "))
}

/// The gates of `statement`'s members, each its fingers' channels among a
/// cell's own `shapes`, as the crate `fingers`' `channels` reads them, by member,
/// in the statement's order, each member once (`gates`).
pub fn gates(
    shapes: &[Shape<'_>],
    statement: &SameMetal,
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, Vec<Rect>)> {
    gates_at(shapes, statement, mosfets)
        .into_iter()
        .map(|(member, at)| (member, at.into_iter().map(|i| shapes[i].rect).collect()))
        .collect()
}

/// [`gates`], each channel by its index among `shapes`, so that a caller
/// gives back its own rectangle of each (`fingers::channels_at`).
pub fn gates_at(
    shapes: &[Shape<'_>],
    statement: &SameMetal,
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, Vec<usize>)> {
    let mut found: Vec<(String, Vec<usize>)> = Vec::new();
    for member in &statement.members {
        set_in(&mut found, member.clone(), Vec::new());
    }
    for (device, channel) in fingers::channels_at(shapes, mosfets) {
        if let Some((_, channels)) = found.iter_mut().find(|(m, _)| *m == device) {
            channels.push(channel);
        }
    }
    found
}

/// What Python raises where the shares' arithmetic fails, by its class
/// (`class`), in its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arithmetic {
    /// A member's share of no gate area.
    ZeroDivision,
    /// A share past the largest double, or an area past 128 bits.
    Overflow(&'static str),
    /// `max` of the shares of no member.
    Empty,
}

impl Arithmetic {
    /// The class of Python's exception.
    pub fn class(self) -> &'static str {
        match self {
            Arithmetic::ZeroDivision => "ZeroDivisionError",
            Arithmetic::Overflow(_) => "OverflowError",
            Arithmetic::Empty => "ValueError",
        }
    }

    /// A violated arithmetic invariant. The lowering's coverage reads
    /// nonempty channels of nonempty rectangles, bounds covered unions in
    /// 128 bits before reading shares, and divides positive gate areas.
    /// Its shares are finite; arbitrary quotients use `checked_quotient`.
    fn raise(self) -> ! {
        match self {
            Arithmetic::ZeroDivision => panic!("gate coverage needs a nonzero denominator"),
            Arithmetic::Empty => panic!("gate coverage needs at least one member"),
            Arithmetic::Overflow(words) => {
                panic!("gate coverage arithmetic is out of range: {words}")
            }
        }
    }
}

impl fmt::Display for Arithmetic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Arithmetic::ZeroDivision => "division by zero",
            Arithmetic::Overflow(words) => words,
            Arithmetic::Empty => "max() iterable argument is empty",
        })
    }
}

/// Each member's share of its gate area, its channels `found`, under the
/// shapes of `covering` on `layer`, of any net, as the matching test's
/// same metal measures it (`shares`): exact, as the Python's int, the
/// areas and their sums of any size, and their quotient the float nearest
/// it (`quotient`). Panics where Python raises ([`checked_shares`]).
pub fn shares(
    found: &[(String, Vec<Rect>)],
    covering: &[Shape<'_>],
    layer: &str,
) -> Vec<(String, f64)> {
    checked_shares(found, covering, layer).unwrap_or_else(|e| e.raise())
}

/// [`shares`], or what Python raises: a member of no gate area, or an
/// area or a share past what Python's float holds.
pub fn checked_shares(
    found: &[(String, Vec<Rect>)],
    covering: &[Shape<'_>],
    layer: &str,
) -> Result<Vec<(String, f64)>, Arithmetic> {
    let on: Vec<Shape<'_>> = covering
        .iter()
        .filter(|s| s.layer == layer)
        .copied()
        .collect();
    found
        .iter()
        .map(|(member, channels)| {
            let covered = checked_covered_area(channels, &on)?;
            let total: BigInt = channels.iter().map(area_of).sum();
            Ok((member.clone(), checked_quotient(&covered, &total)?))
        })
        .collect()
}

/// `rect`'s area, exact, as the Python's int: a product of two spans of
/// 64-bit edges passes 128 bits.
fn area_of(rect: &Rect) -> BigInt {
    let span = |low: i64, high: i64| BigInt::from(i128::from(high) - i128::from(low));
    span(rect.x0, rect.x1) * span(rect.y0, rect.y1)
}

/// `n / d` as Python divides two ints (CPython's `long_true_divide`): the
/// double nearest the exact quotient, ties to the even, of ints of any
/// size, subnormals among them, a quotient below half the least subnormal
/// 0, and its sign the quotient's, -0.0 too. Panics where Python raises
/// ([`checked_quotient`]).
pub fn quotient(n: &BigInt, d: &BigInt) -> f64 {
    checked_quotient(n, d).unwrap_or_else(|e| e.raise())
}

/// [`quotient`], or what Python raises: ZeroDivisionError where `d` is 0,
/// and OverflowError where the rounded quotient passes the largest double.
/// The quotient is rounded once, at the unit in the last place that its
/// magnitude has as a double, and the double made from that whole number
/// and its exponent, so that nothing underflows or overflows on the way.
pub fn checked_quotient(n: &BigInt, d: &BigInt) -> Result<f64, Arithmetic> {
    let too_large = Arithmetic::Overflow("integer division result too large for a float");
    if d.is_zero() {
        return Err(Arithmetic::ZeroDivision);
    }
    let negative = (n.sign() == Sign::Minus) != (d.sign() == Sign::Minus);
    let (a, b) = (n.magnitude(), d.magnitude());
    let bits = |v: &BigUint| i64::try_from(v.bits()).expect("a count of bits");
    // 2^(e - 1) < a / b < 2^(e + 1), for a and b not 0.
    let e = bits(a) - bits(b);
    if e > 1025 {
        return Err(too_large);
    }
    // Below 2^-1075, half the least subnormal, the quotient rounds to 0,
    // with no need to divide.
    let magnitude = if a.is_zero() || e < -1075 {
        0.0
    } else {
        // a / b times 2^-scale, as a fraction of whole numbers.
        let scaled = |scale: i64| -> (BigUint, BigUint) {
            let shift = |v: &BigUint, by: i64| v << u64::try_from(by).expect("a shift");
            if scale >= 0 {
                (a.clone(), shift(b, scale))
            } else {
                (shift(a, -scale), b.clone())
            }
        };
        // The quotient's binary exponent: 2^e <= a / b < 2^(e + 1).
        let mut e = e;
        let (num, den) = scaled(e);
        if num < den {
            e -= 1;
        }
        // Its unit in the last place as a double: 53 bits where it is
        // normal, the least subnormal's below.
        let unit = (e - 52).max(-1074);
        let (num, den) = scaled(unit);
        let (mut q, r) = num.div_rem(&den);
        let twice: BigUint = r << 1u32;
        if twice > den || (twice == den && q.bit(0)) {
            q += 1u32;
        }
        // q times 2^unit, q of 53 bits at most, or 2^53 where it rounded up.
        let mut unit = unit;
        let mut q = q.to_u64().expect("a quotient of 54 bits at most");
        if q == 1 << 53 {
            q >>= 1;
            unit += 1;
        }
        let biased = unit + 52 + 1023;
        if biased >= 2047 {
            return Err(too_large);
        }
        if q < 1 << 52 {
            // A subnormal, its exponent the least: its bits are q.
            f64::from_bits(q)
        } else {
            let exponent = u64::try_from(biased).expect("a normal's exponent");
            f64::from_bits((exponent << 52) | (q - (1 << 52)))
        }
    };
    Ok(if negative { -magnitude } else { magnitude })
}

/// Each conductor of `COVERING` on which the shares of the members' gate
/// area, their channels `found`, under `covering` are further apart than
/// `EQUAL_METAL`, with each member's share, the most first, then by name
/// (`unequal_shares`). The spread is the shares' float difference, held to
/// `EQUAL_METAL + 1e-12` by the same IEEE operations as the Python's, and
/// each share and the spread are written as Python's ".3g" writes them.
/// Panics where Python raises ([`checked_unequal_shares`]).
pub fn unequal_shares(found: &[(String, Vec<Rect>)], covering: &[Shape<'_>]) -> Vec<String> {
    checked_unequal_shares(found, covering).unwrap_or_else(|e| e.raise())
}

/// [`unequal_shares`], or what Python raises: as [`checked_shares`], and
/// ValueError where `found` holds no member, as Python's `max` raises.
pub fn checked_unequal_shares(
    found: &[(String, Vec<Rect>)],
    covering: &[Shape<'_>],
) -> Result<Vec<String>, Arithmetic> {
    let mut problems = Vec::new();
    for layer in COVERING {
        let share = checked_shares(found, covering, layer)?;
        let values = || share.iter().map(|(_, v)| *v);
        let most = values().reduce(f64::max).ok_or(Arithmetic::Empty)?;
        let least = values().reduce(f64::min).ok_or(Arithmetic::Empty)?;
        let spread = most - least;
        if spread <= EQUAL_METAL + 1e-12 {
            continue;
        }
        let mut ranked: Vec<&(String, f64)> = share.iter().collect();
        // Python's sort by (-share, member), equal shares equal; a share is
        // a quotient of ints, never NaN.
        ranked.sort_by(|a, b| {
            let by_share = b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal);
            by_share.then_with(|| a.0.cmp(&b.0))
        });
        let listed: Vec<String> = ranked
            .iter()
            .map(|(m, v)| format!("{} % of {m}'s", format_general(v * 100.0, 3)))
            .collect();
        problems.push(format!(
            "{layer} over {} gate area, {} % apart, past {} %",
            listed.join(", "),
            format_general(spread * 100.0, 3),
            format_g(EQUAL_METAL * 100.0)
        ));
    }
    Ok(problems)
}

/// The area of `channels` under `shapes`, the union of their parts over
/// each channel, which don't overlap (`covered_area`), summed exactly, as
/// the Python's int. Panics where Python raises ([`checked_covered_area`]).
pub fn covered_area(channels: &[Rect], shapes: &[Shape<'_>]) -> BigInt {
    checked_covered_area(channels, shapes).unwrap_or_else(|e| e.raise())
}

/// [`covered_area`], or OverflowError where a channel's union passes the
/// 128 bits in which the rules measure an area, as the Python's
/// `union_area` raises it.
pub fn checked_covered_area(channels: &[Rect], shapes: &[Shape<'_>]) -> Result<BigInt, Arithmetic> {
    channels
        .iter()
        .map(|g| {
            let parts: Vec<Rect> = shapes.iter().filter_map(|s| clipped(&s.rect, g)).collect();
            union_area(&parts)
                .map(BigInt::from)
                .ok_or(Arithmetic::Overflow("an area past 128 bits"))
        })
        .sum()
}

/// The part of `rect` within `to`, if they overlap; touching edges cover
/// nothing (`clipped`).
pub fn clipped(rect: &Rect, to: &Rect) -> Option<Rect> {
    let (x0, y0) = (rect.x0.max(to.x0), rect.y0.max(to.y0));
    let (x1, y1) = (rect.x1.min(to.x1), rect.y1.min(to.y1));
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
}

/// A pin of a cell: its net, its layer and its rectangle (cell.py's
/// `Pin`, of which `unshielded_columns` reads these).
///
/// Mirrored: `ledare.layout.cell.Pin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin<'a> {
    pub net: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
}

/// Why the shields' check (`unshielded_columns`) finds no problems to
/// give: the rules' or a drawing's error, as the Python raises them, or its
/// refusal, a `LayoutError`, of another net's column between a shielded
/// column and its shield whose net's name or layer's holds a space
/// (`with_a_space`).
#[derive(Clone, Debug, PartialEq)]
pub enum Unshielded {
    Draw(DrawError),
    Refused(String),
}

impl From<DrawError> for Unshielded {
    fn from(error: DrawError) -> Self {
        Unshielded::Draw(error)
    }
}

impl From<Error> for Unshielded {
    fn from(error: Error) -> Self {
        Unshielded::Draw(DrawError::Tech(error))
    }
}

impl fmt::Display for Unshielded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unshielded::Draw(error) => error.fmt(f),
            Unshielded::Refused(words) => f.write_str(words),
        }
    }
}

/// How the cell's `shapes` and `pins` break `statements`, read from the
/// cell (`unshielded_columns`): each column of a shielded net on "m3" or
/// above has, at every height along it, the shield net's metal of its
/// layer nearest on each side, too near for another wire, no other net's
/// column on a neighbouring metal over it or between it and that shield,
/// and that shield metal joined to the shield net's tap rail or its pin. A
/// shielded net without a column is a problem too. Refused where another
/// net's column between a shielded column and its shield is of a net or on
/// a layer whose name holds a space (`with_a_space`).
pub fn unshielded_columns(
    tech: &Tech,
    shapes: &[Shape<'_>],
    pins: &[Pin<'_>],
    statements: &[Shielded],
) -> Result<Vec<String>, Unshielded> {
    if statements.is_empty() {
        return Ok(Vec::new());
    }
    let metals = metals(tech);
    let upper = &metals[2.min(metals.len())..];
    let mut problems = Vec::new();
    let mut landed: Vec<(&str, BTreeSet<usize>)> = Vec::new();
    let mut columns: Vec<Vec<(String, Vec<Rect>)>> = Vec::new();
    for layer in metals {
        columns.push(columns_of(tech, shapes, layer)?);
    }
    let index = |layer: &str| metals.iter().position(|m| m == layer).expect("a metal");
    for statement in statements {
        let (net, by) = (&statement.net, &statement.by);
        let strips: Vec<(&String, &Vec<Rect>)> = upper
            .iter()
            .flat_map(|layer| {
                columns[index(layer)]
                    .iter()
                    .filter(|(n, _)| n == net)
                    .map(move |(_, c)| (layer, c))
            })
            .collect();
        if strips.is_empty() {
            problems.push(format!(
                "{statement}: {net} has no column, a vertical strip of its metal on {}, to shield",
                upper.join(" or ")
            ));
            continue;
        }
        if !landed.iter().any(|(n, _)| n == by) {
            landed.push((by, landed_of(tech, shapes, pins, by)?));
        }
        let held = &landed.iter().find(|(n, _)| n == by).expect("landed").1;
        for (layer, strip) in strips {
            let k = index(layer);
            let mut near: Vec<(&str, &str, Rect)> = Vec::new();
            for j in [k.checked_sub(1), Some(k + 1)].into_iter().flatten() {
                if j >= metals.len() {
                    continue;
                }
                for (n, column) in &columns[j] {
                    if n == net || n == by {
                        continue;
                    }
                    for rect in column {
                        near.push((&metals[j], n, *rect));
                    }
                }
            }
            problems.extend(unshielded(
                tech, statement, layer, strip, &near, shapes, held,
            )?);
        }
    }
    Ok(problems)
}

/// What is wrong beside a column at a stretch of heights (`kind` in
/// `_unshielded`), told apart as the Python's tuples tell them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Wrong<'a> {
    None,
    Net(&'a str),
    Unlanded,
    Between(&'a str, &'a str),
    Far,
}

/// How `strip`, a column of `statement`'s net on `layer`, breaks it: `near`
/// are the rectangles of other nets' columns on the neighbouring metals,
/// each with its layer and net, and `landed` the indices of the shield
/// net's shapes that join its tap rail or pin (`_unshielded`).
fn unshielded(
    tech: &Tech,
    statement: &Shielded,
    layer: &str,
    strip: &[Rect],
    near: &[(&str, &str, Rect)],
    shapes: &[Shape<'_>],
    landed: &BTreeSet<usize>,
) -> Result<Vec<String>, Unshielded> {
    let (net, by) = (&statement.net, &statement.by);
    let metals = metals(tech);
    let x = um_wide((i128::from(strip[0].x0) + i128::from(strip[0].x1)).div_euclid(2));
    let column = format!("{statement}: {net}'s {layer} column at x = {x} um");
    let rect = Rect::bounding(strip.iter().copied()).expect("a strip");
    let mut problems = Vec::new();
    let mut over: BTreeMap<(&str, &str), (i64, i64)> = BTreeMap::new();
    for &(other, n, r) in near {
        if r.overlaps(&rect) {
            let (low, high) = (r.y0.max(rect.y0), r.y1.min(rect.y1));
            let was = over.get(&(other, n)).copied().unwrap_or((low, high));
            over.insert((other, n), (low.min(was.0), high.max(was.1)));
        }
    }
    let index = |l: &str| metals.iter().position(|m| m == l).expect("a metal");
    for (&(other, n), &(low, high)) in &over {
        let place = if index(other) > index(layer) {
            "over"
        } else {
            "under"
        };
        let n = if n.is_empty() { "no net" } else { n };
        problems.push(format!(
            "{column} has {n}'s {other} column {place} it from y = {} to {} um",
            um(low),
            um(high)
        ));
    }
    let room = i128::from(tech.width(layer)?) + 2 * i128::from(tech.space(layer, None)?);
    for (side, left) in [("left", true), ("right", false)] {
        // Each stretch of heights where what is beside the column is wrong
        // alike, with the first shape of its layer there and the gap to it.
        let mut wrong: Vec<(i64, i64, Wrong<'_>, Option<usize>, i128)> = Vec::new();
        for (y0, y1, x0, x1, nearest) in nearest_of(shapes, layer, net, strip, left) {
            let (mut y0, mut y1) = (y0, y1);
            let mut gap = 0;
            let kind = match nearest {
                None => Some(Wrong::None),
                Some(i) if shapes[i].net != by => Some(Wrong::Net(shapes[i].net)),
                Some(i) if !landed.contains(&i) => Some(Wrong::Unlanded),
                Some(i) => {
                    let found = &shapes[i].rect;
                    let (inner, outer) = if left { (found.x1, x0) } else { (x1, found.x0) };
                    gap = i128::from(outer) - i128::from(inner);
                    // Reaching into the gap, but not over the column,
                    // which is reported as over it.
                    let mut between: Vec<(&str, &str, i64, i64)> = near
                        .iter()
                        .filter(|(_, _, r)| {
                            r.y0 < y1
                                && y0 < r.y1
                                && if left {
                                    inner < r.x1 && r.x1 <= outer
                                } else {
                                    inner <= r.x0 && r.x0 < outer
                                }
                        })
                        .map(|&(other, n, r)| (n, other, y0.max(r.y0), y1.min(r.y1)))
                        .collect();
                    between.sort();
                    if let Some(&(n, other, low, high)) = between.first() {
                        (y0, y1) = (low, high);
                        Some(Wrong::Between(n, other))
                    } else if gap >= room {
                        Some(Wrong::Far)
                    } else {
                        None
                    }
                }
            };
            let Some(kind) = kind else {
                continue;
            };
            match wrong.last_mut() {
                Some(last) if last.2 == kind && last.1 >= y0 => last.1 = y1,
                _ => wrong.push((y0, y1, kind, nearest, gap)),
            }
        }
        for (low, high, kind, nearest, gap) in wrong {
            let span = format!("from y = {} to {} um", um(low), um(high));
            let Some(i) = nearest else {
                problems.push(format!(
                    "{column} has no {layer} on its {side} {span}, where {by}'s should be"
                ));
                continue;
            };
            let found = &shapes[i];
            let at = format!("at x = {} um", um(found.rect.cx()));
            problems.push(match kind {
                Wrong::Net(n) => {
                    let n = if n.is_empty() { "no net" } else { n };
                    format!(
                        "{column} has {n}'s {layer} nearest on its {side}, {at}, {span}, not {by}'s"
                    )
                }
                Wrong::Unlanded => format!(
                    "{column} has {by}'s {layer} on its {side}, {at}, {span}, which joins neither \
                     {by}'s tap rail nor its pin through metal"
                ),
                Wrong::Far => format!(
                    "{column} has {by}'s {layer} on its {side}, {at}, {span}, {} um from it, where \
                     another {layer} wire fits between (from {} um)",
                    um_wide(gap),
                    um_wide(room)
                ),
                Wrong::Between(n, other) => {
                    if n.contains(' ') || other.contains(' ') {
                        return Err(Unshielded::Refused(with_a_space(
                            &column, n, other, by, layer, side, &span,
                        )));
                    }
                    let n = if n.is_empty() { "no net" } else { n };
                    format!(
                        "{column} has {n}'s {other} column between it and {by}'s {layer} on its \
                         {side}, {span}"
                    )
                }
                Wrong::None => unreachable!("a nearest shape"),
            });
        }
    }
    Ok(problems)
}

/// The refusal of another net's column between a shielded `column` and its
/// shield where that net's name or its layer's holds a space, which a
/// circuit's validation refuses of a net.
fn with_a_space(
    column: &str,
    n: &str,
    other: &str,
    by: &str,
    layer: &str,
    side: &str,
    span: &str,
) -> String {
    format!(
        "{column} has {}'s {} column between it and {by}'s {layer} on its {side}, {span}: a \
         name with a space, which the shields' check doesn't take",
        quoted(n),
        quoted(other)
    )
}

/// The columns on `layer`, each with its net: a net's rectangles of one
/// centre in x, joined where they overlap or touch in y, taller than they
/// are wide, and either than a via's pads on `layer` that are long in y
/// are alone or holding the cuts of two vias one above the other, each as
/// its rectangles from the bottom up (`_columns`).
fn columns_of(
    tech: &Tech,
    shapes: &[Shape<'_>],
    layer: &str,
) -> Result<Vec<(String, Vec<Rect>)>, DrawError> {
    let tallest = pad_height(tech, layer)?;
    let mut by_x: BTreeMap<(&str, i128), Vec<Rect>> = BTreeMap::new();
    let mut cuts: BTreeMap<&str, Vec<Rect>> = BTreeMap::new();
    for s in shapes {
        if s.layer == layer {
            by_x.entry((s.net, i128::from(s.rect.x0) + i128::from(s.rect.x1)))
                .or_default()
                .push(s.rect);
        } else if tech.is_cut(s.layer) && tech.connects(s.layer)?.contains(&layer) {
            cuts.entry(s.net).or_default().push(s.rect);
        }
    }
    let mut found = Vec::new();
    for ((net, _), rects) in by_x {
        let mut rects = rects;
        rects.sort_by_key(|r| (r.y0, r.y1));
        let mut joined: Vec<Vec<Rect>> = Vec::new();
        for rect in rects {
            match joined.last_mut() {
                Some(last) if rect.y0 <= last.iter().map(|r| r.y1).max().expect("a rect") => {
                    last.push(rect)
                }
                _ => joined.push(vec![rect]),
            }
        }
        for strip in joined {
            let (width, height) = extent(&Rect::bounding(strip.iter().copied()).expect("a strip"));
            if height <= width {
                continue;
            }
            let mut held: Vec<(i64, i64)> = cuts
                .get(net)
                .map(|cs| {
                    cs.iter()
                        .filter(|c| strip.iter().any(|r| r.contains(c)))
                        .map(|c| (c.y0, c.y1))
                        .collect()
                })
                .unwrap_or_default();
            held.sort();
            // Two cuts one above the other: the lowest's top below the
            // highest's bottom.
            let two = !held.is_empty()
                && held[0].1 <= held.iter().map(|&(y0, _)| y0).max().expect("a cut");
            if height > tallest || two {
                found.push((net.to_string(), strip));
            }
        }
    }
    Ok(found)
}

/// The tallest that a via's pads on `layer` that are long in y are alone,
/// sized to the layer's minimum area; a pad no taller than it is wide is
/// no column whatever its size (`_pad_height`).
fn pad_height(tech: &Tech, layer: &str) -> Result<i128, DrawError> {
    let metals = metals(tech);
    let mut tallest = i128::from(tech.width(layer)?);
    let k = metals.iter().position(|m| m == layer).expect("a metal");
    for (low, high) in [
        (k.checked_sub(1), k),
        (Some(k), k + 1),
        (k.checked_sub(1), k + 1),
    ] {
        let Some(low) = low else {
            continue;
        };
        if high >= metals.len() {
            continue;
        }
        let pads = via(
            tech,
            &metals[low],
            &metals[high],
            0,
            0,
            "",
            &Stack::default(),
        )?;
        for p in pads {
            let (width, height) = extent(&p.rect);
            if p.layer == layer && height > width {
                tallest = tallest.max(height);
            }
        }
    }
    Ok(tallest)
}

/// Along `strip`, `net`'s column on `layer`, from the bottom up: each
/// stretch of heights where the column's own extent in x and the nearest
/// shape of `layer` on its left (`left`) or right that isn't `net`'s, by
/// index, or None, stay the same, with that extent and that shape. Ties go
/// to the shape listed first (`_nearest`).
fn nearest_of(
    shapes: &[Shape<'_>],
    layer: &str,
    net: &str,
    strip: &[Rect],
    left: bool,
) -> Vec<(i64, i64, i64, i64, Option<usize>)> {
    let low = strip.iter().map(|r| r.y0).min().expect("a strip");
    let high = strip.iter().map(|r| r.y1).max().expect("a strip");
    let others: Vec<usize> = (0..shapes.len())
        .filter(|&i| {
            let s = &shapes[i];
            s.layer == layer && s.net != net && s.rect.y0 < high && low < s.rect.y1
        })
        .collect();
    let mut heights = BTreeSet::from([low, high]);
    for r in strip {
        heights.extend([r.y0, r.y1].into_iter().filter(|&y| low < y && y < high));
    }
    for &i in &others {
        let r = &shapes[i].rect;
        heights.extend([r.y0, r.y1].into_iter().filter(|&y| low < y && y < high));
    }
    let heights: Vec<i64> = heights.into_iter().collect();
    let mut found: Vec<(i64, i64, i64, i64, Option<usize>)> = Vec::new();
    for pair in heights.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let own: Vec<&Rect> = strip.iter().filter(|r| r.y0 <= y0 && y1 <= r.y1).collect();
        if own.is_empty() {
            continue;
        }
        let x0 = own.iter().map(|r| r.x0).min().expect("own");
        let x1 = own.iter().map(|r| r.x1).max().expect("own");
        let mut nearest: Option<usize> = None;
        for &i in &others {
            let r = &shapes[i].rect;
            let facing = r.y0 <= y0 && y1 <= r.y1 && if left { r.x1 <= x0 } else { x1 <= r.x0 };
            if !facing {
                continue;
            }
            // The first of equal keys, as Python's `max` and `min` keep it.
            let better = nearest.is_none_or(|n| {
                let known = &shapes[n].rect;
                if left {
                    r.x1 > known.x1
                } else {
                    r.x0 < known.x0
                }
            });
            if better {
                nearest = Some(i);
            }
        }
        match found.last_mut() {
            Some(last) if last.4 == nearest && (last.1, last.2, last.3) == (y0, x0, x1) => {
                last.1 = y1
            }
            _ => found.push((y0, y1, x0, x1, nearest)),
        }
    }
    found
}

/// The indices of `net`'s shapes of metal and of the cuts between metals
/// that join, through them, its tap rail, its "m1" over its "tap", or its
/// pin (`_landed`).
fn landed_of(
    tech: &Tech,
    shapes: &[Shape<'_>],
    pins: &[Pin<'_>],
    net: &str,
) -> Result<BTreeSet<usize>, DrawError> {
    let metals = metals(tech);
    let layers: BTreeSet<&str> = shapes
        .iter()
        .filter(|s| s.net == net)
        .map(|s| s.layer)
        .collect();
    let mut joining: BTreeSet<&str> = metals.iter().map(String::as_str).collect();
    for layer in layers {
        if tech.is_cut(layer)
            && tech
                .connects(layer)?
                .iter()
                .all(|m| metals.iter().any(|metal| metal == m))
        {
            joining.insert(layer);
        }
    }
    let wiring: Vec<usize> = (0..shapes.len())
        .filter(|&i| shapes[i].net == net && joining.contains(shapes[i].layer))
        .collect();
    let taps: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == "tap" && s.net == net)
        .map(|s| s.rect)
        .collect();
    let mut parent: Vec<usize> = (0..wiring.len()).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for i in 0..wiring.len() {
        for j in i + 1..wiring.len() {
            if conducts(tech, &shapes[wiring[i]], &shapes[wiring[j]])? {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    let mut held = BTreeSet::new();
    for (k, &i) in wiring.iter().enumerate() {
        let s = &shapes[i];
        let on_tap = s.layer == "m1" && taps.iter().any(|t| s.rect.overlaps(t));
        let pinned = pins
            .iter()
            .any(|p| p.net == net && p.layer == s.layer && p.rect.overlaps(&s.rect));
        if on_tap || pinned {
            held.insert(find(&mut parent, k));
        }
    }
    let mut found = BTreeSet::new();
    for (k, &i) in wiring.iter().enumerate() {
        if held.contains(&find(&mut parent, k)) {
            found.insert(i);
        }
    }
    Ok(found)
}

/// Whether two shapes are in actual conductor contact; across layers an
/// overlap needs a cut that connects them (`_conducts`).
fn conducts(tech: &Tech, first: &Shape<'_>, second: &Shape<'_>) -> Result<bool, DrawError> {
    if tech.is_cut(first.layer) {
        return Ok(tech.connects(first.layer)?.contains(&second.layer)
            && first.rect.overlaps(&second.rect));
    }
    if tech.is_cut(second.layer) {
        return Ok(tech.connects(second.layer)?.contains(&first.layer)
            && first.rect.overlaps(&second.rect));
    }
    Ok(first.layer == second.layer && first.rect.touches(&second.rect))
}

#[cfg(test)]
#[path = "statements_tests.rs"]
mod tests;
