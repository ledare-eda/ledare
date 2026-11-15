//! The statements that a layout states, and the checks of them that the
//! routing lowering calls, as statements.py writes them (proposals/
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
//! (`unshielded_columns`). Canonical Rust, which layout.py, techniques.py,
//! the routing's authoring and the pictures call at the port's swap.
//!
//! The checks read [`Stated`], records that mirror statements.py's, each
//! field typed and each word of a fixed set an enum, rather than
//! statements.proto's messages: the lowering decodes its request's
//! statements once ([`from_message`], with statements_messages.py's
//! refusals and then `stated_problem`'s) and reads typed values, `_core`
//! can make the same records of Python's own, and no check reads the
//! wire's form. A record's text is its Python class's `__str__`, and every
//! refusal is the Python's, word for word; what the Python refuses of
//! values that no record holds (a net that isn't a str, a coverage that
//! isn't a word of its set) the records can't hold, and the messages'
//! decoding refuses first.
//!
//! Each gives what the Python gives, in its order: sets sorted where the
//! Python sorts them, dicts in their order of insertion, and the first of
//! equal keys where the Python's `max` takes it. Python's `str.isspace` and
//! `strip` read the Unicode spaces that it does (`blank`).
//!
//! Of another net's column between a shielded column and its shield whose
//! net's name or layer's holds a space, which a circuit's validation
//! refuses of a net, the shields' check refuses the cell in both languages,
//! in the same words (`_with_a_space`), where the Python split its own description
//! of the stretch by spaces and raised a bare `ValueError`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use circuit_rust_proto::ledare::{Module, Mosfet, Netlist, device, intent, match_group, module};
use devices::Error as DrawError;
use devices::primitives::{Stack, via};
use geometry::{Rect, union_area};
use num_bigint::{BigInt, BigUint, Sign};
use num_integer::Integer;
use num_traits::{ToPrimitive, Zero};
use python_format::{format_g, format_general, repr, true_divide};
use spacing::Shape;
use statements_rust_proto::ledare as messages;
use statements_rust_proto::ledare::{cut_choices, ordered, same_metal, statement, two_cuts};
use tech::{Error, Tech};

/// The conductors over a gate that the matching test's same metal reads,
/// each a layer of its own (`COVERING`).
pub const COVERING: [&str; 7] = ["li", "m1", "m2", "m3", "m4", "m5", "capm"];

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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shielded {
    pub net: String,
    pub by: String,
}

/// Native rows over which no other net's metal crosses (`Cleared`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cleared {
    pub rows: Vec<String>,
}

/// Gaps between native rows held equal, each by the row above it and the
/// row below it (`Alike`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Alike {
    pub gaps: Vec<(String, String)>,
    pub why: String,
}

/// Two sets of nets kept `times` each metal's least spacing apart
/// (`Spaced`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spaced {
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub times: i64,
}

/// Nets' wires drawn `nm` wide, on every metal from "m2" up or on `layers`
/// (`Widened`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Widened {
    pub nets: Vec<String>,
    pub nm: i64,
    pub layers: Vec<String>,
}

/// How a statement of the same metal holds it: no metal over any member's
/// gate, or the members' shares alike (`COVERAGES`).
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SameMetal {
    pub members: Vec<String>,
    pub coverage: Coverage,
}

/// Nets whose connections keep single cuts, or the vias `at` of them
/// (`SingleCuts`).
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TwoCuts {
    pub at: Vec<String>,
    pub along: Axis,
}

/// The modes of the cuts' choice (`CUT_MODES`).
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Relaxation {
    pub kind: Relaxed,
    pub nets: Vec<String>,
    pub layers: Vec<String>,
    pub why: String,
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoMatchedEnclosures {
    pub devices: Vec<String>,
    pub why: String,
}

/// The relations of an order (`RELATIONS`).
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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ordered {
    pub first: String,
    pub second: String,
    pub relation: Relation,
    pub layers: Vec<String>,
}

/// A matched group over whose gates other nets' conductors are allowed
/// (`AllowUnrelatedConductors`).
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

/// Nets, or layers, as a block writes them: one bare, more as a tuple, each
/// in double quotes (`_side_text`).
fn side_text(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|n| format!("\"{n}\"")).collect();
    match &quoted[..] {
        [one] => one.clone(),
        _ => format!("({})", quoted.join(", ")),
    }
}

/// A tuple of strs as Python's repr writes it.
fn repr_tuple(items: &[String]) -> String {
    let reprs: Vec<String> = items.iter().map(|n| repr(n)).collect();
    match &reprs[..] {
        [one] => format!("({one},)"),
        _ => format!("({})", reprs.join(", ")),
    }
}

/// Each of `items` that it names more than once, once, sorted.
fn twice(items: &[String]) -> Vec<&str> {
    let mut seen = BTreeSet::new();
    let mut again = BTreeSet::new();
    for item in items {
        if !seen.insert(item.as_str()) {
            again.insert(item.as_str());
        }
    }
    again.into_iter().collect()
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

impl fmt::Display for Shielded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "shield(\"{}\", by=\"{}\")", self.net, self.by)
    }
}

impl fmt::Display for Cleared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rows: Vec<String> = self.rows.iter().map(|r| format!("\"{r}\"")).collect();
        write!(f, "clear({})", rows.join(", "))
    }
}

impl fmt::Display for Alike {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let gaps: Vec<String> = self
            .gaps
            .iter()
            .map(|(upper, lower)| repr_tuple(&[upper.clone(), lower.clone()]))
            .collect();
        write!(f, "alike({}, why={})", gaps.join(", "), repr(&self.why))
    }
}

impl fmt::Display for Spaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "spacing({}, {}, times={})",
            side_text(&self.a),
            side_text(&self.b),
            self.times
        )
    }
}

impl fmt::Display for Widened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let layers = if self.layers.is_empty() {
            String::new()
        } else {
            format!(", layers={}", side_text(&self.layers))
        };
        write!(f, "width({}, {}{layers})", side_text(&self.nets), self.nm)
    }
}

impl fmt::Display for SameMetal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self.members.iter().map(|m| format!("\"{m}\"")).collect();
        write!(
            f,
            "same_metal({}, coverage=\"{}\")",
            names.join(", "),
            self.coverage.word()
        )
    }
}

impl fmt::Display for SingleCuts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = if self.at.is_empty() {
            String::new()
        } else {
            format!(", at={}", side_text(&self.at))
        };
        write!(
            f,
            "single_cuts({}{at}, why={})",
            side_text(&self.nets),
            repr(&self.why)
        )
    }
}

impl fmt::Display for TwoCuts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "two_cuts(at={}, along={})",
            side_text(&self.at),
            repr(self.along.word())
        )
    }
}

impl fmt::Display for CutChoices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cut_choices({})", repr(self.mode.word()))
    }
}

impl fmt::Display for Relaxation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if !self.nets.is_empty() {
            parts.push(format!("nets={}", side_text(&self.nets)));
        }
        // A cap is poly: least_end_caps writes no layers.
        if !self.layers.is_empty() && self.kind != Relaxed::LeastEndCaps {
            parts.push(format!("layers={}", side_text(&self.layers)));
        }
        parts.push(format!("why={}", repr(&self.why)));
        write!(f, "{}({})", self.kind.name(), parts.join(", "))
    }
}

impl fmt::Display for NoMatchedEnclosures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let devices = if self.devices.is_empty() {
            String::new()
        } else {
            format!("{}, ", side_text(&self.devices))
        };
        write!(f, "no_matched_enclosures({devices}why={})", repr(&self.why))
    }
}

impl fmt::Display for Ordered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let layers = if self.layers.is_empty() {
            String::new()
        } else {
            format!(", layers={}", repr_tuple(&self.layers))
        };
        write!(
            f,
            "order({}, {}, {}{layers})",
            repr(&self.first),
            repr(&self.second),
            repr(self.relation.word())
        )
    }
}

impl fmt::Display for AllowUnrelatedConductors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let members: String = self
            .members
            .iter()
            .map(|m| format!("{}, ", repr(m)))
            .collect();
        write!(
            f,
            "allow_unrelated_conductors({members}why={})",
            repr(&self.why)
        )
    }
}

impl fmt::Display for Stated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stated::Shielded(s) => s.fmt(f),
            Stated::Cleared(s) => s.fmt(f),
            Stated::Alike(s) => s.fmt(f),
            Stated::Spaced(s) => s.fmt(f),
            Stated::Widened(s) => s.fmt(f),
            Stated::SameMetal(s) => s.fmt(f),
            Stated::SingleCuts(s) => s.fmt(f),
            Stated::Relaxation(s) => s.fmt(f),
            Stated::NoMatchedEnclosures(s) => s.fmt(f),
            Stated::AllowUnrelatedConductors(s) => s.fmt(f),
            Stated::Ordered(s) => s.fmt(f),
            Stated::TwoCuts(s) => s.fmt(f),
            Stated::CutChoices(s) => s.fmt(f),
        }
    }
}

/// Each side of a spacing or width as `_side` writes it: sorted, each
/// once.
fn side(items: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = items.iter().collect();
    set.into_iter().cloned().collect()
}

/// `Spaced` with each set sorted, each net once, and the two sets in order
/// (`spaced`).
pub fn spaced(a: &[String], b: &[String], times: i64) -> Spaced {
    let (a, b) = (side(a), side(b));
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    Spaced { a, b, times }
}

/// `Widened` with the nets, and `layers` where given, sorted, each once
/// (`widened`).
pub fn widened(nets: &[String], nm: i64, layers: &[String]) -> Widened {
    Widened {
        nets: side(nets),
        nm,
        layers: side(layers),
    }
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

/// `message`'s record, before `stated_problem` (`_statement`).
fn statement_of(message: &messages::Statement) -> Result<Stated, String> {
    let relaxed = |kind: Relaxed, r: &cell_rust_proto::ledare::RelaxationStatement| {
        Stated::Relaxation(Relaxation {
            kind,
            nets: strings(&r.nets),
            layers: strings(&r.layers),
            why: r.why.clone(),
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

/// What is wrong with keeping the metal over devices `members`' gates, as
/// a statement of the same metal writes it; None if nothing is
/// (`same_metal_problem`).
pub fn same_metal_problem(members: &[String]) -> Option<String> {
    if members.iter().any(|m| blank(m)) {
        return Some("name each member, a device of the schematic's".to_string());
    }
    if side(members).len() < 2 {
        return Some("name the members of a matched group, at least two devices".to_string());
    }
    let repeated = twice(members);
    if !repeated.is_empty() {
        return Some(format!("names {} twice", repeated.join(" and ")));
    }
    None
}

/// What is wrong with drawing nets `nets`' wires `nm` wide, on every metal
/// from "m2" up or on `layers`, as a width statement writes it; None if
/// nothing is (`width_problem`).
pub fn width_problem(nets: &[String], nm: i64, layers: &[String]) -> Option<String> {
    if nets.is_empty() || nets.iter().any(|n| blank(n)) {
        return Some("name a net, or nets".to_string());
    }
    if nm <= 0 {
        return Some(format!(
            "{nm}: a width is a whole number of nm, more than 0"
        ));
    }
    if layers.iter().any(|k| blank(k)) {
        return Some(format!(
            "layers={}: name a metal, or metals, from m2 up",
            side_text(layers)
        ));
    }
    None
}

/// What is wrong with keeping nets `a` from nets `b` `times` the least
/// spacing apart, as a spacing statement writes it; None if nothing is
/// (`spacing_problem`).
pub fn spacing_problem(a: &[String], b: &[String], times: i64) -> Option<String> {
    for nets in [a, b] {
        if nets.is_empty() || nets.iter().any(|n| blank(n)) {
            return Some("name a net, or nets, on each side".to_string());
        }
    }
    let both: Vec<String> = side(a).into_iter().filter(|n| b.contains(n)).collect();
    if !both.is_empty() {
        let is = if both.len() == 1 { "is" } else { "are" };
        return Some(format!("{} {is} on both sides", both.join(" and ")));
    }
    if times < 2 {
        return Some(format!(
            "times={times}: a whole number of times each layer's least spacing, at least 2 \
             (once is the rule's own)"
        ));
    }
    None
}

/// What is wrong with `statement` as written, whatever it is stated on;
/// None if nothing is (`stated_problem`).
pub fn stated_problem(statement: &Stated) -> Option<String> {
    let wrong = |words: &str| Some(format!("{statement}: {words}"));
    match statement {
        Stated::Spaced(s) => spacing_problem(&s.a, &s.b, s.times).and_then(|w| wrong(&w)),
        Stated::Widened(w) => width_problem(&w.nets, w.nm, &w.layers).and_then(|x| wrong(&x)),
        Stated::SameMetal(s) => same_metal_problem(&s.members).and_then(|w| wrong(&w)),
        Stated::SingleCuts(s) => {
            if s.nets.is_empty() || s.nets.iter().any(|n| blank(n)) {
                return wrong("name a net, or nets, that keep single cuts");
            }
            if blank(&s.why) {
                return wrong(
                    "say why the nets keep single cuts (why=...), which the sign-off table names",
                );
            }
            if s.at.iter().any(|v| blank(v)) {
                return wrong(
                    "name each via that keeps one cut (at=...) by its routing object's name",
                );
            }
            named_twice(statement, &s.at)
        }
        Stated::TwoCuts(t) => {
            if t.at.is_empty() || t.at.iter().any(|v| blank(v)) {
                return wrong(
                    "name each via whose cuts stand two (at=...) by its routing object's name",
                );
            }
            named_twice(statement, &t.at)
        }
        Stated::CutChoices(_) => None,
        Stated::Ordered(o) => {
            if blank(&o.first) || blank(&o.second) {
                return wrong("name two objects of the routing");
            }
            if o.first == o.second {
                return wrong(&format!("names {} twice", o.first));
            }
            None
        }
        Stated::AllowUnrelatedConductors(a) => {
            if blank(&a.why) {
                return wrong(
                    "say why the layout allows other nets' conductors over the group's gates \
                     (why=...), which the sign-off table names",
                );
            }
            if a.members.iter().any(|m| blank(m)) {
                return wrong("name valid devices");
            }
            if a.members.len() < 2 {
                return wrong("name the matched group by all its members");
            }
            named_twice(statement, &a.members)
        }
        Stated::NoMatchedEnclosures(n) => {
            if blank(&n.why) {
                return wrong(
                    "say why the devices keep their cuts' least enclosures (why=...), which \
                     the sign-off table names",
                );
            }
            if n.devices.iter().any(|d| blank(d)) {
                return wrong("name valid devices");
            }
            None
        }
        Stated::Relaxation(r) => {
            if blank(&r.why) {
                return wrong("say why the block keeps this minimum rule");
            }
            if r.nets.iter().any(|n| blank(n)) {
                return wrong("name valid nets");
            }
            if r.layers.iter().any(|l| blank(l)) {
                return wrong("name valid metal layers");
            }
            None
        }
        Stated::Alike(a) => {
            if a.gaps.len() < 2 {
                return wrong("name two gaps or more, each by its two rows");
            }
            for (upper, lower) in &a.gaps {
                if blank(upper) || blank(lower) {
                    let gap = repr_tuple(&[upper.clone(), lower.clone()]);
                    return wrong(&format!(
                        "{gap}: name a gap by the row above it and the row below it"
                    ));
                }
            }
            let mut seen = BTreeSet::new();
            let mut again = BTreeSet::new();
            for gap in &a.gaps {
                if !seen.insert(gap) {
                    again.insert(gap);
                }
            }
            if !again.is_empty() {
                let named: Vec<String> = again
                    .iter()
                    .map(|(upper, lower)| format!("{upper} to {lower}"))
                    .collect();
                return wrong(&format!("names {} twice", named.join(" and ")));
            }
            if blank(&a.why) {
                return wrong("say why the gaps are held equal (why=...)");
            }
            None
        }
        Stated::Shielded(s) => {
            for (what, net) in [
                ("the net to shield", &s.net),
                ("the net that shields it", &s.by),
            ] {
                if blank(net) {
                    return wrong(&format!("name {what}"));
                }
            }
            if s.net == s.by {
                return wrong("a net can't shield itself; choose a supply or ground");
            }
            None
        }
        Stated::Cleared(c) => {
            if c.rows.is_empty() {
                return Some("clear(): name the rows to keep clear".to_string());
            }
            for name in &c.rows {
                if blank(name) {
                    return wrong(&format!("{} names no row", repr(name)));
                }
            }
            named_twice(statement, &c.rows)
        }
    }
}

/// `statement` naming the items of `items` that it names twice, None for
/// none.
fn named_twice(statement: &Stated, items: &[String]) -> Option<String> {
    let again = twice(items);
    (!again.is_empty()).then(|| format!("{statement}: names {} twice", again.join(" and ")))
}

/// The descriptor's metals, in its order (`Tech.metals`).
fn metals(tech: &Tech) -> &[String] {
    &tech.pdk().layout.metals
}

/// Why `statement`'s layers aren't metals that a width sizes on `tech`:
/// each from the second metal up; None if they are, or if it names none
/// (`layers_problem`).
pub fn layers_problem(tech: &Tech, statement: &Widened) -> Option<String> {
    let metals = metals(tech);
    for layer in &statement.layers {
        if metals.first() == Some(layer) {
            return Some(format!(
                "{statement}: {layer} is no layer that a width sizes: its wires are the \
                 contacts' stubs and straps, which keep their least, and a rail's height is \
                 place_rows's rail_widths"
            ));
        }
        if !metals.contains(layer) {
            let kind = if tech.is_cut(layer) {
                "a cut, not a metal".to_string()
            } else {
                format!("no metal of {}", tech.name())
            };
            return Some(format!(
                "{statement}: {layer} is {kind}; a width sizes {}",
                metals[1..].join(", ")
            ));
        }
    }
    None
}

/// The metals whose wires `statement` sizes on `tech`: those that it names,
/// or every metal from "m2" up (`sized_layers`).
pub fn sized_layers(tech: &Tech, statement: &Widened) -> Vec<String> {
    if statement.layers.is_empty() {
        metals(tech)[1..].to_vec()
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
/// `name`, whose nets are `nets`, on `tech`: a layer that isn't a metal
/// from "m2" up, a net that isn't one of them, or one that another width
/// statement sizes otherwise; None if it can be stated
/// (`block_width_problem`).
pub fn block_width_problem(
    tech: &Tech,
    statement: &Widened,
    stated: &[Stated],
    nets: &BTreeSet<&str>,
    name: &str,
) -> Option<String> {
    if let Some(wrong) = layers_problem(tech, statement) {
        return Some(wrong);
    }
    let unknown: Vec<String> = side(&statement.nets)
        .into_iter()
        .filter(|n| !nets.contains(n.as_str()))
        .collect();
    if !unknown.is_empty() {
        let are = if unknown.len() == 1 {
            "is not a net"
        } else {
            "are not nets"
        };
        return Some(format!(
            "{statement}: {} {are} of {name}",
            unknown.join(" and ")
        ));
    }
    for other in stated {
        let Stated::Widened(other) = other else {
            continue;
        };
        if other.nm == statement.nm && other.layers == statement.layers {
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
            return Some(format!(
                "{statement}: {} {are} already {} um wide ({other}): a net's wires are one width",
                both.join(" and "),
                um(other.nm)
            ));
        }
        let layers = if other.layers.is_empty() {
            "every metal from m2 up".to_string()
        } else {
            other.layers.join(", ")
        };
        return Some(format!(
            "{statement}: {} {are} already sized on {layers} ({other}): one statement sizes a \
             net's wires",
            both.join(" and ")
        ));
    }
    None
}

/// Why `statement`, a shield or a spacing, isn't stated with `stated`,
/// which includes it: a spacing of a net from its own shield; None if it
/// can be stated (`spaced_from_shield`).
pub fn spaced_from_shield(statement: &Stated, stated: &[Stated]) -> Option<String> {
    for held in stated {
        let Stated::Shielded(shield) = held else {
            continue;
        };
        for apart in stated {
            let Stated::Spaced(spacing) = apart else {
                continue;
            };
            let has = |nets: &[String], net: &String| nets.contains(net);
            if (statement == held || statement == apart)
                && ((has(&spacing.a, &shield.net) && has(&spacing.b, &shield.by))
                    || (has(&spacing.b, &shield.net) && has(&spacing.a, &shield.by)))
            {
                return Some(format!(
                    "{spacing}: {} shields {} ({shield}) within room for another wire of it, \
                     which a spacing of the two contradicts once it asks for that room (from 3 \
                     times the least spacing, where a layer's wires are as wide as its \
                     spacing) and short of it narrows: state one or the other",
                    shield.by, shield.net
                ));
            }
        }
    }
    None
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

/// Why `statement` isn't stated of block `name`, whose schematic's module
/// is `module`, finished where `frozen`: a member that isn't its MOSFET, or
/// members that aren't one of its matched groups that asks for the same
/// metal; None if it can be stated (`block_same_metal_problem`).
pub fn block_same_metal_problem(
    module: &Module,
    name: &str,
    frozen: bool,
    statement: &SameMetal,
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
    let groups: Vec<_> = netlist(module)
        .intents
        .iter()
        .filter_map(|i| match &i.kind {
            Some(intent::Kind::Match(group)) => Some(group),
            _ => None,
        })
        .filter(|group| {
            group
                .members
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == members
        })
        .collect();
    if groups.is_empty() {
        return Some(format!(
            "{statement}: {} aren't a matched group of {name}'s, whose intent it serves",
            statement.members.join(" and ")
        ));
    }
    let equal = match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
    if !groups
        .iter()
        .any(|g| g.geometry.iter().any(|k| k.to_i32() == equal))
    {
        return Some(format!(
            "{statement}: the group {} doesn't ask for the same metal (EqualMetalCoverage, \
             which the moderate and precise presets include), the intent that it serves",
            statement.members.join("/")
        ));
    }
    None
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
    let nets: BTreeSet<&str> = netlist(module).nets.iter().map(String::as_str).collect();
    block_width_problem(tech, statement, &all, &nets, name)
}

/// Why `shape` can't be drawn as routing in block `name`'s layout, whose
/// schematic's module is `module`, on `tech`: a layer that the PDK hasn't,
/// or a net that the schematic hasn't; None if it can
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
            repr(shape.layer)
        ));
    }
    if !shape.net.is_empty() && !netlist(module).nets.iter().any(|n| n == shape.net) {
        return Some(format!("{name} has no net {}", repr(shape.net)));
    }
    None
}

/// The gates of `statement`'s members, each its fingers' channels among a
/// cell's own `shapes`, as fingers.py's `channels` reads them, by member,
/// in the statement's order, each member once (`gates`).
pub fn gates(
    shapes: &[Shape<'_>],
    statement: &SameMetal,
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, Vec<Rect>)> {
    let mut found: Vec<(String, Vec<Rect>)> = Vec::new();
    for member in &statement.members {
        set_in(&mut found, member.clone(), Vec::new());
    }
    for (device, channel) in fingers::channels(shapes, mosfets) {
        if let Some((_, channels)) = found.iter_mut().find(|(m, _)| *m == device) {
            channels.push(channel);
        }
    }
    found
}

/// Each member's share of its gate area, its channels `found`, under the
/// shapes of `covering` on `layer`, of any net, as the matching test's
/// same metal measures it (`shares`): exact, as the Python's int, the
/// areas and their sums of any size, and their quotient the float nearest
/// it (`quotient`).
pub fn shares(
    found: &[(String, Vec<Rect>)],
    covering: &[Shape<'_>],
    layer: &str,
) -> Vec<(String, f64)> {
    let on: Vec<Shape<'_>> = covering
        .iter()
        .filter(|s| s.layer == layer)
        .copied()
        .collect();
    found
        .iter()
        .map(|(member, channels)| {
            let covered = covered_area(channels, &on);
            let total: BigInt = channels.iter().map(area_of).sum();
            (member.clone(), quotient(&covered, &total))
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
/// 0, and its sign the quotient's, -0.0 too. The quotient is rounded once,
/// at the unit in the last place that its magnitude has as a double, and the
/// double made from that whole number and its exponent, so that nothing
/// underflows or overflows on the way. Panics where `d` is 0, as Python
/// raises ZeroDivisionError, and where the rounded quotient passes the
/// largest double, as Python raises OverflowError, in their words.
pub fn quotient(n: &BigInt, d: &BigInt) -> f64 {
    assert!(!d.is_zero(), "ZeroDivisionError: division by zero");
    let negative = (n.sign() == Sign::Minus) != (d.sign() == Sign::Minus);
    let (a, b) = (n.magnitude(), d.magnitude());
    let bits = |v: &BigUint| i64::try_from(v.bits()).expect("a count of bits");
    // 2^(e - 1) < a / b < 2^(e + 1), for a and b not 0.
    let e = bits(a) - bits(b);
    assert!(
        e <= 1025,
        "OverflowError: integer division result too large for a float"
    );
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
        assert!(
            biased < 2047,
            "OverflowError: integer division result too large for a float"
        );
        if q < 1 << 52 {
            // A subnormal, its exponent the least: its bits are q.
            f64::from_bits(q)
        } else {
            let exponent = u64::try_from(biased).expect("a normal's exponent");
            f64::from_bits((exponent << 52) | (q - (1 << 52)))
        }
    };
    if negative { -magnitude } else { magnitude }
}

/// Each conductor of `COVERING` on which the shares of the members' gate
/// area, their channels `found`, under `covering` are further apart than
/// `EQUAL_METAL`, with each member's share, the most first, then by name
/// (`unequal_shares`). The spread is the shares' float difference, held to
/// `EQUAL_METAL + 1e-12` by the same IEEE operations as the Python's, and
/// each share and the spread are written as Python's ".3g" writes them.
/// Panics where `found` holds no member, in the words of the ValueError
/// that Python's `max` raises, and where a member has no channel, as
/// `shares` does.
pub fn unequal_shares(found: &[(String, Vec<Rect>)], covering: &[Shape<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    for layer in COVERING {
        let share = shares(found, covering, layer);
        let values = || share.iter().map(|(_, v)| *v);
        let empty = "max() iterable argument is empty";
        let most = values().reduce(f64::max).expect(empty);
        let least = values().reduce(f64::min).expect(empty);
        let spread = most - least;
        if spread <= EQUAL_METAL + 1e-12 {
            continue;
        }
        let mut ranked: Vec<&(String, f64)> = share.iter().collect();
        // Python's sort by (-share, member), equal shares equal.
        ranked.sort_by(|a, b| {
            let by_share = b.1.partial_cmp(&a.1).expect("a share, no NaN");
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
    problems
}

/// The area of `channels` under `shapes`, the union of their parts over
/// each channel, which don't overlap (`covered_area`), summed exactly, as
/// the Python's int. Panics where a channel's union passes the 128 bits in
/// which the rules measure an area, as the Python's `union_area` raises
/// OverflowError.
pub fn covered_area(channels: &[Rect], shapes: &[Shape<'_>]) -> BigInt {
    channels
        .iter()
        .map(|g| {
            let parts: Vec<Rect> = shapes.iter().filter_map(|s| clipped(&s.rect, g)).collect();
            BigInt::from(union_area(&parts).expect("OverflowError: an area past 128 bits"))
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
/// (`_with_a_space`).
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
/// a layer whose name holds a space (`_with_a_space`).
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
/// circuit's validation refuses of a net (`_with_a_space`): where the Python told
/// its stretches apart by their words, which such a name can't keep apart,
/// it raised a bare ValueError.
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
        repr(n),
        repr(other)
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
