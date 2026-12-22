// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows placed, none of them routed (rows/native.py's `place` and
//! `place_frames`, which [`place`] and [`place_frames`] are): rows of
//! transistors, of taps, of resistors, of a capacitor, of capacitor
//! units and of a diode, from the top down, one frame about its axis, or
//! frames side by side.
//!
//! A row of transistors or taps goes through the stages before it: the
//! rows' checks, the mirroring, the planning, the building, the stacking,
//! the rings and the rows' taps. A passive row is one drawing of the
//! devices' (`passives::resistors`, `passives::capacitor`, units of
//! capacitors, [`crate::units`], or `passives::diode`), centred on the
//! axis, which stacks among
//! them, and a tap row among passive rows alone is a substrate tie, which
//! spans them. A row of cells (`instances`) is the
//! cells that its blocks' own layouts drew, side by side, centred on the
//! axis or mirror images about it, placed across by the meets between rows
//! of cells, which join neighbouring rows across a pinned gap, their pins
//! touching once stacked, and by the line-ups between them, which join
//! nothing. It stacks among the rows by the rules between its cells'
//! shapes and theirs where they face, outside wells, and tap rows of no
//! transistors stand beside it, each a substrate tie. No shape
//! of it is the rows': its pins are its contacts, its bound stands for the
//! layers below the routing's metals, its cells' shapes on `m1` to `m5`
//! and the cuts between them are objects of their nets, and its cells'
//! placements are what the drawing step places. The rows placed give
//! their contacts and their pins' windows on their metal
//! (`placed::window`), the objects that a lowering's orders name, the rows
//! that own each shape, the edges of the implants, wells and guard rings'
//! taps that none owns and of the guard rings' conductor pieces, each of
//! which a row owns and whose top stands by the row above, the latch-up
//! reaches and steps, and each gap's least.
//!
//! Every answer is Python's: the shapes in the order that native.py drew
//! them, a dict's entries in the order of their keys' first insertion,
//! Python's sorts, set orders and divisions, and the errors' words.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_rust_proto::ledare::Mosfet;
use devices::passives::{self, Capacitor, Diode, Drawing, Resistor};
use devices::{Rect, Shape, Unit, mos, primitives};
use ledare_literals::quoted;
use physical_interface::{
    Region, format_quarter_nm, placed_site_effective_orientation, placed_site_strip_rect,
    rect_midline_quarter_nm,
};
use physical_interface_rust_proto::ledare::{Axis, MatingEnd, SiteOrigin};
use placed::{
    Align, AlignLink, Apart, Edges, Gap, MatchedGroup, MatchedMember, PlacedChannels, Reach,
    StepReach, Stepped,
};
use python_format::{format_fixed, format_g, true_divide};
use tech::{LeastRows, Tech};

use crate::checking::{self, Devices, Problem};
use crate::declarations::{
    CapacitorUnits, Capacitors, CellRow, Diodes, FilterScope, Half, Instances, LineUp, Meet, Pins,
    Resistors, RowImage, SiteCandidate, Taps, capacitor_units_repr, capacitors_repr, diodes_repr,
    instances_repr, line_up_repr, located, meet_repr, one_diode, pins_repr, resistor_images,
    resistors_repr, resolve_pin_site_filter, unit_count, unit_turn,
};
use crate::instances::{self as cells, Children, Named, Pairs, PlacedInstanceInfo};
use crate::planning::{self, MosRow};
use crate::stacking::{self, Second, Setter, Stacked};
use crate::taps::{self as row_taps, Held, Hold, Limits};
use crate::text::{Value, tuple};
use crate::{Error, Result, building, mirroring, rings, runs, seams, uncontacted, units};

/// A native row's declaration: transistors or taps, resistors, a
/// capacitor, capacitor units, a diode, a row of cells, or any other item given
/// among the rows, by the name that it has, which placement refuses
/// (native.py's `Native`).
#[derive(Clone, Debug, PartialEq)]
pub enum Native {
    Cell(CellRow),
    Resistors(Resistors),
    Capacitors(Capacitors),
    CapacitorUnits(CapacitorUnits),
    Diodes(Diodes),
    Instances(Instances),
    Other(Value),
}

impl Native {
    /// Its name as Python's `getattr(row, "name", None)` reads it.
    pub fn name_value(&self) -> Value {
        match self {
            Native::Cell(CellRow::Taps(t)) => Value::Str(t.name.clone()),
            Native::Cell(CellRow::Transistors(t)) => Value::Str(t.name.clone()),
            Native::Resistors(r) => r.name.clone(),
            Native::Capacitors(c) => c.name.clone(),
            Native::CapacitorUnits(u) => u.name.clone(),
            Native::Diodes(d) => d.name.clone(),
            Native::Instances(i) => i.name.clone(),
            Native::Other(name) => name.clone(),
        }
    }

    /// Its name, where it is a str.
    fn name(&self) -> String {
        match self.name_value() {
            Value::Str(name) => name,
            other => other.repr(),
        }
    }

    /// Its passive devices, a passive row's, each once: a row of units'
    /// capacitors.
    fn passives(&self) -> Option<Vec<String>> {
        match self {
            Native::Resistors(r) => Some(r.names()),
            Native::Capacitors(c) => Some(c.names.clone()),
            Native::CapacitorUnits(u) => Some(u.names()),
            Native::Diodes(d) => Some(d.names.clone()),
            _ => None,
        }
    }

    /// Whether it stacks among the rows as one drawing, outside wells: a
    /// passive row or a row of cells, of no transistor or tap.
    fn drawn_whole(&self) -> bool {
        matches!(
            self,
            Native::Resistors(_)
                | Native::Capacitors(_)
                | Native::CapacitorUnits(_)
                | Native::Diodes(_)
                | Native::Instances(_)
        )
    }

    /// Where it was written, which its refusals stand after; None for
    /// nowhere, and for an item that is no declaration.
    pub fn source(&self) -> Option<&str> {
        match self {
            Native::Cell(CellRow::Taps(t)) => t.source.as_deref(),
            Native::Cell(CellRow::Transistors(t)) => t.source.as_deref(),
            Native::Resistors(r) => r.source.as_deref(),
            Native::Capacitors(c) => c.source.as_deref(),
            Native::CapacitorUnits(u) => u.source.as_deref(),
            Native::Diodes(d) => d.source.as_deref(),
            Native::Instances(i) => i.source.as_deref(),
            Native::Other(_) => None,
        }
    }

    /// The declaration as the code that makes it, its repr.
    pub fn code(&self) -> String {
        match self {
            Native::Cell(row) => row.code(),
            Native::Resistors(r) => resistors_repr(r),
            Native::Capacitors(c) => capacitors_repr(c),
            Native::CapacitorUnits(u) => capacitor_units_repr(u),
            Native::Diodes(d) => diodes_repr(d),
            Native::Instances(i) => instances_repr(i),
            Native::Other(value) => value.repr(),
        }
    }
}

/// A gap as stated: pinned, at least a number of nm, or any other value as
/// given, which placement refuses.
#[derive(Clone, Debug, PartialEq)]
pub enum StatedGap {
    Nm(i64),
    AtLeast(i64),
    Other(Value),
}

impl StatedGap {
    /// The gap, where it is one: a pinned gap, an int's of a subclass of
    /// int's among them, or one at least a value.
    fn gap(&self) -> Option<Gap> {
        match self {
            StatedGap::Nm(nm) => Some(Gap::Pinned(*nm)),
            StatedGap::AtLeast(nm) => Some(Gap::AtLeast(*nm)),
            StatedGap::Other(value) => value.int().map(Gap::Pinned),
        }
    }

    /// Its length in nm: a pinned gap's, or the least of one at least a
    /// value.
    fn nm(&self) -> i64 {
        match self.gap() {
            Some(Gap::Pinned(nm) | Gap::AtLeast(nm)) => nm,
            None => 0,
        }
    }

    /// As Python's repr writes it.
    fn repr(&self) -> String {
        match self {
            StatedGap::Other(value) => value.repr(),
            gap => gap.gap().expect("a gap").to_string(),
        }
    }

    /// Whether a frame's rows refuse it, as native.py's `isinstance(gap,
    /// int)`, no bool, refused it: no gap, or a pinned one below 0.
    pub(crate) fn wrong(&self) -> bool {
        match self.gap() {
            Some(Gap::Pinned(nm)) => nm < 0,
            Some(Gap::AtLeast(_)) => false,
            None => true,
        }
    }
}

/// A frame of `place_frames`, as `frame` writes it: its name, its rows
/// from the top down and the gaps between them, as stated, and the pairs
/// of its rows of a capacitor that a symmetry statement of it makes each
/// other's images (declarations.proto's `DeclaredFrame.images`), which only
/// a stick diagram writes.
///
/// Mirrored: `ledare.layout.rows.native.Frame`.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub name: String,
    pub rows: Vec<Native>,
    pub gaps: Vec<StatedGap>,
    pub images: Vec<RowImage>,
}

/// Which end of a half-row's contacts a [`PinPart`] selects from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinPartEnd {
    Inner,
    Outer,
}

/// One `inner(...)` or `outer(...)` slice applied to a half-row contact set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinPart {
    pub end: PinPartEnd,
    pub count: i64,
}

impl PinPart {
    fn take<T: Copy>(&self, members: &[T]) -> Option<Vec<T>> {
        if self.count == 0 {
            return None;
        }
        let count = usize::try_from(self.count.unsigned_abs()).ok()?;
        let len = members.len();
        let kept = if self.count > 0 {
            (count <= len).then_some(count)?
        } else {
            (count < len).then(|| len - count)?
        };
        Some(match self.end {
            PinPartEnd::Inner => members[..kept].to_vec(),
            PinPartEnd::Outer => members[len - kept..].to_vec(),
        })
    }

    fn word(&self) -> &'static str {
        match self.end {
            PinPartEnd::Inner => "inner",
            PinPartEnd::Outer => "outer",
        }
    }
}

/// One end of a vertical alignment link between frames
/// (`declarations.proto`'s `AlignAnchor`): a frame's top row's top, its
/// bottom row's bottom, the horizontal axis (or rail middle) of one named row,
/// a placed child's transformed horizontal landmark, a straight horizontal
/// placed site midline, or the midpoint of two parallel horizontal conductors
/// in one frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclaredAlignAnchor {
    Top,
    Bottom,
    Row(String),
    Landmark {
        instance: String,
        landmark: String,
    },
    Site {
        instance: String,
        port: String,
        site: String,
    },
    ContactSet {
        pins: Pins,
        parts: Vec<PinPart>,
    },
    MidlinePair(Box<DeclaredAlignAnchor>, Box<DeclaredAlignAnchor>),
}

/// One vertical alignment link between two frames (`declarations.proto`'s
/// `AlignLink`): frame `frame` (`1..n-1`)'s `anchor` aligns with frame
/// `reference` (its parent in a spanning tree rooted at frame `0`)'s
/// `ref_anchor`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredAlignLink {
    pub frame: usize,
    pub reference: usize,
    pub anchor: DeclaredAlignAnchor,
    pub ref_anchor: DeclaredAlignAnchor,
}

/// The members and passive rows of one `exclude_fill` group
/// (`Declarations.fill_groups`): rows of cells' instances, whose cells'
/// fill markers keep no space from each other's (`instances::drawn_in`),
/// and passive rows' names, whose fill exclusions keep none where no row
/// of cells stands between them ([`fill_groups`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FillGroup {
    pub instances: Vec<String>,
    pub rows: Vec<String>,
    pub source: Option<String>,
}

/// What the placement reads beside the declarations: the PDK's rules and
/// the rows' figures that the layout keeps at the PDK's least; the
/// schematic's MOSFETs, PDK resistors, PDK capacitors and PDK diodes, by
/// name; its
/// instances, the cells of their blocks and the modules of those; its
/// devices whose cuts the rows enclose as a matched device's; its matched
/// groups that ask for the same current direction; and the nets that keep
/// single cuts.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub tech: &'a Tech,
    pub least: LeastRows,
    pub devices: &'a Devices,
    /// The module's ground ports, which a tap row of no transistor's bulk
    /// ties the substrate to (`checking::substrate_tie`).
    pub grounds: &'a checking::Grounds,
    pub resistors: &'a BTreeMap<String, Resistor>,
    pub capacitors: &'a BTreeMap<String, Capacitor>,
    pub diodes: &'a BTreeMap<String, Diode>,
    /// What rows of cells place (`instances::Children`).
    pub children: Children<'a>,
    pub matched: &'a BTreeSet<String>,
    pub current: &'a [Vec<String>],
    pub single: &'a [String],
    /// Every name that the layout's statements of single cuts name (`at`),
    /// of which the rows draw each that names one of their heads, by its
    /// gate terminal's pin, with one cut (`PlaceRequest.single_at`).
    pub single_at: &'a [String],
    /// By row, the nets whose sources' and drains' contacts in it no wire,
    /// rail or strap takes, whose pads the row draws at their least area
    /// (`PlaceRequest.untaken`, `mos::RowOptions::untaken`).
    pub untaken: &'a BTreeMap<String, Vec<String>>,
    /// What the rows' rule reads of the block's module: its series nodes,
    /// by net, each with its two MOSFETs, of which it draws a shared region
    /// without a contact where a row's groups meet so
    /// ([`uncontacted::joins`]), and its matched groups, which it keeps
    /// contacted alike ([`uncontacted::alike`]).
    pub uncontacted: &'a uncontacted::Circuit,
    /// Whether the layout is a procedural layout, whose words the refusal
    /// of an untaken contact uses (`PlaceRequest.script`).
    pub script: bool,
    /// A digest of what the rows are placed of but their gaps, which the
    /// least placement's measures are kept by ([`MEASURED`]): of the
    /// request, its gaps and the gaps found left out
    /// (`messages::rows_digest`).
    pub rows: (u64, u64),
    /// The `exclude_fill` groups (`Declarations.fill_groups`): rows of
    /// cells' instances, whose cells' fill markers keep no space from each
    /// other's (`instances::drawn_in`), and passive rows' names, whose
    /// rows' fill exclusions keep none where no row of cells stands between
    /// them ([`fill_groups`]).
    pub fill_groups: &'a [FillGroup],
    /// Of each capacitor that the layout and its subcells draw in part, the
    /// units that the layout's own rows of capacitor units are to draw
    /// (`PlaceRequest.units`): [`units_counted`] holds them to these, and
    /// to its multiplier a capacitor that isn't here.
    pub units: &'a BTreeMap<String, i64>,
}

/// One frame's structured row problems, with the frame's name ("" where one
/// frame is placed) and its index among the frames.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameProblems {
    pub problems: Vec<Problem>,
    pub frame: String,
    pub index: usize,
}

/// Why the rows can't be placed: the rows' own problems of one frame's
/// rows of transistors and taps (`checking::native_problems` or planned
/// finger-width checks), with the frame's name, "" where one frame is
/// placed, and its index; multiple frames' problems when more than one
/// frame of `place_frames` fails together; or an error of the stages', a
/// `RowsError` among them.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Problems {
        problems: Vec<Problem>,
        frame: String,
        index: usize,
    },
    FramesProblems(Vec<FrameProblems>),
    Error(Error),
    /// Another of Python's errors, by its class's name, with its words.
    Raised(&'static str, String),
    /// A declaration that Python's own constructor refuses with a
    /// `DeclarationError`, with its words.
    Declaration(String),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Error(error)
    }
}

impl From<devices::Error> for Failure {
    fn from(error: devices::Error) -> Self {
        Failure::Error(error.into())
    }
}

impl From<tech::Error> for Failure {
    fn from(error: tech::Error) -> Self {
        Failure::Error(error.into())
    }
}

impl From<geometry::Empty> for Failure {
    fn from(empty: geometry::Empty) -> Self {
        Failure::Error(empty.into())
    }
}

type Placing<T> = std::result::Result<T, Failure>;

fn refused<T>(words: impl Into<String>) -> Placing<T> {
    Err(Failure::Error(Error::Rows(words.into())))
}

/// A row's named landing on its metal (native.py's `NativeContact`).
///
/// Mirrored: `ledare.layout.rows.native.NativeContact`.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub name: String,
    pub shape: Shape,
    pub region: Rect,
    /// "gate", "sd", "rail" or "terminal".
    pub kind: &'static str,
    pub up: Option<bool>,
    pub matched: bool,
    /// Whether it is a rail that runs bottom to top, a cell's rail pin
    /// after a quarter turn (`instances::Pin::upright`).
    pub upright: bool,
    /// The cuts that no via of the routing may draw on its metal or on
    /// metal of its layer joined to it, each with why: a cell's pin's
    /// (`instances::Pin::no_cuts`); none of any other contact.
    pub no_cuts: Vec<(String, String)>,
    /// The drawing of the cell's that drew a cell's pin, its path in the
    /// cell (`instances::Pin::scope`), which a layout that passes the pin
    /// on composes with the cell's instance; "" of any other contact.
    pub scope: String,
    /// Of a passive device's terminal or a placed cell's pin, the device's
    /// or instance's name (such as `"R1"` or `"X3"`) and its base terminal's
    /// or port's name (such as `"a"` or `"y"`, dropping the `.k` unit index on
    /// `capacitor_units` so `C1.a.3` carries `("C1", "a")`, and shared across
    /// all shapes of a multi-shape cell port); `""` of a transistor contact or
    /// a tap or body rail.
    pub device: String,
    pub terminal: String,
    /// Site key on a checked child block interface (`""` for single unnamed
    /// site or legacy/device contacts).
    pub site_key: String,
    /// Whether this contact is an optional site on a checked child interface.
    pub optional_site: bool,
    /// Exact canonical region in layout coordinates for a checked child site.
    pub site_region: Option<Region>,
    /// Transformed straight-conductor orientation for a checked child site.
    pub site_orientation: Axis,
    /// Transformed designated-conductor strip rectangle in layout coordinates
    /// when `Site.designated` is set.
    pub site_designated_rect: Option<Rect>,
    /// Transformed designated-conductor orientation in layout coordinates when
    /// `Site.designated` is set.
    pub site_designated_orientation: Axis,
    /// Transformed mating and continuation ends of `Site.designated` in layout
    /// coordinates.
    pub site_mating_ends: Vec<MatingEnd>,
    /// Direct schematic child `SiteOrigin`s carried by this placed site.
    pub site_origins: Vec<SiteOrigin>,
    /// True iff this contact was projected from a checked `PhysicalInterface`.
    pub checked_site: bool,
}

impl Contact {
    /// The name of its supporting rectangle among the objects:
    /// `NativeContact.obstacle`.
    pub fn obstacle(&self) -> String {
        format!("native.{}", self.name)
    }
}

/// A row's checked tap distance as placed (native.py's `TapDistance`).
///
/// Mirrored: `ledare.layout.rows.native.TapDistance`.
#[derive(Clone, Debug, PartialEq)]
pub struct TapDistance {
    pub furthest: ::taps::Furthest,
    pub limit: i64,
    pub taps: Vec<String>,
}

impl TapDistance {
    /// Moved by (dx, dy): `TapDistance.moved`.
    pub fn moved(&self, dx: i64, dy: i64) -> TapDistance {
        let mut furthest = self.furthest;
        furthest.x += dx as f64;
        furthest.y += dy as f64;
        TapDistance {
            furthest,
            ..self.clone()
        }
    }

    /// Its words: `TapDistance.describe`.
    pub fn describe(&self) -> String {
        let far = &self.furthest;
        let rows = if self.taps.len() == 1 {
            "tap row"
        } else {
            "tap rows"
        };
        format!(
            "furthest point ({}, {}) um, tap distance {} um, limit {} um, held by {rows} {}",
            format_g(far.x / 1000.0),
            format_g(far.y / 1000.0),
            format_fixed(far.distance / 1000.0, 3),
            format_g(true_divide(self.limit, 1000)),
            self.taps.join(" and ")
        )
    }
}

/// A cell that a row of cells places, as the drawing step places it
/// in the layout's cell (native.py's `NativePlacement`): its instance, its
/// cell, its module's name, and its placement there.
///
/// Mirrored: `ledare.layout.rows.native.NativePlacement`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellPlacement {
    pub name: String,
    pub cell: String,
    pub transform: geometry::Transform,
}

/// One placed declaration (native.py's `NativeRow`): its index among the
/// rows as declared, its name, active region, envelope, contacts left to
/// right and rail, its own nets, how far up it moved, its frame, a passive
/// row's clearance, its tap distance, its boxes of one net's metal, a
/// transistor row's plan and a row of cells' placements, left to right.
///
/// Mirrored: `ledare.layout.rows.native.NativeRow`.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub declaration: Native,
    pub name: String,
    pub active: Rect,
    pub envelope: Rect,
    pub contacts: Vec<Contact>,
    pub rail: Option<Contact>,
    pub nets: BTreeSet<String>,
    pub offset: i64,
    pub frame: String,
    pub clearance: i64,
    pub tap_distance: Option<TapDistance>,
    pub metal: Vec<(String, String)>,
    pub plan: Option<MosRow>,
    pub placements: Vec<CellPlacement>,
    /// The MOSFET markers over the row, sorted, in a frame whose rows stand
    /// under two sets of markers or more (placed.proto's `Row.markers`);
    /// none in any other frame, whose rows stand under its class's.
    pub markers: Vec<String>,
    /// Checked child interface metadata (transformed landmarks and authored
    /// port order) for direct checked child instances placed in this row.
    pub placed_instances: Vec<PlacedInstanceInfo>,
    /// Twice the horizontal symmetry axis height (`2 * y`, in placed cell nm)
    /// for a single-subcell row of cells whose subcell recorded
    /// `Geometry.twice_axis_y` and is not rotated by 90 or 270 degrees.
    pub subcell_twice_axis_y: Option<i64>,
}

/// A frame as placed beside the others (native.py's `NativeFrame`).
///
/// Mirrored: `ledare.layout.rows.native.NativeFrame`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedFrame {
    pub name: String,
    pub rows: Vec<String>,
    pub offset: i64,
    pub envelope: Rect,
    pub extent: Rect,
    pub shapes: Vec<Shape>,
    /// The fill markers of its rows of cells' cells of an `exclude_fill`
    /// group, each within its cell's stated areas, its stated areas among
    /// them, with the group ([`CellShape::group`]): one group's shapes in
    /// two frames keep the fill exclusion's space, which a lowering reads
    /// too.
    pub markers: Vec<(Shape, usize)>,
    /// The fill exclusions that its groups' statements draw over boxes of
    /// its cells' stated areas ([`Bridge`]), which a lowering keeps the
    /// other frames' from too.
    pub bridges: Vec<Bridge>,
    /// The frame's MOSFET device class, omitted ("") when it has none or is
    /// the descriptor's one marker-free class (`Tech::base_mos_class`).
    pub device_class: String,
}

/// A guard ring as placed (native.py's `NativeRing`).
///
/// Mirrored: `ledare.layout.rows.native.NativeRing`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub name: String,
    pub net: String,
    pub kind: String,
    pub taps: (String, String),
    pub rows: Vec<String>,
    pub columns: (Rect, Rect),
    pub shapes: Vec<Shape>,
    pub around: String,
}

impl Ring {
    /// Moved by (dx, dy): `NativeRing.moved`.
    pub fn moved(&self, dx: i64, dy: i64) -> Ring {
        Ring {
            columns: (self.columns.0.moved(dx, dy), self.columns.1.moved(dx, dy)),
            shapes: self.shapes.iter().map(|s| moved(s, dx, dy)).collect(),
            ..self.clone()
        }
    }
}

/// A shape as Python's dict keys compare it: its layer, rectangle and net.
type Key = (String, Rect, String);

fn key(shape: &Shape) -> Key {
    (shape.layer.clone(), shape.rect, shape.net.clone())
}

/// A Python dict keyed by shapes: its entries in the order of their keys'
/// first insertion, a key inserted again keeping its place and its first
/// shape.
#[derive(Clone, Debug, PartialEq)]
pub struct ByShape<V> {
    pub entries: Vec<(Shape, V)>,
    at: HashMap<Key, usize>,
}

impl<V> Default for ByShape<V> {
    fn default() -> Self {
        ByShape {
            entries: Vec::new(),
            at: HashMap::new(),
        }
    }
}

impl<V: Clone> ByShape<V> {
    fn insert(&mut self, shape: &Shape, value: V) {
        match self.at.get(&key(shape)) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.at.insert(key(shape), self.entries.len());
                self.entries.push((shape.clone(), value));
            }
        }
    }

    pub fn get(&self, shape: &Shape) -> Option<&V> {
        self.at.get(&key(shape)).map(|&i| &self.entries[i].1)
    }

    fn update(&mut self, other: &ByShape<V>) {
        for (s, v) in &other.entries {
            self.insert(s, v.clone());
        }
    }

    fn mapped(&self, f: impl Fn(&Shape) -> Shape) -> ByShape<V> {
        let mut out = ByShape::default();
        for (s, v) in &self.entries {
            out.insert(&f(s), v.clone());
        }
        out
    }
}

/// A Python dict keyed by strs, in the order of its keys' first insertion.
#[derive(Clone, Debug, PartialEq)]
pub struct ByName<V> {
    pub entries: Vec<(String, V)>,
    at: HashMap<String, usize>,
}

impl<V> Default for ByName<V> {
    fn default() -> Self {
        ByName {
            entries: Vec::new(),
            at: HashMap::new(),
        }
    }
}

impl<V: Clone> ByName<V> {
    fn insert(&mut self, name: &str, value: V) {
        match self.at.get(name) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.at.insert(name.to_string(), self.entries.len());
                self.entries.push((name.to_string(), value));
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&V> {
        self.at.get(name).map(|&i| &self.entries[i].1)
    }

    fn update(&mut self, other: &ByName<V>) {
        for (k, v) in &other.entries {
            self.insert(k, v.clone());
        }
    }
}

/// The rows placed (native.py's `NativeRows`): every field of it, as the
/// placement computes it.
///
/// Mirrored: `ledare.layout.rows.native.NativeRows`.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub rows: Vec<Row>,
    pub shapes: Vec<Shape>,
    /// Where each ring's shapes start among `shapes`, as rings' shapes
    /// are drawn after the rows', ring by ring.
    pub ring_shapes: Vec<usize>,
    pub fingers: ByName<i64>,
    pub dummies: Vec<Mosfet>,
    pub pins: ByName<Shape>,
    pub objects: ByName<Rect>,
    pub description: String,
    pub object_layers: ByName<Vec<String>>,
    pub anchors: ByName<String>,
    pub owners: ByShape<String>,
    pub reaches: Vec<Reach>,
    pub stated: Vec<Gap>,
    /// The gaps as stated, as their reprs write them, which the
    /// description reads.
    pub stated_words: Vec<String>,
    pub strips: ByName<i64>,
    pub plates: ByName<i64>,
    /// Each diode drawn, once.
    pub diodes: ByName<i64>,
    pub object_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' cell's shape's space from the routing's shapes of its
    /// own net, by layer, where less than its own (`object_spaces`):
    /// without Ledare's relaxed space (`instances::Open::net_space`).
    pub object_net_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' bound's spaces between a layer that its cells draw
    /// and a layer of the routing, `(layer, other, nm)`, where the seam asks
    /// more than the rules between them (`instances::Drawn::crosses`).
    pub object_crosses: ByName<Vec<(String, String, i64)>>,
    /// A row of cells' bound's cells, left to right, each its instance and
    /// its box where the row stands it, a subcell's too, which the layout
    /// view draws (`Object.cells`).
    pub object_cells: ByName<Vec<(String, Rect)>>,
    /// The objects that stand for no layer, their `object_layers` empty: a
    /// row of cells' bound for which [`instances::bound_layers`] and the
    /// decks give none, which keeps nothing from the routing.
    pub no_layers: BTreeSet<String>,
    /// The matched groups of the blocks that the rows of cells place, at
    /// any depth, inside subcells too, that a lowering holds, sorted by
    /// name, their members' channels where the rows put them, from the
    /// bottom left (placed.proto's `Rows.matched_groups`, [`crate::matched`]).
    pub matched_groups: Vec<MatchedGroup>,
    /// The channels that the rows of cells' cells draw, at any depth, by
    /// the cell that holds them, sorted by it, each cell's from the bottom
    /// left (placed.proto's `Rows.placed_channels`).
    pub placed_channels: Vec<PlacedChannels>,
    pub frames: Vec<PlacedFrame>,
    pub frame_gaps: Vec<Gap>,
    pub align: Option<Align>,
    pub rings: Vec<Ring>,
    pub least: Vec<i64>,
    pub edges: ByShape<Edges>,
    pub stepped: Vec<Stepped>,
    /// The bounds that passive rows keep beyond their neighbours, which the
    /// gaps' leasts don't hold, each a least between two rows' offsets that
    /// the lowering keeps (placed.proto's `Rows.beyond`,
    /// `stacking::least_apart`); none where no such bound raises a row.
    pub beyond: Vec<Apart>,
    /// The bounds that keep every contributor of a MOSFET marker band inside
    /// the band's outer-row edges (placed.proto's `Rows.marker_bounds`); none
    /// where no frame draws a MOSFET marker band.
    pub marker_bounds: Vec<Apart>,
    /// For a single placed frame, its stored MOSFET device class ("" when
    /// none or the descriptor's one marker-free class); empty on a merged
    /// multi-frame placement whose per-frame classes live on `frames`.
    pub device_class: String,
    /// Of each shape that no row owns and whose figures some MOSFET marker
    /// may change, in a frame whose rows stand under two sets of markers or
    /// more, the rows whose views it is read by, top down (placed.proto's
    /// `Rows.viewed`): an n-well's, the rows of its connected well; a ring's
    /// column tap's, its ring's rows. None in any other frame.
    pub viewed: ByShape<Vec<String>>,
    /// The cuts among `shapes` that stand alone on their layer of a stack
    /// whose count its device's size sets, each with what holds it
    /// (`devices::Sized`; placement.proto's `Placed.sized_cuts`).
    pub sized: Vec<devices::Sized>,
    /// Each resistor's strip and each capacitor's top plate that the
    /// passive rows draw, with its device, where the rows put it
    /// (`Unit`; placement.proto's `Placed.passives`).
    pub units: Vec<Unit>,
    /// Each channel that the transistor rows draw, with its device, "" of a
    /// dummy's, where the rows put it (`mos::Row::channels`; placement.proto's
    /// `Placed.finger_units`).
    pub finger_units: Vec<Unit>,
    /// The cuts of each head that `Given::single_at` names, which the rows
    /// drew with one cut, each by the head's pin (placement.proto's
    /// `Placed.head_cuts`).
    pub head_cuts: Vec<(String, Shape)>,
    /// The shapes of the cells that the rows of cells place, every one at
    /// every depth, on the layout's nets, where the rows put them, as the
    /// stacking reads them (`stacking::Cells`): none of `shapes`, which the
    /// drawing step draws, as it places the cells instead. Frames side by
    /// side keep them from each other's shapes, each owned by its row
    /// ([`facing_frame`]).
    pub cell_shapes: Vec<CellShape>,
}

/// A shape of a cell that a row of cells places, where the rows put it
/// ([`Placement::cell_shapes`]): the shape, its row of cells, and of a fill
/// marker of a cell of an `exclude_fill` group within its cell's stated
/// areas, its stated areas among them, its group (`instances::fill_tags`),
/// whose areas in two rows of the frame the facing keeps as a band across
/// (`placed::facing`, `facing_bands`).
#[derive(Clone, Debug, PartialEq)]
pub struct CellShape {
    pub shape: Shape,
    pub row: String,
    pub group: Option<usize>,
}

/// The fill exclusion that an `exclude_fill` group's statement draws over
/// the box of a frame's cells' stated areas that stand near each other
/// (`placed::cell_rules::bridges`), moving with the row of the area that
/// stands furthest right in it ([`held_bridges`]): the PDK's fill exclusion,
/// the box, its group and that row. Frames side by side keep another
/// frame's fill exclusion its space from it, and the group's shapes in
/// another frame the fill exclusion's space, as cells side by side keep
/// theirs from the box that the cells before them form
/// (`instances::beside_cells`).
#[derive(Clone, Debug, PartialEq)]
pub struct Bridge {
    pub layer: String,
    pub rect: Rect,
    pub group: usize,
    pub row: String,
}

fn moved(shape: &Shape, dx: i64, dy: i64) -> Shape {
    Shape::new(&shape.layer, shape.rect.moved(dx, dy), &shape.net)
}

/// `sized`, size records, each moved as [`moved`] moves its cut.
fn moved_sized(sized: &[devices::Sized], dx: i64, dy: i64) -> Vec<devices::Sized> {
    sized
        .iter()
        .map(|s| devices::Sized {
            cut: moved(&s.cut, dx, dy),
            ..s.clone()
        })
        .collect()
}

/// `units`, a passive drawing's strips and plates or the rows' channels,
/// each moved as [`moved`] moves a shape.
fn moved_units(units: &[Unit], dx: i64, dy: i64) -> Vec<Unit> {
    units.iter().map(|u| u.at(u.rect.moved(dx, dy))).collect()
}

/// Python's `re.fullmatch(r"[A-Za-z0-9_]+", name)`.
fn plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The nets of `rows` that their metal may cross where they are kept clear:
/// their devices' terminals and bulks, of `devices`, and their tap rows'
/// nets (`rows::native::own_nets`).
pub fn own_nets(rows: &[&CellRow], devices: &Devices) -> BTreeSet<String> {
    own_nets_of(
        rows.iter().map(|row| match row {
            CellRow::Taps(t) => Own::Taps(&t.net),
            CellRow::Transistors(t) => Own::Transistors(t.names().map(String::as_str).collect()),
        }),
        |name| devices.get(name),
    )
}

/// What `own_nets` reads of a row: a row of taps' net, or a row of
/// transistors' devices, left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Own<'a> {
    Taps(&'a str),
    Transistors(Vec<&'a str>),
}

/// `own_nets` of the rows as it reads them, each device of the schematic's
/// MOSFETs by its name (`device`), none where it has no such device; which
/// a caller that holds no declarations calls (the techniques' checks,
/// finish/techniques.rs).
pub fn own_nets_of<'a, 'm>(
    rows: impl IntoIterator<Item = Own<'a>>,
    device: impl Fn(&str) -> Option<&'m Mosfet>,
) -> BTreeSet<String> {
    let mut nets = BTreeSet::new();
    for row in rows {
        match row {
            Own::Taps(net) => {
                nets.insert(net.to_string());
            }
            Own::Transistors(names) => {
                for name in names {
                    if let Some(m) = device(name) {
                        nets.extend([m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()]);
                    }
                }
            }
        }
    }
    nets
}

/// The least width that a tap row of `width` (its own, None for none),
/// around a ring where `around`, is drawn at across its length, 0 for what
/// its contacts need: at least the PDK's width for a second ring
/// (`rows::native::tap_width`).
pub fn tap_width(tech: &Tech, width: &Value, around: bool) -> i64 {
    let mut found = if width.truthy() {
        width.whole().unwrap_or(0)
    } else {
        0
    };
    if around && let Some(second) = tech.pdk().layout.second_ring.as_option() {
        found = found.max(second.width_nm);
    }
    found
}

fn taps_width(tech: &Tech, taps: &Taps) -> i64 {
    tap_width(tech, &taps.width, !taps.around.is_empty())
}

/// How tall a tap's rail is drawn: as `stated`, else `least`, but on a
/// matched group's net no less than holds as many rows of a first via's
/// cuts at the PDK's figure as of another via's at the layers' own
/// enclosure (native.py's `_rail_width`).
fn rail_width(tech: &Tech, stated: i64, matched: bool, least: i64) -> Result<i64> {
    if !matched {
        return Ok(stated);
    }
    let conductors = tech.conductors();
    let m1 = conductors
        .iter()
        .position(|c| *c == "m1")
        .ok_or_else(|| Error::value("'m1' is not in list"))?;
    let above = conductors
        .get(m1 + 1)
        .ok_or_else(|| Error::Devices(devices::Error::Index("list index out of range".into())))?;
    let via1 = tech.pdk().layout.cuts[tech.cut_between("m1", above)?].clone();
    let layers = ["m1", via1.above.as_str()];
    let figures: Vec<(String, i64)> = layers
        .iter()
        .map(|layer| {
            Ok((
                layer.to_string(),
                tech.matched_enclosure(layer, &via1.name)?,
            ))
        })
        .collect::<Result<_>>()?;
    let own = primitives::array_inset(tech, &via1.name, &layers, None)?;
    let held = primitives::array_inset(tech, &via1.name, &layers, Some(&figures))?;
    if held <= own {
        return Ok(stated);
    }
    let height = if stated != 0 { stated } else { least };
    let pitch = via1.size_nm + via1.space_nm;
    let rows = devices::floor(height - 2 * own + via1.space_nm, pitch)?.max(1);
    if devices::floor(height - 2 * held + via1.space_nm, pitch)? >= rows {
        return Ok(stated);
    }
    let need = rows * via1.size_nm + (rows - 1) * via1.space_nm + 2 * held;
    let step = 2 * tech.grid();
    Ok(devices::ceil(need, step)? * step)
}

/// The tap row of `declaration` from x0 to x1, in place of `placeholder`:
/// as many rows of contacts as it states, its rail as tall as it states,
/// or the legacy `rail_widths` does, else the least, but on a `matched`
/// group's net as tall as [`rail_width`] asks (native.py's `_tap_row`); its
/// size records name it (`devices::named`).
fn tap_row(
    given: &Given<'_>,
    placeholder: &mos::Row,
    declaration: &Taps,
    x0: i64,
    x1: i64,
    rail_widths: &[(String, i64)],
    matched: bool,
) -> Result<mos::Row> {
    let tech = given.tech;
    let mut rows = declaration.contact_rows.whole().unwrap_or(1);
    let height = taps_width(tech, declaration);
    if height != 0 {
        rows = rows.max(mos::contact_rows_within(tech, height)?);
    }
    let options = |rail_width: i64| mos::TapOptions {
        rail_width,
        contact_rows: rows,
        array_across: false,
        height,
    };
    let least = mos::tap_row(
        tech,
        given.least,
        &placeholder.kind,
        &placeholder.net,
        x0,
        x1,
        options(0),
    )?;
    let rail = least.rail.ok_or_else(|| Error::Assertion(String::new()))?;
    let stated = match &declaration.rail_width {
        Value::None => rail_widths
            .iter()
            .find(|(n, _)| *n == declaration.name)
            .map_or(0, |(_, w)| *w),
        width => width.whole().unwrap_or(0),
    };
    let width = rail_width(tech, stated, matched, rail.height())?;
    let mut drawn = if width == 0 {
        least
    } else {
        mos::tap_row(
            tech,
            given.least,
            &placeholder.kind,
            &placeholder.net,
            x0,
            x1,
            options(width),
        )?
    };
    devices::named(&mut drawn.sized, &declaration.name);
    Ok(drawn)
}

/// A `RowsError` for a ring of an n-well's taps around a ring of the
/// substrate's on a PDK whose deck allows no hole in an n-well but over a
/// deep n-well (native.py's `_holes`).
fn holes(tech: &Tech, planned: &[planning::Row]) -> Result<()> {
    let rule = &tech.pdk().layout.nwell_hole_rule;
    if rule.is_empty() {
        return Ok(());
    }
    for row in planned {
        if let planning::Row::Tap(row) = row
            && !row.around.is_empty()
            && row.kind == "ntap"
        {
            let name = tech.name();
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "ring {}, of an n-well's taps on {}, surrounds ring {} of the \
                     substrate's, which needs an n-well with a hole in it, and {name}'s \
                     deck allows a hole in an n-well only over a deep n-well ({rule}): \
                     leave the second ring out on {name}",
                    quoted(&row.ring),
                    row.net,
                    quoted(&row.around),
                ),
            )));
        }
    }
    Ok(())
}

/// Each guard ring's top and bottom tap rows, by its name, by their index
/// in `cells`, from the top, as stated: a ring around a ring after the
/// rest (native.py's `_ring_taps`).
fn ring_taps(cells: &[&CellRow]) -> Vec<(String, (usize, usize))> {
    let mut at: Vec<(String, Vec<usize>)> = Vec::new();
    let mut outer: BTreeSet<String> = BTreeSet::new();
    for (k, row) in cells.iter().enumerate() {
        if let CellRow::Taps(t) = row
            && !t.ring.is_empty()
        {
            match at.iter_mut().find(|(n, _)| *n == t.ring) {
                Some((_, ks)) => ks.push(k),
                None => at.push((t.ring.clone(), vec![k])),
            }
            if !t.around.is_empty() {
                outer.insert(t.ring.clone());
            }
        }
    }
    let mut found: Vec<(String, (usize, usize))> = at
        .into_iter()
        .map(|(name, ks)| (name, (ks[0], ks[ks.len() - 1])))
        .collect();
    found.sort_by_key(|(name, _)| outer.contains(name));
    found
}

/// A ring's tap row `row`, which spans its columns' taps, with its
/// conductors that run its length on to the columns' conductors' outer
/// edges (native.py's `_closing`).
fn closing(tech: &Tech, row: mos::Row, found: &rings::Columns) -> Result<mos::Row> {
    let tap = row.active;
    let reaching = |rect: &Rect| {
        Rect::checked(
            rect.x0.min(found.outer_left),
            rect.y0,
            rect.x1.max(found.outer_right),
            rect.y1,
        )
    };
    let conductors = tech.conductors();
    let mut shapes = Vec::with_capacity(row.shapes.len());
    for s in &row.shapes {
        if conductors.contains(&s.layer.as_str())
            && !tech.is_cut(&s.layer)
            && s.rect.x0 <= tap.x0
            && tap.x1 <= s.rect.x1
        {
            shapes.push(Shape::new(&s.layer, reaching(&s.rect)?, &s.net));
        } else {
            shapes.push(s.clone());
        }
    }
    let rail = row.rail.as_ref().map(reaching).transpose()?;
    Ok(mos::Row {
        shapes,
        rail,
        ..row
    })
}

/// Each guard ring's columns, by the ring's name.
type ColumnsByRing = Vec<(String, rings::Columns)>;

/// A well as the steps read it: its rectangle, and its bottom's and its
/// top's rows, by their index among the rows of transistors and taps, and
/// where they stand with those rows as placed.
type Well = (Rect, (usize, i64), (usize, i64));

/// `built` (bottom up, `cells` top down), with each guard ring's tap rows
/// on its net spanning its columns, and where its columns stand, by its
/// name (native.py's `_ringed`).
fn ringed(
    given: &Given<'_>,
    cells: &[&CellRow],
    built: Vec<mos::Row>,
    rail_widths: &[(String, i64)],
    matched: &BTreeSet<String>,
    mixed: Option<&MixedFrame>,
) -> Result<(Vec<mos::Row>, ColumnsByRing)> {
    let mut out = built;
    let n = cells.len();
    let mut columns = Vec::new();
    for (name, (top, bottom)) in ring_taps(cells) {
        // A mixed frame's ring by its class's view, and the n-well between
        // its columns and the rows beside them at its connected well's
        // figures, of whichever of the two stands in it
        // (proposals/done/mosfet_classes.md, "Step 6 design").
        let (tech, well): (&Tech, Vec<&Tech>) = match mixed {
            Some(m) => {
                let mut well = m.well_views(top);
                if top + 1 < n {
                    well.extend(m.well_views(top + 1));
                }
                (m.view(top), well)
            }
            None => (given.tech, Vec::new()),
        };
        let given = &Given { tech, ..*given };
        let CellRow::Taps(declaration) = cells[top] else {
            return Err(Error::Assertion(String::new()));
        };
        let inner: Vec<mos::Row> = (top + 1..bottom)
            .filter(|&k| match cells[k] {
                CellRow::Transistors(_) => true,
                CellRow::Taps(_) => !declaration.around.is_empty(),
            })
            .map(|k| out[n - 1 - k].clone())
            .collect();
        let first = &out[n - 1 - top];
        let rail = first.rail.ok_or_else(|| Error::Assertion(String::new()))?;
        let column = rings::Column {
            kind: &first.kind,
            net: &declaration.net,
            contact_rows: first.contact_rows,
            rail_width: rail.height(),
            tap_width: taps_width(tech, declaration),
        };
        let found = rings::of_in(tech, given.least, &inner, &column, &well)?;
        let (x0, x1) = (found.left, found.right + found.width);
        for (k, cell) in cells.iter().enumerate().take(bottom + 1).skip(top) {
            if let CellRow::Taps(tap) = cell
                && tap.net == declaration.net
            {
                let i = n - 1 - k;
                let on = matched.contains(&out[i].net);
                let drawn = tap_row(given, &out[i], tap, x0, x1, rail_widths, on)?;
                out[i] = closing(tech, drawn, &found)?;
            }
        }
        columns.push((name, found));
    }
    Ok((out, columns))
}

/// Each guard ring of `cells` (top down) as `placed` (bottom up) stand,
/// its columns' conductors in a piece beside each of its rows, owned by it
/// (`owners`), its cuts with the piece that they stand on, and its tap
/// whole (native.py's `_rings`); and of each piece whose top stands at the
/// bottom of the ring's row above its own, that row's name (`tops`), which
/// its top edge stands by, so that where a lowering moves the rows apart
/// the piece reaches the next as the placement draws it again
/// (decisions/rows.md, "A block states a guard ring around rows, ...").
fn placed_rings(
    given: &Given<'_>,
    cells: &[&CellRow],
    placed: &[mos::Row],
    columns: &[(String, rings::Columns)],
    owners: &mut ByShape<String>,
    tops: &mut Vec<(Shape, String)>,
    mixed: Option<&MixedFrame>,
) -> Result<Vec<Ring>> {
    let n = cells.len();
    let mut out = Vec::new();
    for (name, (top, bottom)) in ring_taps(cells) {
        // A mixed frame's ring drawn by the view that sized its columns, its
        // class's (`ringed`).
        let tech = mixed.map_or(given.tech, |m| m.view(top));
        let found = &columns
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| Error::Devices(devices::Error::Key(name.clone())))?
            .1;
        let net = &found.net;
        let CellRow::Taps(ring_top) = cells[top] else {
            return Err(Error::Assertion(String::new()));
        };
        let taps: Vec<mos::Row> = (0..n)
            .rev()
            .filter(|&k| {
                top <= k && k <= bottom && matches!(cells[k], CellRow::Taps(t) if t.net == *net)
            })
            .map(|k| placed[n - 1 - k].clone())
            .collect();
        let beside: Vec<(String, i64)> = (top..=bottom)
            .rev()
            .map(|k| (cell_name(cells[k]), placed[n - 1 - k].bottom))
            .collect();
        let mut shapes = Vec::new();
        for shape in rings::drawn(found, tech, given.least, &taps)? {
            let r = shape.rect;
            if shape.layer == "tap" {
                shapes.push(shape);
                continue;
            }
            let lows: Vec<i64> = std::iter::once(r.y0)
                .chain(beside[1..].iter().map(|(_, b)| *b))
                .collect();
            let highs: Vec<i64> = beside[1..]
                .iter()
                .map(|(_, b)| *b)
                .chain(std::iter::once(r.y1))
                .collect();
            for (k, ((row_name, _), (low, high))) in
                beside.iter().zip(lows.into_iter().zip(highs)).enumerate()
            {
                if tech.is_cut(&shape.layer) {
                    if low <= r.cy() && r.cy() < high {
                        shapes.push(shape.clone());
                        owners.insert(&shape, row_name.clone());
                    }
                    continue;
                }
                let (lo, hi) = (low.max(r.y0), high.min(r.y1));
                if lo < hi {
                    let piece =
                        Shape::new(&shape.layer, Rect::checked(r.x0, lo, r.x1, hi)?, &shape.net);
                    owners.insert(&piece, row_name.clone());
                    // Its top at the next row's bottom, which it reaches
                    // wherever that row stands.
                    if let Some((above, _)) = beside.get(k + 1).filter(|_| hi == high) {
                        tops.push((piece.clone(), above.clone()));
                    }
                    shapes.push(piece);
                }
            }
        }
        let (y0, y1) = (taps[0].active.y0, taps[taps.len() - 1].active.y1);
        out.push(Ring {
            name: name.clone(),
            net: net.clone(),
            kind: found.kind.clone(),
            taps: (cell_name(cells[top]), cell_name(cells[bottom])),
            rows: (top + 1..bottom).map(|k| cell_name(cells[k])).collect(),
            columns: (
                Rect::checked(found.left, y0, found.left + found.width, y1)?,
                Rect::checked(found.right, y0, found.right + found.width, y1)?,
            ),
            shapes,
            around: ring_top.around.clone(),
        });
    }
    Ok(out)
}

/// What a row drawn with the untaken nets `nets`, row `name`, lacks of
/// them, in words that say how to give it room or take it, a diagram's
/// words, or a script's where `script`; None where it lacks nothing. Of each
/// net, in turn: a shape of its contacts' top strap, `m1`, that stands
/// nearer another net's `m1` of the whole row than Ledare's drawn space,
/// which the rows draw all of their metal at (`least`'s, as a block's
/// `allow_min_space` states it of the rows' poly and diffusion, never of their
/// metal), or nearer another of its own net's, which it doesn't touch, than
/// the layer's space, as a half row's growth can't see across its axis,
/// which the placement and the lowering then take as drawn; and a piece of
/// the net's `m1`, merged, under the layer's least area, as its region held
/// no pad that kept those spaces within the half row
/// (`mos::RowOptions::untaken`). The row's other metal is found through an
/// index, each untaken shape against those near it alone.
fn untaken_room(
    tech: &Tech,
    least: LeastRows,
    built: &mos::Row,
    nets: &[String],
    name: &str,
    script: bool,
) -> Placing<Option<String>> {
    let layer = "m1";
    let area_least = tech.area(layer).map_err(Error::from)?;
    if area_least <= 0 || nets.is_empty() {
        return Ok(None);
    }
    let space = tech.space(layer, None).map_err(Error::from)?;
    let drawn = tech.drawn_space(layer, None, least).map_err(Error::from)?;
    let take = |net: &str| {
        if script {
            format!(
                "or take it by routing of its own, a segment or an access from \
                 `contacts(\"{name}\", \"{net}\")`"
            )
        } else {
            format!(
                "or take it by a wire of its own, \
                 `track(wire(\"{net}\", contacts({name}, \"{net}\")))`"
            )
        }
    };
    let metal: Vec<&Shape> = built.shapes.iter().filter(|s| s.layer == layer).collect();
    let rects: Vec<Rect> = metal.iter().map(|s| s.rect).collect();
    let index = cut_connections::Index::new(&rects);
    let reach = drawn.max(space);
    let um = |nm: i64| format_g(true_divide(nm, 1000));
    let mut by_net: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, shape) in metal.iter().enumerate() {
        by_net.entry(shape.net.as_str()).or_default().push(k);
    }
    for net in nets {
        let own = by_net
            .get(net.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default();
        for &k in own {
            let shape = metal[k];
            let near = index.near(&shape.rect.grown(reach, reach).map_err(Failure::from)?);
            for j in near {
                let other = metal[j];
                let same = other.net == *net;
                if j == k || (same && shape.rect.touches(&other.rect)) {
                    continue;
                }
                let by = if same { space } else { drawn };
                let (gx, gy) = shape.rect.gaps(&other.rect);
                let squared = u128::from(gx) * u128::from(gx) + u128::from(gy) * u128::from(gy);
                if !shape.rect.touches(&other.rect)
                    && squared >= u128::from(by.unsigned_abs()).pow(2)
                {
                    continue;
                }
                let (figure, whose) = if same {
                    (format!("{layer}'s space"), format!("more of {net}'s"))
                } else {
                    (
                        "the space at which the rows draw it".to_string(),
                        format!("{}'s", other.net),
                    )
                };
                return Ok(Some(format!(
                    "its contact on {net}, which no wire, rail or strap takes, has {layer} \
                     that stands {} um from {whose}, under {figure}, {} um, where its pad grew \
                     to {layer}'s least area: give it room, with wider fingers or apart from \
                     that metal, {}",
                    format_g(true_divide((squared as f64).sqrt().round() as i64, 1000)),
                    um(by),
                    take(net),
                )));
            }
        }
        let piece_rects: Vec<Rect> = own.iter().map(|&k| rects[k]).collect();
        for group in geometry::regions(&piece_rects) {
            let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
            let area = geometry::union_area(&piece).unwrap_or(i128::MAX);
            if area >= i128::from(area_least) {
                continue;
            }
            return Ok(Some(format!(
                "its contact on {net}, which no wire, rail or strap takes, has {layer} of {} \
                 over it, under {layer}'s least area, {}, and its region of diffusion holds \
                 none that keeps its space from the row's other {layer}: give it room, with \
                 wider fingers, {}",
                um2(area),
                um2(i128::from(area_least)),
                take(net),
            )));
        }
    }
    Ok(None)
}

/// An area in nm^2 in um^2, exactly: its whole um^2 and, where there are
/// any, its decimals without the zeros that end them.
fn um2(nm2: i128) -> String {
    let (whole, part) = (nm2 / 1_000_000, (nm2 % 1_000_000).abs());
    if part == 0 {
        return format!("{whole} um^2");
    }
    let decimals = format!("{part:06}");
    format!("{whole}.{} um^2", decimals.trim_end_matches('0'))
}

fn cell_name(row: &CellRow) -> String {
    match row {
        CellRow::Taps(t) => t.name.clone(),
        CellRow::Transistors(t) => t.name.clone(),
    }
}

/// The layers that `shapes` conduct on or join, sorted (native.py's
/// `_own_layers`).
fn own_layers(tech: &Tech, shapes: &[Shape]) -> Vec<String> {
    let found: BTreeSet<String> = shapes
        .iter()
        .filter(|s| tech.is_conductor(&s.layer) || tech.is_cut(&s.layer))
        .map(|s| s.layer.clone())
        .collect();
    found.into_iter().collect()
}

/// Row `name`'s per-net "m1" bounding boxes, as objects, each with its net
/// (native.py's `_metal`).
fn metal(
    name: &str,
    shapes: &[Shape],
    objects: &mut ByName<Rect>,
    anchors: &mut ByName<String>,
) -> Result<Vec<(String, String)>> {
    let nets: BTreeSet<&str> = shapes
        .iter()
        .filter(|s| s.layer == "m1" && !s.net.is_empty())
        .map(|s| s.net.as_str())
        .collect();
    let mut named = Vec::new();
    for net in nets {
        let lot = format!("metal.{name}.{net}");
        let rect = devices::bounding(
            shapes
                .iter()
                .filter(|s| s.layer == "m1" && s.net == net)
                .map(|s| s.rect),
        )?;
        objects.insert(&lot, rect);
        anchors.insert(&lot, name.to_string());
        named.push((lot, net.to_string()));
    }
    Ok(named)
}

/// A row as stacking reads it moved up by `dy`.
fn raised(row: &Stacked, dy: i64) -> Stacked {
    match row {
        Stacked::Drawing(d) => Stacked::Drawing(moved_drawing(d, dy)),
        Stacked::Cells(c) => Stacked::Cells(c.raised(dy)),
        Stacked::Row(r) => Stacked::Row(building::shifted(r, 0, dy)),
    }
}

/// `drawing` moved up by `dy` (native.py's `_moved`).
fn moved_drawing(drawing: &Drawing, dy: i64) -> Drawing {
    Drawing {
        shapes: drawing.shapes.iter().map(|s| moved(s, 0, dy)).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| passives::Terminal {
                shape: moved(&t.shape, 0, dy),
                ..t.clone()
            })
            .collect(),
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: moved_sized(&drawing.sized, 0, dy),
        units: moved_units(&drawing.units, 0, dy),
    }
}

/// How a resistor row paired by `DeclaredFrame.images` is drawn as the mirror
/// image of its partner row so grid-snapped contact arrays, tap cuts and pads
/// reflect identically onto the PDK's grid.
struct ResistorImage {
    across: bool,
    partner_turned: Vec<(String, i64)>,
}

/// For each resistor row `rows[image.b]` paired with another resistor row
/// `rows[image.a]` in `images` (opposite tap sides, matching device count,
/// sizes, multipliers, matched status and upright/quarter-turned status at
/// paired places), the partner's quarter turns keyed by `rows[image.b]`'s
/// device names and whether the image reflects across x (`half_turn`).
///
/// Leaves out invalid or mismatched pairs so `resistor_row` and `check_images`
/// report their own refusals unchanged.
fn resistor_image_partners(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
) -> BTreeMap<String, ResistorImage> {
    let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
    for image in images {
        *uses.entry(image.a).or_default() += 1;
        if image.b != image.a {
            *uses.entry(image.b).or_default() += 1;
        }
    }
    let valid_row = |row: &Resistors| -> bool {
        let names = row.names();
        if names.is_empty() {
            return false;
        }
        let Some(first) = given.resistors.get(&names[0]) else {
            return false;
        };
        if !names.iter().all(|n| {
            given.resistors.get(n).is_some_and(|r| {
                r.cell == first.cell
                    && r.width == first.width
                    && r.length == first.length
                    && r.body == first.body
            })
        }) {
            return false;
        }
        row.turned.iter().all(|(name, angle)| {
            (*angle == 90 || *angle == 270) && !row.flipped_names.contains(name)
        })
    };
    let mut partners: BTreeMap<String, ResistorImage> = BTreeMap::new();
    for image in images {
        if image.a == image.b
            || uses.get(&image.a).copied().unwrap_or(0) != 1
            || uses.get(&image.b).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            continue;
        };
        let (Native::Resistors(ra), Native::Resistors(rb)) = (a, b) else {
            continue;
        };
        let opposite_taps = matches!(
            (ra.tap.str(), rb.tap.str()),
            (Some("down"), Some("up")) | (Some("up"), Some("down"))
        );
        if !opposite_taps || !valid_row(ra) || !valid_row(rb) {
            continue;
        }
        let (na, nb) = (ra.names(), rb.names());
        if na.len() != nb.len() {
            continue;
        }
        let mut partner_turned: Vec<(String, i64)> = Vec::new();
        let mut matched_all = true;
        for (i, a_name) in na.iter().enumerate() {
            let j = if image.across { nb.len() - 1 - i } else { i };
            let b_name = &nb[j];
            let (dev_a, dev_b) = (&given.resistors[a_name], &given.resistors[b_name]);
            if (
                dev_a.cell.as_str(),
                dev_a.width,
                dev_a.length,
                dev_a.multiplier,
            ) != (
                dev_b.cell.as_str(),
                dev_b.width,
                dev_b.length,
                dev_b.multiplier,
            ) || given.matched.contains(a_name) != given.matched.contains(b_name)
            {
                matched_all = false;
                break;
            }
            let a_angle = ra.turned.iter().find(|(n, _)| n == a_name).map(|(_, a)| *a);
            let b_angle = rb.turned.iter().find(|(n, _)| n == b_name).map(|(_, a)| *a);
            match (a_angle, b_angle) {
                (Some(angle), Some(_)) => partner_turned.push((b_name.clone(), angle)),
                (None, None) => {}
                _ => {
                    matched_all = false;
                    break;
                }
            }
        }
        if matched_all {
            partners.insert(
                b.name(),
                ResistorImage {
                    across: image.across,
                    partner_turned,
                },
            );
        }
    }
    partners
}

/// A row of resistors as matched resistors are drawn, centred on the axis,
/// each terminal's "m1" at least a via's pad either way, a mirrored row's
/// halves checked to be mirror images (native.py's `_resistor_row`).
fn resistor_row(
    given: &Given<'_>,
    declaration: &Resistors,
    image: Option<&ResistorImage>,
) -> Placing<Drawing> {
    let tech = given.tech;
    let names = declaration.names();
    // Each refusal after the row's source and its code.
    let code = located(&declaration.source, &resistors_repr(declaration));
    let unknown: Vec<&String> = names
        .iter()
        .filter(|n| !given.resistors.contains_key(*n))
        .collect();
    if !unknown.is_empty() {
        let joined: Vec<&str> = unknown.iter().map(|n| n.as_str()).collect();
        return refused(format!(
            "{code}: {} {} of the schematic",
            joined.join(", "),
            if unknown.len() == 1 {
                "is no resistor"
            } else {
                "are no resistors"
            }
        ));
    }
    let mut images = resistor_images(declaration);
    images.sort();
    for (a, b) in &images {
        let (ra, rb) = (&given.resistors[a], &given.resistors[b]);
        if a < b && ra.multiplier != rb.multiplier {
            return refused(format!(
                "{code}: {a} and {b} are mirror images, but {a} has {} strips and {b} {}",
                ra.multiplier, rb.multiplier
            ));
        }
    }
    let devices: Vec<(String, Resistor)> = names
        .iter()
        .map(|n| (n.clone(), given.resistors[n].clone()))
        .collect();
    let matched: Vec<String> = given.matched.iter().cloned().collect();
    let tap = declaration.tap.str().unwrap_or("down");
    let drawing = match image {
        Some(partner) => passives::resistors_as_image(
            tech,
            given.least,
            &devices,
            &declaration.flipped_names,
            &declaration.turned,
            &matched,
            tap,
            &partner.partner_turned,
            partner.across,
        ),
        None => passives::resistors(
            tech,
            given.least,
            &devices,
            &declaration.flipped_names,
            &declaration.turned,
            &matched,
            tap,
        ),
    }
    .map_err(|e| match e {
        devices::Error::Passives(words) => Error::Rows(format!("{code}: {words}")),
        e => e.into(),
    })?;
    let first = &given.resistors[&names[0]];
    let body = tech
        .pdk()
        .layout
        .resistors
        .iter()
        .find(|r| r.cell == first.cell)
        .map(|r| r.body.clone())
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let drawing = passives::with_matched_heads(tech, drawing, true)?;
    let strips = devices::bounding(
        drawing
            .shapes
            .iter()
            .filter(|s| s.layer == body)
            .map(|s| s.rect),
    )?;
    let twice = strips.x0 + strips.x1;
    if declaration.right.is_some() && twice.rem_euclid(2 * tech.grid()) != 0 {
        return refused(format!(
            "{code}: its strips' middle, the axis, is off {}'s {} nm grid, so its halves \
             can't be mirror images",
            tech.name(),
            tech.grid()
        ));
    }
    let dx = if image.is_some_and(|partner| partner.across) {
        // Mirror the partner's `-snap_down(floor(twice_a, 2))` across x = 0,
        // where `twice == -twice_a`, so odd-grid horizontal spans reflect
        // onto `x -> -x` without a 1-grid shift.
        tech.snap_down(devices::floor(-twice, 2)?)?
    } else {
        -tech.snap_down(devices::floor(twice, 2)?)?
    };
    let shapes: Vec<Shape> = drawing.shapes.iter().map(|s| moved(s, dx, 0)).collect();
    let terminals: Vec<passives::Terminal> = drawing
        .terminals
        .iter()
        .map(|t| passives::Terminal {
            shape: moved(&t.shape, dx, 0),
            ..t.clone()
        })
        .collect();
    if declaration.right.is_some() {
        check_mirrored(given, declaration, &code, &body, &shapes, &terminals)?;
    }
    Ok(Drawing {
        shapes,
        terminals,
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: moved_sized(&drawing.sized, dx, 0),
        units: moved_units(&drawing.units, dx, 0),
    })
}

/// That a mirrored resistor row's strips, heads, their contacts and their
/// terminals are mirror images about x = 0 (native.py's `_check_mirrored`).
fn check_mirrored(
    given: &Given<'_>,
    declaration: &Resistors,
    code: &str,
    body: &str,
    shapes: &[Shape],
    terminals: &[passives::Terminal],
) -> Placing<()> {
    let tech = given.tech;
    let rail = terminals
        .iter()
        .find(|t| t.name == "body")
        .map(|t| t.shape.rect)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let nets: BTreeSet<String> = declaration
        .names()
        .iter()
        .flat_map(|n| {
            let r = &given.resistors[n];
            [r.a.clone(), r.b.clone()]
        })
        .collect();
    let tap_up = declaration.tap.str() == Some("up");
    let resistor: Vec<&Shape> = shapes
        .iter()
        .filter(|s| {
            (s.layer == body || nets.contains(&s.net))
                && if tap_up {
                    s.rect.y1 < rail.y0
                } else {
                    s.rect.y0 > rail.y1
                }
        })
        .collect();
    let drawn: BTreeSet<(String, Rect)> =
        resistor.iter().map(|s| (s.layer.clone(), s.rect)).collect();
    let images: BTreeSet<(String, Rect)> = resistor
        .iter()
        .map(|s| {
            Ok((
                s.layer.clone(),
                Rect::checked(-s.rect.x1, s.rect.y0, -s.rect.x0, s.rect.y1)?,
            ))
        })
        .collect::<std::result::Result<_, geometry::Empty>>()?;
    if drawn != images {
        return refused(format!(
            "{code}: on {}, its halves aren't mirror images about the axis on the {} nm grid",
            tech.name(),
            tech.grid()
        ));
    }
    Ok(())
}

/// That each two of the frame's `rows` that a symmetry statement of it
/// makes each other's images, `images` (declarations.proto's
/// `DeclaredFrame.images`), are rows of a capacitor, of capacitor units or
/// of resistors, and mirror images as drawn, of `drawings`, each passive
/// row's drawing by its name in its own coordinates: the one's shapes that
/// have a net, its conductors and cuts, turned top to bottom about the
/// middle of their box, and across x about the axis, x = 0, where the pair
/// is `across`, are the other's, by layer and box, each row's box taken
/// where it stands top to bottom. The markers, which have no net, aren't
/// compared, as gf180mcuD's `mim_l_mk` stands at y = 0 of every row of a
/// capacitor's drawing, so that two rows of one `contacts` side are images
/// under `mirror_y` (decisions/routing.md, "A row of a capacitor is drawn
/// as `passives.capacitor` draws one, ..."); and the nets are the rows'
/// pairs' check's (`rows_inputs::check_pairs_among`), as a mirrored row of
/// resistors' are ([`check_mirrored`]). Refused after the upper row's
/// source and its code, saying on which layers the two differ; a pair of
/// rows that aren't alike among capacitors/units or resistors, a row of
/// resistors paired with itself, or an index that the frame hasn't, after
/// `what`, the frame's call, as only a message written by hand holds one.
fn check_images(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
    drawings: &[(String, Drawing)],
    what: &str,
) -> Placing<()> {
    for image in images {
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            return refused(format!(
                "{what}: a symmetry statement makes its rows[{}] and rows[{}] each other's \
                 images, but it has {} rows",
                image.a,
                image.b,
                rows.len()
            ));
        };
        let source = |row: &Native| row.source().map(str::to_string);
        let alike = matches!(
            (a, b),
            (
                Native::Capacitors(_) | Native::CapacitorUnits(_),
                Native::Capacitors(_) | Native::CapacitorUnits(_),
            ) | (Native::Resistors(_), Native::Resistors(_))
                | (
                    Native::Cell(CellRow::Transistors(_)),
                    Native::Cell(CellRow::Transistors(_))
                )
        );
        if !alike {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: {what}'s rows are made each other's images by a symmetry \
                     statement only where both are rows of a capacitor or of capacitor units, \
                     both are rows of resistors, or both are rows of transistors",
                    a.code(),
                    b.code()
                ),
            ));
        }
        if let (Native::Cell(CellRow::Transistors(ta)), Native::Cell(CellRow::Transistors(_))) =
            (a, b)
        {
            if image.a == image.b {
                return refused(located(
                    &source(a),
                    &format!(
                        "{} is its own image under a symmetry statement of its frame, but a row \
                         of transistors' sources and drains stand on one side ({}), so it can't \
                         be its own top-to-bottom image",
                        a.code(),
                        ta.sd.str().unwrap_or("up")
                    ),
                ));
            }
            // Checked on the placed MOSFET geometry in `finish_frame`
            // (`check_transistor_images`) once `built_cells` is drawn.
            continue;
        }
        if image.a == image.b
            && let Native::Resistors(r) = a
        {
            return refused(located(
                &source(a),
                &format!(
                    "{} is its own image under a symmetry statement of its frame, but a row of \
                     resistors' tap stands on one side ({}), so it can't be its own \
                     top-to-bottom image",
                    a.code(),
                    r.tap.str().unwrap_or("down")
                ),
            ));
        }
        // Two rows of resistors of different cells can share netted shapes
        // (heads and tap) while differing in marker or body layer; refuse
        // mismatched cells before comparing shapes.
        if let (Native::Resistors(ra), Native::Resistors(rb)) = (a, b)
            && let (Some(fa), Some(fb)) = (
                ra.left.first().and_then(|n| given.resistors.get(n)),
                rb.left.first().and_then(|n| given.resistors.get(n)),
            )
            && fa.cell != fb.cell
        {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: a symmetry statement of {} makes them each other's images, \
                     but {} draws {} and {} draws {}, so their rows can't be images",
                    a.code(),
                    b.code(),
                    what,
                    a.name(),
                    fa.cell,
                    b.name(),
                    fb.cell
                ),
            ));
        }
        let body_layer = |row: &Native| -> Option<&str> {
            let Native::Resistors(r) = row else {
                return None;
            };
            let first = given.resistors.get(r.left.first()?)?;
            given
                .tech
                .pdk()
                .layout
                .resistors
                .iter()
                .find(|rule| rule.cell == first.cell)
                .map(|rule| rule.body.as_str())
        };
        // A row's shapes that have a net (plus the resistor body layer for a
        // row of resistors), by layer and box, with the box of them all.
        let netted = |row: &Native| -> Placing<(Vec<(String, Rect)>, Rect)> {
            let name = row.name();
            let drawing = drawings
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d)
                .expect("a passive row's drawing");
            let body = body_layer(row);
            let shapes: Vec<(String, Rect)> = drawing
                .shapes
                .iter()
                .filter(|s| !s.net.is_empty() || body == Some(s.layer.as_str()))
                .map(|s| (s.layer.clone(), s.rect))
                .collect();
            let bound = devices::bounding(shapes.iter().map(|(_, r)| *r))?;
            Ok((shapes, bound))
        };
        let (upper, over) = netted(a)?;
        let (lower, under) = netted(b)?;
        let turned: BTreeSet<(String, Rect)> = upper
            .iter()
            .map(|(layer, r)| {
                let (y0, y1) = (over.y1 - r.y1, over.y1 - r.y0);
                let (x0, x1) = if image.across {
                    (-r.x1, -r.x0)
                } else {
                    (r.x0, r.x1)
                };
                Ok((layer.clone(), Rect::checked(x0, y0, x1, y1)?))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let drawn: BTreeSet<(String, Rect)> = lower
            .iter()
            .map(|(layer, r)| {
                Ok((
                    layer.clone(),
                    Rect::checked(r.x0, r.y0 - under.y0, r.x1, r.y1 - under.y0)?,
                ))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        if turned == drawn {
            continue;
        }
        let differing: BTreeSet<&str> = turned
            .symmetric_difference(&drawn)
            .map(|(layer, _)| layer.as_str())
            .collect();
        let how = if image.across {
            "turned top to bottom and across the axis"
        } else {
            "turned top to bottom"
        };
        // Of two rows of a capacitor, whether their sides and turns are
        // images: a drawing that is its own image top to bottom in its
        // netted shapes, turned t, has as image under mirror_y the same
        // side turned -t, or the other side turned 180 - t, and under a
        // half_turn the other side turned t, or the same side turned
        // t + 180.
        let orientation = |row: &Native| match row {
            Native::Capacitors(c) => Some((
                c.contacts.str().unwrap_or_default().to_string(),
                c.turned.first().map_or(0, |(_, t)| t.rem_euclid(360)),
            )),
            _ => None,
        };
        let flipped = |side: &str| if side == "left" { "right" } else { "left" };
        let oriented = match (orientation(a), orientation(b)) {
            (Some((side, turn)), Some(found)) => {
                let images = if image.across {
                    [
                        (flipped(&side).to_string(), turn),
                        (side.clone(), (turn + 180) % 360),
                    ]
                } else {
                    [
                        (side.clone(), (360 - turn) % 360),
                        (flipped(&side).to_string(), (540 - turn) % 360),
                    ]
                };
                Some(images.contains(&found))
            }
            _ => None,
        };
        // Of two rows of a capacitor, their capacitors' sizes and
        // multipliers, which differ before any orientation does.
        let sized = |row: &Native| match row {
            Native::Capacitors(c) => {
                c.names
                    .first()
                    .and_then(|n| given.capacitors.get(n))
                    .map(|found| {
                        let quarter = c
                            .turned
                            .first()
                            .is_some_and(|(_, t)| t.rem_euclid(180) == 90);
                        let (across, up) = if quarter {
                            (found.length, found.width)
                        } else {
                            (found.width, found.length)
                        };
                        (across, up, found.multiplier)
                    })
            }
            _ => None,
        };
        let sizes = match (sized(a), sized(b)) {
            (Some(one), Some(two)) if one != two => Some((one, two)),
            _ => None,
        };
        let size_words = sizes.map(|((w1, l1, m1), (w2, l2, m2))| {
            format!(
                "; their capacitors differ, {} by {} nm across and up, {m1} of them, against {} \
                 by {} nm, {m2}, so their rows can't be images",
                w1, l1, w2, l2
            )
        });
        let resistor_words = match (a, b) {
            (Native::Resistors(ra), Native::Resistors(rb)) => {
                let (na, nb) = (ra.names(), rb.names());
                if ra.tap == rb.tap {
                    let tap = ra.tap.str().unwrap_or("down");
                    let (upper, lower) = if image.a <= image.b {
                        (a.name(), b.name())
                    } else {
                        (b.name(), a.name())
                    };
                    let (other, inward, outward) = if tap == "down" {
                        ("up", lower, upper)
                    } else {
                        ("down", upper, lower)
                    };
                    Some(format!(
                        "; their taps both stand {tap}: write `tap = \"{other}\"` on {inward} \
                         (taps inward) or on {outward} (taps outward)"
                    ))
                } else if na.len() != nb.len() {
                    Some(format!(
                        "; {} draws {} {} and {} draws {}, so their rows can't be images",
                        a.name(),
                        na.len(),
                        if na.len() == 1 {
                            "resistor"
                        } else {
                            "resistors"
                        },
                        b.name(),
                        nb.len()
                    ))
                } else {
                    na.iter().enumerate().find_map(|(i, x)| {
                        let j = if image.across { nb.len() - 1 - i } else { i };
                        let y = &nb[j];
                        let (rx, ry) = (given.resistors.get(x)?, given.resistors.get(y)?);
                        let s1 = (&rx.cell, rx.width, rx.length, rx.multiplier);
                        let s2 = (&ry.cell, ry.width, ry.length, ry.multiplier);
                        (s1 != s2).then(|| {
                            format!(
                                "; {x} ({}, {} by {} nm, {} {}) and {y} ({}, {} by {} nm, {} {}) \
                                 differ, so their rows can't be images",
                                rx.cell,
                                rx.width,
                                rx.length,
                                rx.multiplier,
                                if rx.multiplier == 1 {
                                    "strip"
                                } else {
                                    "strips"
                                },
                                ry.cell,
                                ry.width,
                                ry.length,
                                ry.multiplier,
                                if ry.multiplier == 1 {
                                    "strip"
                                } else {
                                    "strips"
                                }
                            )
                        })
                    })
                }
            }
            _ => None,
        };
        let size_words = size_words.or(resistor_words);
        let hint = match (a, b, oriented) {
            _ if size_words.is_some() => "",
            (_, _, Some(true)) => {
                "; their contacts sides and turns are images and their capacitors alike, but \
                 their drawn shapes aren't: a plate's middle or an array of cuts may stand off \
                 the grid's points, as a size off the grid's step stands it, and reflect off \
                 the grid"
            }
            (_, _, Some(false)) => {
                "; of rows of a capacitor whose plates' middles and arrays of cuts reflect onto \
                 the grid, under mirror_y the image of one turned t states the same contacts \
                 side turned -t, or the other side turned 180 - t (one side unturned, or the \
                 other turned 180), and under a half_turn the other side turned t, or the same \
                 side turned t + 180"
            }
            (Native::CapacitorUnits(_), Native::CapacitorUnits(_), _) => {
                "; two rows of capacitor units are images where their legs leave on opposite \
                 sides and their units stand at mirrored places, alike in size, each turned as \
                 its image's turn mirrored, and their plates' middles and arrays of cuts \
                 reflect onto the grid"
            }
            (Native::Resistors(_), Native::Resistors(_), _) => {
                "; two rows of resistors are images where their taps stand on opposite sides and \
                 their resistors stand at mirrored places, alike in size and strip count, each \
                 pair both upright or both quarter-turned, with the mirrored terminals' nets \
                 deciding the angles"
            }
            _ => "",
        };
        let same = image.a == image.b;
        let (subject, other) = if same {
            (
                format!("{} is its own image", a.code()),
                "its own".to_string(),
            )
        } else {
            (
                format!("{} and {} are each other's images", a.code(), b.code()),
                format!("{}'s", b.name()),
            )
        };
        return refused(located(
            &source(a),
            &format!(
                "{subject} under a symmetry statement of their frame, but not as drawn on {}'s \
                 {} nm grid: {}'s conductors and cuts {how} aren't {other} on {}{}{hint}",
                given.tech.name(),
                given.tech.grid(),
                a.name(),
                differing.into_iter().collect::<Vec<_>>().join(", "),
                size_words.unwrap_or_default()
            ),
        ));
    }
    Ok(())
}

/// Checks each pair of transistor rows in `images` (`DeclaredFrame.images`,
/// emitted only for subcells claiming top-to-bottom transistor pair credit)
/// against their actual placed MOSFET geometry (`built_cells`, in bottom-up
/// order matching `cells.iter().rev()`): same MOSFET flavor (`kind`),
/// reflected placed shapes (`diff`, `poly`, contacts, metal, etc.), and
/// matching per-slot finger counts.
fn check_transistor_images(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
    cells: &[&CellRow],
    built_cells: &[mos::Row],
    what: &str,
) -> Placing<()> {
    if images.is_empty() || built_cells.is_empty() {
        return Ok(());
    }
    let by_name: BTreeMap<String, &mos::Row> = cells
        .iter()
        .rev()
        .zip(built_cells.iter())
        .map(|(decl, built)| (cell_name(decl), built))
        .collect();
    let source = |row: &Native| row.source().map(str::to_string);
    for image in images {
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            continue;
        };
        if !matches!(
            (a, b),
            (
                Native::Cell(CellRow::Transistors(_)),
                Native::Cell(CellRow::Transistors(_))
            )
        ) {
            continue;
        }
        let Some(&built_a) = by_name.get(&a.name()) else {
            continue;
        };
        let Some(&built_b) = by_name.get(&b.name()) else {
            continue;
        };
        if built_a.kind != built_b.kind {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {}: a symmetry statement of {what} makes them each other's images, \
                     but {} draws {} and {} draws {}, so their rows can't be images",
                    a.code(),
                    b.code(),
                    a.name(),
                    built_a.kind,
                    b.name(),
                    built_b.kind
                ),
            ));
        }
        let shapes_of = |row: &mos::Row| -> Placing<(Vec<(String, Rect)>, Rect)> {
            let shapes: Vec<(String, Rect)> = row
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), s.rect))
                .collect();
            let bound = devices::bounding(shapes.iter().map(|(_, r)| *r))?;
            Ok((shapes, bound))
        };
        let (upper, over) = shapes_of(built_a)?;
        let (lower, under) = shapes_of(built_b)?;
        let turned: BTreeSet<(String, Rect)> = upper
            .iter()
            .map(|(layer, r)| {
                let (y0, y1) = (over.y1 - r.y1, over.y1 - r.y0);
                let (x0, x1) = if image.across {
                    (-r.x1, -r.x0)
                } else {
                    (r.x0, r.x1)
                };
                Ok((layer.clone(), Rect::checked(x0, y0, x1, y1)?))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let drawn: BTreeSet<(String, Rect)> = lower
            .iter()
            .map(|(layer, r)| {
                Ok((
                    layer.clone(),
                    Rect::checked(r.x0, r.y0 - under.y0, r.x1, r.y1 - under.y0)?,
                ))
            })
            .collect::<std::result::Result<_, geometry::Empty>>()?;
        let how = if image.across {
            "turned top to bottom and across the axis"
        } else {
            "turned top to bottom"
        };
        if turned != drawn {
            let differing: BTreeSet<&str> = turned
                .symmetric_difference(&drawn)
                .map(|(layer, _)| layer.as_str())
                .collect();
            return refused(located(
                &source(a),
                &format!(
                    "{} and {} are each other's images under a symmetry statement of their frame, \
                     but not as drawn on {}'s {} nm grid: {}'s conductors and cuts {how} aren't \
                     {}'s on {}; two rows of transistors are images where their `sd` sides are \
                     opposite and their devices, finger counts, diffusion sharing, dummies and \
                     contacts reflect onto each other",
                    a.code(),
                    b.code(),
                    given.tech.name(),
                    given.tech.grid(),
                    a.name(),
                    b.name(),
                    differing.into_iter().collect::<Vec<_>>().join(", "),
                ),
            ));
        }
        let fa: Vec<i64> = built_a.fingers.iter().map(|(_, n)| *n).collect();
        let mut fb: Vec<i64> = built_b.fingers.iter().map(|(_, n)| *n).collect();
        if image.across {
            fb.reverse();
        }
        if fa != fb {
            return refused(located(
                &source(a),
                &format!(
                    "{} and {} are each other's images under a symmetry statement of their frame, \
                     but their drawn finger counts differ ({fa:?} against {fb:?}), so their rows \
                     can't be images",
                    a.code(),
                    b.code(),
                ),
            ));
        }
    }
    Ok(())
}

/// A row's capacitor as `passives.capacitor` draws one, turned where the row
/// turns it, counterclockwise about its origin, the side of its bottom
/// plate's cuts with it, its top plates' bottom then at y = 0 as they are
/// unturned, centred on the axis by its top plates, and its bottom plate's
/// layer (native.py's `_capacitor_row`).
fn capacitor_row(given: &Given<'_>, declaration: &Capacitors) -> Placing<(Drawing, String)> {
    let tech = given.tech;
    let code = located(&declaration.source, &capacitors_repr(declaration));
    let [device] = declaration.names.as_slice() else {
        return Err(Failure::Error(Error::value(
            if declaration.names.is_empty() {
                "not enough values to unpack (expected 1, got 0)"
            } else {
                "too many values to unpack (expected 1)"
            },
        )));
    };
    let Some(found) = given.capacitors.get(device) else {
        return refused(format!("{code}: {device} is no capacitor of the schematic"));
    };
    let contacts = declaration.contacts.str().unwrap_or_default().to_string();
    let drawing = passives::capacitor(tech, device, found, &contacts).map_err(|e| match e {
        devices::Error::Passives(words) => Error::Rows(format!("{code}: {words}")),
        e => e.into(),
    })?;
    let rules = tech
        .pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.cell == found.cell)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let angle = declaration.turned.first().map_or(0, |(_, a)| *a);
    let turn = |s: &Shape| -> Placing<Shape> {
        let r = s.rect;
        let rect = match angle {
            90 => Rect::checked(-r.y1, r.x0, -r.y0, r.x1)?,
            180 => Rect::checked(-r.x1, -r.y1, -r.x0, -r.y0)?,
            270 => Rect::checked(r.y0, -r.x1, r.y1, -r.x0)?,
            _ => r,
        };
        Ok(Shape { rect, ..s.clone() })
    };
    let shapes: Vec<Shape> = drawing.shapes.iter().map(turn).collect::<Placing<_>>()?;
    let plates = devices::bounding(
        shapes
            .iter()
            .filter(|s| s.layer == rules.plate)
            .map(|s| s.rect),
    )?;
    let dx = -tech.snap_down(devices::floor(plates.x0 + plates.x1, 2)?)?;
    let dy = -plates.y0;
    let drawn = Drawing {
        shapes: shapes.iter().map(|s| moved(s, dx, dy)).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| {
                Ok(passives::Terminal {
                    shape: moved(&turn(&t.shape)?, dx, dy),
                    matched: false,
                    ..t.clone()
                })
            })
            .collect::<Placing<_>>()?,
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: drawing
            .sized
            .iter()
            .map(|r| {
                Ok(devices::Sized {
                    cut: moved(&turn(&r.cut)?, dx, dy),
                    ..r.clone()
                })
            })
            .collect::<Placing<_>>()?,
        units: (drawing.units.iter())
            .map(|u| {
                let plate = Shape::new("", u.rect, "");
                Ok(u.at(moved(&turn(&plate)?, dx, dy).rect))
            })
            .collect::<Placing<_>>()?,
    };
    Ok((drawn, rules.bottom.clone()))
}

/// A row's diode as `passives::diode` draws one, its
/// diffusion's middle on the axis, the terminal that its tap ties, its
/// body (`passives::diode_body`), the row's rail, and its other terminal's
/// "m1" at least a via's pad either way, as a row of resistors' terminals
/// are ([`resistor_row`]); its refusals after the row's source and code.
fn diode_row(given: &Given<'_>, declaration: &Diodes) -> Placing<Drawing> {
    let tech = given.tech;
    let code = located(&declaration.source, &diodes_repr(declaration));
    let [device] = declaration.names.as_slice() else {
        return refused(format!(
            "{code}: {}",
            one_diode(&declaration.names)
                .err()
                .map_or_else(String::new, |w| w.0)
        ));
    };
    let Some(found) = given.diodes.get(device) else {
        return refused(format!("{code}: {device} is no diode of the schematic"));
    };
    let own = |e: devices::Error| -> Failure {
        match e {
            devices::Error::Passives(words) => {
                Failure::Error(Error::Rows(format!("{code}: {words}")))
            }
            e => e.into(),
        }
    };
    let drawing = passives::diode(tech, given.least, device, found).map_err(own)?;
    let body = passives::diode_body(tech, &found.cell)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let drawing = Drawing {
        terminals: drawing
            .terminals
            .into_iter()
            .map(|t| passives::Terminal {
                name: if t.name == body {
                    "body".to_string()
                } else {
                    t.name
                },
                ..t
            })
            .collect(),
        ..drawing
    };
    let drawing = passives::with_matched_heads(tech, drawing, true)?;
    let diffusion = devices::bounding(
        drawing
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .map(|s| s.rect),
    )?;
    let dx = -tech.snap_down(devices::floor(diffusion.x0 + diffusion.x1, 2)?)?;
    Ok(Drawing {
        shapes: drawing.shapes.iter().map(|s| moved(s, dx, 0)).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| passives::Terminal {
                shape: moved(&t.shape, dx, 0),
                ..t.clone()
            })
            .collect(),
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: moved_sized(&drawing.sized, dx, 0),
        units: moved_units(&drawing.units, dx, 0),
    })
}

/// A row of capacitor units drawn (`units::drawn`), each leg at the least
/// length that the PDK allows, and its bottom plates' layer; its refusals
/// after the row's source and code.
fn units_row(given: &Given<'_>, declaration: &CapacitorUnits) -> Placing<(Drawing, String)> {
    let code = located(&declaration.source, &capacitor_units_repr(declaration));
    let drawing = units::drawn(given.tech, declaration, given.capacitors, None, &code)?;
    let first = &given.capacitors[&declaration.names()[0]];
    Ok((drawing, units::rules(given.tech, first)?.bottom.clone()))
}

/// Refuse rows of capacitor units, `rows`, whose units of a capacitor are
/// not as many as its multiplier, together, or, of one that the layout and
/// its subcells draw in part, as its own count (`Given::units`); or that
/// turn a capacitor that isn't square a quarter in one row and not in
/// another, as LVS compares one width and one length for all of a
/// capacitor's units, which a unit turned a quarter has swapped; `what`
/// naming the frame's call.
fn units_counted(given: &Given<'_>, rows: &[&CapacitorUnits], what: &str) -> Placing<()> {
    let mut drawn: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for row in rows {
        for n in row.names() {
            let entry = drawn.entry(n.clone()).or_default();
            entry.0 += unit_count(row, &n);
            entry.1.push(row.name.str().unwrap_or_default().to_string());
        }
    }
    for (n, (count, named)) in &drawn {
        let multiplier = given.capacitors[n].multiplier;
        let own = given.units.get(n).copied();
        if i64::try_from(*count).expect("units within 64 bits") != own.unwrap_or(multiplier) {
            let units = if *count == 1 { "unit" } else { "units" };
            let rows = named.join(", ");
            return refused(match own {
                None => format!(
                    "{what} draws {count} {units} of {n} in rows {rows}, but the schematic's {n} \
                     has {multiplier}"
                ),
                Some(own) => format!(
                    "{what} draws {count} {units} of {n} in rows {rows}, but its own rows draw \
                     {own} of the schematic's {multiplier}, as the plan counts them, its \
                     subcells the rest"
                ),
            });
        }
    }
    for n in drawn.keys() {
        let device = &given.capacitors[n];
        if device.width == device.length {
            continue;
        }
        let (quarter, upright): (Vec<&&CapacitorUnits>, Vec<&&CapacitorUnits>) = rows
            .iter()
            .filter(|r| unit_count(r, n) > 0)
            .partition(|r| unit_turn(r, n) % 180 == 90);
        if let (Some(q), Some(u)) = (quarter.first(), upright.first()) {
            return refused(format!(
                "{what}: {n} isn't square, but row {} turns its units a quarter and row {} \
                 doesn't; turn them alike, as LVS compares one width and one length for all of \
                 its units",
                q.name.repr(),
                u.name.repr()
            ));
        }
    }
    Ok(())
}

/// Refuse a layout whose rows, `rows`, every frame's, draw none of a
/// capacitor that the layout and its subcells draw in part and its own rows
/// are to draw some of (`Given::units`), `what` naming its call: a frame's
/// rows draw a capacitor's units or none, as a capacitor's units stand in
/// one frame, so the count of each frame's rows is held where they draw
/// some ([`units_counted`]) and the units that none draws here, of the
/// whole layout.
fn units_missing(given: &Given<'_>, rows: &[&Native], what: &str) -> Placing<()> {
    let drawn: BTreeSet<String> = (rows.iter())
        .filter_map(|r| match r {
            Native::CapacitorUnits(u) => Some(u.names()),
            _ => None,
        })
        .flatten()
        .collect();
    for (n, own) in given.units {
        if *own != 0 && !drawn.contains(n) {
            let multiplier = given.capacitors.get(n).map_or(0, |c| c.multiplier);
            return refused(format!(
                "{what} draws no unit of {n}, but its own rows draw {own} of the schematic's \
                 {multiplier}, as the plan counts them, its subcells the rest"
            ));
        }
    }
    Ok(())
}

/// For each of `rows`, bottom up, the `exclude_fill` that names it, where
/// it is a passive row that one names (`Given::fill_groups`, by its row's
/// name in `FillGroup.rows`, falling back to legacy passive device names in
/// `FillGroup.instances` so saved declarations match drawing replay): two rows
/// of one, neighbours or not, keep no space between their fill exclusions,
/// which the layout merges over what stands between them
/// (`stacking::native_offsets_abutting`).
fn fill_groups(given: &Given<'_>, rows: &[Native]) -> Vec<Option<usize>> {
    let group = |row: &Native| -> Option<usize> {
        let passives = row.passives()?;
        let name = match row.name_value() {
            Value::Str(name) => Some(name),
            _ => None,
        };
        if let Some(name) = name.as_deref()
            && let Some(idx) = given
                .fill_groups
                .iter()
                .position(|g| g.rows.iter().any(|r| r == name))
        {
            return Some(idx);
        }
        given
            .fill_groups
            .iter()
            .position(|g| passives.iter().any(|p| g.instances.iter().any(|i| i == p)))
    };
    rows.iter().rev().map(group).collect()
}

/// What a frame's placement builds beside its rows' records: the pins, the
/// objects, the layers and anchors of each, and the shapes' owners.
#[derive(Default)]
struct Records {
    pins: ByName<Shape>,
    objects: ByName<Rect>,
    object_layers: ByName<Vec<String>>,
    anchors: ByName<String>,
    owners: ByShape<String>,
    /// A row of cells' objects' spaces of their own, by layer.
    object_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' cells' shapes' spaces from their own nets
    /// (`Placement::object_net_spaces`).
    object_net_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' bound's spaces between layers
    /// (`Placement::object_crosses`).
    object_crosses: ByName<Vec<(String, String, i64)>>,
    /// A row of cells' bound's cells (`Placement::object_cells`).
    object_cells: ByName<Vec<(String, Rect)>>,
    /// The objects that stand for no layer (`Placement::no_layers`).
    no_layers: BTreeSet<String>,
    /// The rows of cells' blocks' matched groups and channels
    /// (`Placement::matched_groups`, `Placement::placed_channels`).
    matched_groups: Vec<MatchedGroup>,
    placed_channels: Vec<PlacedChannels>,
}

fn spacing_shapes(shapes: &[Shape]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

/// A placed passive row, its terminals and a resistor row's or a diode
/// row's tap's rail named as a row's contacts are, its bound its conductors and cuts
/// (native.py's `_passive_row`).
fn passive_row(
    tech: &Tech,
    declaration: &Native,
    drawn: &Drawing,
    offset: i64,
    records: &mut Records,
    frame: &str,
) -> Result<Row> {
    let name = declaration.name();
    for s in &drawn.shapes {
        records.owners.insert(s, name.clone());
    }
    let mut contacts = Vec::new();
    let mut rail: Option<Contact> = None;
    for t in &drawn.terminals {
        if t.name == "body" {
            if rail.is_none() {
                rail = Some(Contact {
                    name: format!("{name}.rail"),
                    shape: t.shape.clone(),
                    region: t.shape.rect,
                    kind: "rail",
                    up: None,
                    matched: false,
                    upright: false,
                    no_cuts: Vec::new(),
                    scope: String::new(),
                    device: String::new(),
                    terminal: String::new(),
                    site_key: String::new(),
                    optional_site: false,
                    site_region: None,
                    site_orientation: Axis::AXIS_UNSPECIFIED,
                    site_designated_rect: None,
                    site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                    site_mating_ends: Vec::new(),
                    site_origins: Vec::new(),
                    checked_site: false,
                });
            }
            continue;
        }
        let terminal = match declaration {
            Native::CapacitorUnits(_) => t
                .name
                .split_once('.')
                .map_or(t.name.as_str(), |(base, _)| base)
                .to_string(),
            _ => t.name.clone(),
        };
        contacts.push(Contact {
            name: format!("{name}.{}.{}", t.device, t.name),
            shape: t.shape.clone(),
            region: t.shape.rect,
            kind: "terminal",
            up: None,
            matched: t.matched,
            upright: false,
            no_cuts: Vec::new(),
            scope: String::new(),
            device: t.device.clone(),
            terminal,
            site_key: String::new(),
            optional_site: false,
            site_region: None,
            site_orientation: Axis::AXIS_UNSPECIFIED,
            site_designated_rect: None,
            site_designated_orientation: Axis::AXIS_UNSPECIFIED,
            site_mating_ends: Vec::new(),
            site_origins: Vec::new(),
            checked_site: false,
        });
    }
    if rail.is_none()
        != matches!(
            declaration,
            Native::Capacitors(_) | Native::CapacitorUnits(_)
        )
    {
        return Err(Error::Assertion(String::new()));
    }
    for c in contacts.iter().chain(rail.iter()) {
        records.pins.insert(&c.name, c.shape.clone());
        records.objects.insert(&c.obstacle(), c.region);
        records.anchors.insert(&c.name, name.clone());
        records.anchors.insert(&c.obstacle(), name.clone());
    }
    let layers = own_layers(tech, &drawn.shapes);
    let bound = devices::bounding(
        drawn
            .shapes
            .iter()
            .filter(|s| layers.contains(&s.layer))
            .map(|s| s.rect),
    )?;
    let mut all: BTreeSet<String> = layers.into_iter().collect();
    for o in spacing::plate_obstacles(tech, &spacing_shapes(&drawn.shapes)) {
        all.insert(o.layer.to_string());
    }
    let bound_name = format!("row.{name}");
    records.objects.insert(&bound_name, bound);
    records.anchors.insert(&bound_name, name.clone());
    records
        .object_layers
        .insert(&bound_name, all.into_iter().collect());
    let metal = metal(
        &name,
        &drawn.shapes,
        &mut records.objects,
        &mut records.anchors,
    )?;
    contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
    Ok(Row {
        declaration: declaration.clone(),
        name: name.clone(),
        active: bound,
        envelope: drawn.bbox()?,
        contacts,
        rail,
        nets: drawn
            .shapes
            .iter()
            .filter(|s| !s.net.is_empty())
            .map(|s| s.net.clone())
            .collect(),
        offset,
        frame: frame.to_string(),
        clearance: drawn.clearance,
        tap_distance: None,
        metal,
        plan: None,
        placements: Vec::new(),
        markers: Vec::new(),
        placed_instances: Vec::new(),
        subcell_twice_axis_y: None,
    })
}

/// A placed row of cells, `drawn` where the rows stand, as a passive row
/// is made of its drawing ([`passive_row`]), but owning no shape, as its
/// cells' shapes are the instances': its cells' pins as its contacts,
/// `<row>.<instance>.<port>`, `.<k>` after it where a port has several (k
/// from 0 in the cell's order), each a rail where it spans its cell edge to
/// edge (`instances::Pin::rail`) and else a terminal, its window the pin's
/// metal; its bound the box of its cells, standing for the layers below
/// the routing's metals and those that the decks can't tell from what its
/// cells draw there (`instances::Drawn::layers`), and for none where those
/// are none (`Placement::no_layers`); and each cell's shapes on `m1` to
/// `m5` and the cuts between them (`instances::object_layers`), objects
/// of their nets and their layers, `metal.<row>.<instance>.<k>` (k from 0
/// in the cell's order of those), a metal's with the space that other
/// shapes on its layer keep from it as its own (`object_spaces`), as the
/// wide-metal rule asks more of a wide shape, and with the less that shapes
/// of its own net keep, where less (`object_net_spaces`), each standing too
/// for the routing's layers that the decks can't tell from its own or ask
/// more of than the rules, with their spaces (`instances::Open::also`). Its
/// nets are its instances' connections'. Its bound gives its cells too,
/// each its instance and its box, a subcell's as any other's, which the
/// layout view draws (`Placement::object_cells`). And it records its
/// cells' blocks' matched groups and channels where the row stands them,
/// each named by the row (`Placement::matched_groups`,
/// `Placement::placed_channels`), each member's channels and each cell's
/// from the bottom left.
fn instance_row(
    tech: &Tech,
    declaration: &Native,
    drawn: &cells::Drawn,
    offset: i64,
    records: &mut Records,
    frame: &str,
    nets: BTreeSet<String>,
) -> Result<Row> {
    let name = declaration.name();
    let mut contacts = Vec::new();
    for cell in &drawn.cells {
        for (k, pin) in cell.pins.iter().enumerate() {
            let base = format!("{name}.{}.{}", cell.instance, pin.port);
            let key = if pin.checked_site {
                if pin.site_key.is_empty() {
                    base
                } else {
                    format!("{base}.{}", pin.site_key)
                }
            } else {
                let of_port: Vec<usize> = (0..cell.pins.len())
                    .filter(|&j| cell.pins[j].port == pin.port)
                    .collect();
                if of_port.len() > 1 {
                    let place = of_port
                        .iter()
                        .position(|&j| j == k)
                        .expect("a pin of its port");
                    format!("{base}.{place}")
                } else {
                    base
                }
            };
            contacts.push(Contact {
                name: key,
                shape: pin.shape.clone(),
                region: pin.shape.rect,
                kind: if pin.rail { "rail" } else { "terminal" },
                up: None,
                matched: false,
                upright: pin.upright,
                no_cuts: pin.no_cuts.clone(),
                scope: pin.scope.clone(),
                device: cell.instance.clone(),
                terminal: pin.port.clone(),
                site_key: pin.site_key.clone(),
                optional_site: pin.optional_site,
                site_region: pin.site_region.clone(),
                site_orientation: pin.site_orientation,
                site_designated_rect: pin.site_designated_rect,
                site_designated_orientation: pin.site_designated_orientation,
                site_mating_ends: pin.site_mating_ends.clone(),
                site_origins: pin.site_origins.clone(),
                checked_site: pin.checked_site,
            });
        }
    }
    for c in &contacts {
        records.pins.insert(&c.name, c.shape.clone());
        records.objects.insert(&c.obstacle(), c.region);
        records.anchors.insert(&c.name, name.clone());
        records.anchors.insert(&c.obstacle(), name.clone());
    }
    let bound = drawn.bbox()?;
    let bound_name = format!("row.{name}");
    records.objects.insert(&bound_name, bound);
    records.anchors.insert(&bound_name, name.clone());
    let layers = drawn.layers.clone();
    if layers.is_empty() {
        records.no_layers.insert(bound_name.clone());
    }
    records.object_layers.insert(&bound_name, layers);
    if !drawn.bound_spaces.is_empty() {
        records
            .object_spaces
            .insert(&bound_name, drawn.bound_spaces.clone());
    }
    if !drawn.crosses.is_empty() {
        records
            .object_crosses
            .insert(&bound_name, drawn.crosses.clone());
    }
    // Each cell with its box, which the layout view draws.
    let cells = drawn
        .cells
        .iter()
        .map(|c| (c.instance.clone(), c.bbox))
        .collect();
    records.object_cells.insert(&bound_name, cells);
    // Each cell's records, where the row stands it, its row named.
    for c in &drawn.cells {
        records.matched_groups.extend(c.matched.iter().map(|g| {
            MatchedGroup {
                held: g
                    .held
                    .iter()
                    .map(|m| MatchedMember {
                        row: name.clone(),
                        channels: bottom_left(&m.channels),
                        ..m.clone()
                    })
                    .collect(),
                ..g.clone()
            }
        }));
        records
            .placed_channels
            .extend(c.channels.iter().map(|found| PlacedChannels {
                row: name.clone(),
                channels: bottom_left(&found.channels),
                ..found.clone()
            }));
    }
    let mut metal = Vec::new();
    for cell in &drawn.cells {
        for (k, open) in cell.open.iter().enumerate() {
            let s = &open.shape;
            let lot = format!("metal.{name}.{}.{k}", cell.instance);
            records.objects.insert(&lot, s.rect);
            records.anchors.insert(&lot, name.clone());
            let mut layers = vec![s.layer.clone()];
            layers.extend(open.also.iter().map(|(l, _)| l.clone()));
            records.object_layers.insert(&lot, layers);
            let mut spaces: Vec<(String, i64)> = Vec::new();
            if tech.is_metal(&s.layer) {
                spaces.push((s.layer.clone(), open.space));
            }
            spaces.extend(open.also.iter().cloned());
            if !spaces.is_empty() {
                records.object_spaces.insert(&lot, spaces);
            }
            // Of its own net, the space that the decks ask whatever the
            // nets, where it is less than its own, as gf180mcuD's relaxed
            // space is more than the least.
            if tech.is_metal(&s.layer) && open.net_space < open.space {
                records
                    .object_net_spaces
                    .insert(&lot, vec![(s.layer.clone(), open.net_space)]);
            }
            metal.push((lot, s.net.clone()));
        }
    }
    contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
    Ok(Row {
        declaration: declaration.clone(),
        name: name.clone(),
        active: bound,
        envelope: bound,
        contacts,
        rail: None,
        nets,
        offset,
        frame: frame.to_string(),
        clearance: 0,
        tap_distance: None,
        metal,
        plan: None,
        placements: drawn
            .cells
            .iter()
            .map(|c| CellPlacement {
                name: c.instance.clone(),
                cell: c.cell.clone(),
                transform: c.transform,
            })
            .collect(),
        markers: Vec::new(),
        placed_instances: drawn
            .cells
            .iter()
            .filter_map(|c| c.interface_info.clone())
            .collect(),
        subcell_twice_axis_y: match drawn.cells.as_slice() {
            [cell] => cell.subcell_twice_axis_y,
            _ => None,
        },
    })
}

/// `channels` from the bottom left, by (y0, x0, y1, x1).
fn bottom_left(channels: &[Rect]) -> Vec<Rect> {
    let mut found = channels.to_vec();
    found.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    found
}

/// `groups` and `channels`, the records of rows of cells, in the orders that
/// the placement gives them: the groups by name, the channels by the cell
/// that holds them.
fn sorted_records(
    mut groups: Vec<MatchedGroup>,
    mut channels: Vec<PlacedChannels>,
) -> (Vec<MatchedGroup>, Vec<PlacedChannels>) {
    groups.sort_by(|a, b| a.group.cmp(&b.group));
    channels.sort_by(|a, b| a.instance.cmp(&b.instance));
    (groups, channels)
}

/// The latch-up distances between the rows, bottom up as `offsets` and
/// `names` are, the offsets with every gap at its least (native.py's
/// `_reaches`).
fn reaches_of(tech: &Tech, held: &[Hold], offsets: &[i64], names: &[String]) -> Vec<Reach> {
    held.iter()
        .map(|hold| {
            let taps: Vec<&str> = hold.taps.iter().map(|&j| names[j].as_str()).collect();
            let rows = if hold.taps.len() == 1 {
                "tap row"
            } else {
                "tap rows"
            };
            let (lower, upper) = (&names[hold.lower], &names[hold.upper]);
            Reach {
                lower: lower.clone(),
                upper: upper.clone(),
                most: offsets[hold.upper] - offsets[hold.lower] + hold.slack,
                reason: format!(
                    "row {} within {}'s latch-up distance, {} um, of {rows} {}: {lower} and \
                     {upper} at most {} um further apart than at their least",
                    names[hold.row],
                    tech.name(),
                    format_g(true_divide(hold.limit, 1000)),
                    taps.join(" and "),
                    format_g(true_divide(hold.slack, 1000)),
                ),
            }
        })
        .collect()
}

/// The least whole y at which `dx * dx + dy * dy` reaches `square`: the
/// integer square root, rounded up.
fn ceil_sqrt(square: i128) -> i128 {
    if square <= 0 {
        return 0;
    }
    // Newton's method from above, on whole numbers.
    let mut x = (square as f64).sqrt() as i128 + 2;
    loop {
        let y = (x + square / x) / 2;
        if y >= x {
            break;
        }
        x = y;
    }
    while x * x > square {
        x -= 1;
    }
    while (x + 1) * (x + 1) <= square {
        x += 1;
    }
    x + i128::from(x * x < square)
}

/// What a step's `needs` ask of transistor row `i`, the rows `cells` at
/// their least (native.py's `_apart`); None where the rows' order keeps the
/// two from moving apart.
fn apart_of(
    i: usize,
    needs: &[(i64, i64)],
    cells: &[mos::Row],
    at: &[i64],
    wells: &[Well],
    names: &[String],
) -> Result<Option<Vec<Apart>>> {
    let mut found = Vec::new();
    for &(within, space) in needs {
        let window = cells[i].active.grown(within, within)?;
        for (k, n) in cells.iter().enumerate() {
            let a = n.active;
            if n.kind != "nmos" || a.squared_distance(&window).is_none_or(|d| d > 0) {
                continue;
            }
            let square = i128::from(space) * i128::from(space);
            for &(w, (lo, low_y), (hi, high_y)) in wells {
                if a.squared_distance(&w).is_none_or(|d| d as i128 >= square) {
                    continue;
                }
                let dx = i128::from(0.max(w.x0 - a.x1).max(a.x0 - w.x1));
                let need = ceil_sqrt(square - dx * dx) as i64;
                let why = format!(
                    "row {} at {} um of n-diffusion from an n-well: {}'s and the well",
                    names[i],
                    format_g(true_divide(space, 1000)),
                    names[k]
                );
                if lo > k {
                    let least = (a.y1 - at[k]) + need - (low_y - at[lo]);
                    found.push(Apart {
                        lower: names[k].clone(),
                        upper: names[lo].clone(),
                        least,
                        reason: why,
                    });
                } else if hi < k {
                    let least = (high_y - at[hi]) + need - (a.y0 - at[k]);
                    found.push(Apart {
                        lower: names[hi].clone(),
                        upper: names[k].clone(),
                        least,
                        reason: why,
                    });
                } else {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some(found))
}

/// What every one of transistor row `row`'s `steps` holds (native.py's
/// `_every_step`).
fn every_step(row: &Limits, steps: &[StepReach], at: &[i64], names: &[String]) -> Vec<Reach> {
    let index = |name: &str| names.iter().position(|n| n == name).expect("a row");
    let lower = steps
        .iter()
        .map(|s| index(&s.reach.lower))
        .max()
        .expect("a step");
    let upper = steps
        .iter()
        .map(|s| index(&s.reach.upper))
        .min()
        .expect("a step");
    if lower >= upper {
        return Vec::new();
    }
    let slack = steps
        .iter()
        .map(|s| s.reach.most - (at[index(&s.reach.upper)] - at[index(&s.reach.lower)]))
        .max()
        .expect("a step");
    vec![Reach {
        lower: names[lower].clone(),
        upper: names[upper].clone(),
        most: at[upper] - at[lower] + slack,
        reason: format!(
            "row {} within its latch-up distance at every step of it: {} and {} at most {} \
             um further apart than at their least",
            names[row.row],
            names[lower],
            names[upper],
            format_g(true_divide(slack, 1000))
        ),
    }]
}

/// The rows' latch-up reaches and their limits' steps, measured with every
/// gap at its least.
type Measures = (Vec<Reach>, Vec<Stepped>);

/// The rows' measures with every gap at its least ([`least_limits`]), by a
/// digest of what the rows are placed of but their gaps ([`least_key`]): so
/// that the same rows placed again, as a lowering and its snapshots place
/// them, are measured once, and rows drawn otherwise anew. The latest 256 are kept,
/// more than a layout measures, the oldest dropped first.
static MEASURED: std::sync::Mutex<Vec<((u64, u64), Measures)>> = std::sync::Mutex::new(Vec::new());
const KEPT: usize = 256;

/// How often the rows were measured with every gap at its least, which the
/// tests count.
#[cfg(test)]
pub(crate) static MEASURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A digest of what goes into it, two of SipHash's of fixed keys, which
/// every run computes alike.
pub struct Digest(std::hash::DefaultHasher, std::hash::DefaultHasher);

impl Digest {
    pub fn new() -> Digest {
        use std::hash::Hasher;
        let mut second = std::hash::DefaultHasher::new();
        second.write_u8(1);
        Digest(std::hash::DefaultHasher::new(), second)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        use std::hash::Hasher;
        self.0.write(bytes);
        self.1.write(bytes);
    }

    pub fn finish(&self) -> (u64, u64) {
        use std::hash::Hasher;
        (self.0.finish(), self.1.finish())
    }
}

impl Default for Digest {
    fn default() -> Self {
        Digest::new()
    }
}

/// A digest of what [`least_measured`] reads of the rows of frame
/// `index`: what the rows are placed of but their gaps (`Given::rows`).
fn least_key(given: &Given<'_>, index: usize) -> (u64, u64) {
    let mut digest = Digest::new();
    digest.write(&given.rows.0.to_le_bytes());
    digest.write(&given.rows.1.to_le_bytes());
    digest.write(&index.to_le_bytes());
    digest.finish()
}

/// The rows' measures with every gap at its least
/// ([`least_measured`]'s), the rows of frame `index` measured before not
/// measured again ([`MEASURED`]); native.py's `_least_limits`.
#[allow(clippy::too_many_arguments)]
fn least_limits(
    given: &Given<'_>,
    index: usize,
    planned: &[planning::Row],
    built: &[Stacked],
    groups: &[Option<usize>],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let key = least_key(given, index);
    let measured = || {
        MEASURED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((_, found)) = measured().iter().find(|(k, _)| *k == key) {
        return Ok(found.clone());
    }
    #[cfg(test)]
    MEASURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let found = least_measured(given, planned, built, groups, rising, names, offsets, held)?;
    let mut kept = measured();
    if !kept.iter().any(|(k, _)| *k == key) {
        if kept.len() >= KEPT {
            kept.remove(0);
        }
        kept.push((key, found.clone()));
    }
    Ok(found)
}

/// The latch-up reaches of the rows `built` (bottom up, `names` theirs)
/// and their limits' steps, measured with every gap at its least, as the
/// placement places them with no gap stated, two passive rows of one
/// `exclude_fill` (`groups`, each row's, bottom up) with no space between
/// their fill exclusions (native.py's `_least_measured`); where the rows
/// stand at their least already (`offsets`), `held`'s measures are lent.
#[allow(clippy::too_many_arguments)]
fn least_measured(
    given: &Given<'_>,
    planned: &[planning::Row],
    built: &[Stacked],
    groups: &[Option<usize>],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let tech = given.tech;
    let zeros = vec![0; built.len().saturating_sub(1)];
    let least = stacking::native_offsets_abutting(tech, given.least, built, &zeros, &[], groups)?.0;
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&least)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let wells = stacking::wells(tech, &placed)?;
    let drawing = row_taps::drawing(tech, &placed)?;
    measures_at(
        tech,
        planned,
        &placed,
        &least,
        wells,
        &[],
        &drawing,
        rising,
        names,
        offsets,
        held,
    )
}

/// [`least_measured`]'s measures of the rows `placed` (bottom up) at their
/// least, `least`, their wells `wells`, each edge by a row, of a ring around
/// a ring's annulus by that ring's tap rows, `seconds` (bottom up, each its
/// bottom and its top), and `drawing` what the tap distance reads of them.
#[allow(clippy::too_many_arguments)]
fn measures_at(
    tech: &Tech,
    planned: &[planning::Row],
    placed: &[Stacked],
    least: &[i64],
    wells: Vec<stacking::Edged>,
    seconds: &[(usize, usize)],
    drawing: &::taps::Drawing,
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let (cells, at, cell_of) = cells_of(placed, least);
    let wells: Vec<Well> = wells
        .into_iter()
        .map(|(s, (low, high))| {
            let of = |e: stacking::Edge| {
                let j = match e.row {
                    Setter::Placed(j) => j,
                    Setter::Second(k, end) => {
                        if end == 0 {
                            seconds[k].0
                        } else {
                            seconds[k].1
                        }
                    }
                    Setter::Column(..) => unreachable!("a well's edge is a row's"),
                };
                (cell_of[j].expect("a row of a well"), e.y)
            };
            (s.rect, of(low), of(high))
        })
        .collect();
    let lent: &[Held] = if offsets == least { held } else { &[] };
    let mut reaches = Vec::new();
    let mut stepped = Vec::new();
    for row in row_taps::limits(tech, planned, &cells, drawing, rising, lent)? {
        let mut steps = Vec::new();
        for step in &row.steps {
            if let Some(apart) = apart_of(row.row, &step.needs, &cells, &at, &wells, names)? {
                let mut reach = reaches_of(tech, std::slice::from_ref(&step.hold), &at, names);
                steps.push(StepReach {
                    limit: step.limit,
                    reach: reach.remove(0),
                    apart,
                });
            }
        }
        if steps.len() == 1 && steps[0].apart.is_empty() {
            reaches.push(steps.remove(0).reach);
            continue;
        }
        if !steps.is_empty() {
            reaches.extend(every_step(&row, &steps, &at, names));
        }
        stepped.push(Stepped {
            row: names[row.row].clone(),
            steps,
        });
    }
    Ok((reaches, stepped))
}

/// The rows of transistors and taps of `placed`, their offsets of
/// `offsets`, and by each of `placed` its index among them.
fn cells_of(placed: &[Stacked], offsets: &[i64]) -> (Vec<mos::Row>, Vec<i64>, Vec<Option<usize>>) {
    let mut cells = Vec::new();
    let mut at = Vec::new();
    let mut of = Vec::new();
    for (r, &dy) in placed.iter().zip(offsets) {
        match r {
            Stacked::Row(r) => {
                of.push(Some(cells.len()));
                cells.push(r.clone());
                at.push(dy);
            }
            Stacked::Drawing(_) | Stacked::Cells(_) => of.push(None),
        }
    }
    (cells, at, of)
}

/// One frame's rows, top to bottom, where they are, and their gaps, as
/// placed and as stated (native.py's `_described`).
fn described(
    rows: &[Row],
    stated: &[Gap],
    words: &[String],
    rail_widths: &[(String, String)],
    indent: &str,
) -> String {
    let framed = rows.iter().any(|r| !r.frame.is_empty());
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let g = |v: i64| format_g(true_divide(v, 1000));
            let across = if framed {
                format!("x = {} to {} um, ", g(r.active.x0), g(r.active.x1))
            } else {
                String::new()
            };
            let distance = r
                .tap_distance
                .as_ref()
                .map(|t| format!("; {}", t.describe()))
                .unwrap_or_default();
            format!(
                "{}: active {across}y = {} to {} um{distance}",
                r.declaration.code(),
                g(r.active.y0),
                g(r.active.y1)
            )
        })
        .collect();
    let mut tail = Vec::new();
    if stated.iter().any(|g| matches!(g, Gap::AtLeast(_))) {
        let placed: Vec<String> = rows
            .windows(2)
            .map(|w| (w[0].envelope.y0 - w[1].envelope.y1).to_string())
            .collect();
        tail.push(format!(
            "gaps (nm): {}, stated as ({})",
            tuple(placed),
            words.join(", ")
        ));
    } else {
        tail.push(format!("minimum gaps (nm): {}", tuple(words.to_vec())));
    }
    let mut widths: BTreeMap<String, String> = BTreeMap::new();
    for (n, w) in rail_widths {
        if rows.iter().any(|r| r.name == *n) {
            widths.insert(n.clone(), w.clone());
        }
    }
    for r in rows {
        if let Native::Cell(CellRow::Taps(t)) = &r.declaration
            && t.rail_width != Value::None
        {
            widths.insert(r.name.clone(), t.rail_width.repr());
        }
    }
    if !widths.is_empty() {
        let items: Vec<String> = widths
            .iter()
            .map(|(n, w)| format!("{}: {w}", quoted(n)))
            .collect();
        tail.push(format!("rail widths (nm): {{{}}}", items.join(", ")));
    }
    lines.extend(tail);
    lines
        .iter()
        .map(|line| format!("{indent}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rows' MOSFETs of their dummies, those on one set of nets and of one
/// size as one with their fingers added up (`building::gathered`).
fn gathered(dummies: &[Mosfet]) -> Vec<Mosfet> {
    let keys: Vec<(building::DummyKey, i64)> = dummies
        .iter()
        .map(|m| {
            (
                (
                    m.d.clone(),
                    m.g.clone(),
                    m.s.clone(),
                    m.b.clone(),
                    m.cell.clone(),
                    m.device_class.clone(),
                    i64::from(m.polarity.to_i32()),
                    m.finger_width_nm,
                    m.length_nm,
                ),
                i64::from(m.fingers),
            )
        })
        .collect();
    building::gathered(&keys)
        .into_iter()
        .map(|(first, fingers)| {
            let mut mosfet = dummies[first].clone();
            mosfet.fingers = i32::try_from(fingers).expect("fingers within 32 bits");
            mosfet
        })
        .collect()
}

/// A row's dummies' MOSFETs: a group that it was given, by its index among
/// the row's groups and then its images, the schematic's MOSFET of its
/// device, else the one that the row made (mos.py's `_dummy`).
fn dummies_of(given: &Given<'_>, row: &mos::Row, plan: Option<&MosRow>) -> Vec<Mosfet> {
    let groups: Vec<&devices::mos::Group> = plan
        .map(|p| p.groups.iter().chain(&p.images).collect())
        .unwrap_or_default();
    row.dummies
        .iter()
        .map(|dummy| match dummy {
            mos::Dummy::Given(i) => given.devices[&groups[*i].device].clone(),
            mos::Dummy::Made(g) => Mosfet {
                d: g.d.clone(),
                g: g.g.clone(),
                s: g.s.clone(),
                b: g.b.clone(),
                cell: g.cell.clone(),
                device_class: g.device_class.clone(),
                polarity: buffa::EnumValue::from(g.polarity),
                finger_width_nm: g.width,
                length_nm: g.length,
                fingers: i32::try_from(g.fingers).expect("fingers within 32 bits"),
                multiplier: 1,
                ..Default::default()
            },
        })
        .collect()
}

/// The rows of one frame placed (native.py's `place`), as `place_rows`
/// places them: `gaps` between them, or where a lowering places them
/// again, the gaps that it found, `stated` the gaps as the layout stated
/// them; its rows of cells' `meets` (declarations.proto's `Meet`) and
/// `line_ups` (`LineUp`), and the rows that its symmetry statements make
/// each other's images, `images` (`DeclaredFrame.images`), which only a
/// stick diagram states.
#[allow(clippy::too_many_arguments)]
pub fn place(
    given: &Given<'_>,
    rows: &[Native],
    gaps: &[StatedGap],
    stated: Option<&[StatedGap]>,
    rail_widths: &[(String, Value)],
    meets: &[Meet],
    line_ups: &[LineUp],
    images: &[RowImage],
) -> Placing<Placement> {
    units_missing(given, &rows.iter().collect::<Vec<_>>(), "place_rows")?;
    owned(place_frame(
        given,
        rows,
        gaps,
        stated,
        rail_widths,
        meets,
        line_ups,
        images,
        "place_rows",
        "",
        0,
    ))
}

/// A `TechError` or a `MosError` as the `RowsError` of its words, as
/// native.py's `place` and `place_frames` raise them.
fn owned<T>(found: Placing<T>) -> Placing<T> {
    found.map_err(|failure| match failure {
        Failure::Error(Error::Devices(devices::Error::Tech(tech::Error::Rules(words))))
        | Failure::Error(Error::Devices(devices::Error::Mos(words))) => {
            Failure::Error(Error::Rows(words))
        }
        failure => failure,
    })
}

/// What the placement says of a frame's `k`th gap, `gap`, below `rows[k]`,
/// which it refuses (`StatedGap::wrong`), `what` naming the frame's call:
/// `place_rows`, or `frame 'core'`.
pub(crate) fn wrong_gap(what: &str, rows: &[Native], k: usize, gap: &StatedGap) -> String {
    format!(
        "{what} gaps must be nonnegative integer nanometres, or at_least them (auto, \
         at_least(n)): the gap below {} is {}",
        rows[k].code(),
        gap.repr()
    )
}

/// What the placement says of the gap `gap` between the frames named
/// `left` and `right`, which it refuses (`StatedGap::wrong`).
pub(crate) fn wrong_frame_gap(left: &str, right: &str, gap: &StatedGap) -> String {
    format!(
        "place_frames: the gap between frames {} and {} is {}; a gap between frames is a \
         nonnegative whole number of nm, pinned, or at least one (auto, at_least(n))",
        quoted(left),
        quoted(right),
        gap.repr()
    )
}

/// The nets of `rows`' tap rows, a ring's among them.
fn tap_nets<'r>(rows: impl IntoIterator<Item = &'r Native>) -> impl Iterator<Item = &'r str> {
    rows.into_iter().filter_map(|row| match row {
        Native::Cell(CellRow::Taps(tap)) => Some(tap.net.as_str()),
        _ => None,
    })
}

/// A frame whose declarations have been validated and whose transistor and
/// tap rows have been planned, ready for width checking and drawing.
struct PreparedFrame<'r> {
    rows: &'r [Native],
    cells: Vec<&'r CellRow>,
    passive: Vec<&'r Native>,
    rising: BTreeSet<usize>,
    words: Vec<(String, String)>,
    rail_widths: Vec<(String, i64)>,
    actual: Vec<i64>,
    replay: bool,
    stated_words: Vec<String>,
    stated: Vec<Gap>,
    instance_rows: Vec<Named<'r>>,
    pairs: Vec<cells::Pairs>,
    drawings: Vec<(String, Drawing)>,
    spaces: Vec<(String, Vec<(String, i64)>)>,
    planned: Vec<planning::Row>,
    meets: &'r [Meet],
    images: Vec<RowImage>,
    what: String,
    frame: String,
    index: usize,
    /// The single MOSFET class of the frame's transistor rows, if any.
    device_class: Option<String>,
    /// The frame's layout rules view (`tech.of_class(cls)` when it has a
    /// MOSFET class, else the base `tech`, which a mixed frame reads where
    /// no marker changes a figure).
    tech: Tech,
    /// Of a frame whose rows stand under two sets of MOSFET markers or more,
    /// each row's markers and views (proposals/done/mosfet_classes.md, "Step 6
    /// design"); None of any other frame.
    mixed: Option<MixedFrame>,
}

/// What native placement reads of a mixed frame's rows of transistors and
/// taps, `cells`, top down (proposals/done/mosfet_classes.md, "Step 6 design"):
/// each one's MOSFET markers, sorted (`checking::row_markers`); each
/// distinct set of markers' view, in the order of their first rows; each
/// row's view, by its index among those; and each row's connected n-well,
/// None outside wells (`checking::connected_wells`).
#[derive(Clone)]
struct MixedFrame {
    markers: Vec<Vec<String>>,
    views: Vec<Tech>,
    view_of: Vec<usize>,
    wells: Vec<Option<usize>>,
}

impl MixedFrame {
    /// Of the rows of `cells`, top down, their markers and views, where they
    /// stand under two sets of markers or more; None otherwise.
    fn of(
        tech: &Tech,
        cells: &[CellRow],
        devices: &Devices,
        breaks: &BTreeSet<usize>,
    ) -> Result<Option<MixedFrame>> {
        let markers = checking::row_markers(tech, cells, devices, breaks);
        let distinct: BTreeSet<&Vec<String>> = markers.iter().collect();
        if distinct.len() < 2 {
            return Ok(None);
        }
        let mut sets: Vec<Vec<String>> = Vec::new();
        let mut view_of = Vec::with_capacity(markers.len());
        for m in &markers {
            let at = match sets.iter().position(|s| s == m) {
                Some(at) => at,
                None => {
                    sets.push(m.clone());
                    sets.len() - 1
                }
            };
            view_of.push(at);
        }
        let views = sets
            .iter()
            .map(|m| tech.under(m.iter().map(String::as_str)))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let kinds = checking::kinds(cells, devices);
        let wells = checking::connected_wells(cells, &kinds, breaks);
        Ok(Some(MixedFrame {
            markers,
            views,
            view_of,
            wells,
        }))
    }

    /// The view of the row at `k` among `cells`, top down.
    fn view(&self, k: usize) -> &Tech {
        &self.views[self.view_of[k]]
    }

    /// The views of the rows of the connected well of the row at `k`, top
    /// down, each once: none outside wells.
    fn well_views(&self, k: usize) -> Vec<&Tech> {
        let Some(well) = self.wells[k] else {
            return Vec::new();
        };
        let mut found: Vec<usize> = Vec::new();
        for (j, w) in self.wells.iter().enumerate() {
            if *w == Some(well) && !found.contains(&self.view_of[j]) {
                found.push(self.view_of[j]);
            }
        }
        found.into_iter().map(|v| &self.views[v]).collect()
    }
}

impl PreparedFrame<'_> {
    /// The view of the row at `k` among the frame's rows of transistors and
    /// taps, top down: its own in a mixed frame, else the frame's.
    fn view(&self, k: usize) -> &Tech {
        match &self.mixed {
            Some(mixed) => mixed.view(k),
            None => &self.tech,
        }
    }
}

/// Check every planned transistor row in `prepared` for fingers too narrow
/// for their contacts or butted taps on `tech`, returning structured
/// [`Problem`]s in declaration row order and left-to-right first-appearance
/// order within each row (upgrading a repeated device's problem to its
/// strictest limit in that row).
fn check_frame_widths(tech: &Tech, prepared: &PreparedFrame<'_>) -> Result<Vec<Problem>> {
    let mut problems: Vec<Problem> = Vec::new();
    // `prepared.planned` stands in reverse order of `prepared.cells` (bottom up).
    for (cell_index, row) in prepared.planned.iter().rev().enumerate() {
        let planning::Row::Mos(plan) = row else {
            continue;
        };
        // A mixed frame's row by its own view (proposals/done/mosfet_classes.md,
        // step 6).
        let tech = if prepared.mixed.is_some() {
            prepared.view(cell_index)
        } else {
            tech
        };
        // Record every device's first appearance in left-to-right declaration
        // order across the full planned row so repeated devices keep their
        // declaration order even when an earlier occurrence passes and a
        // later one fails.
        let mut order: Vec<String> = Vec::new();
        let mut first_seen: BTreeSet<String> = BTreeSet::new();
        let mut note = |device: &str| {
            if first_seen.insert(device.to_string()) {
                order.push(device.to_string());
            }
        };
        if plan.symmetric {
            for g in &plan.groups {
                note(&g.device);
            }
            for g in plan.images.iter().rev() {
                note(&g.device);
            }
        } else {
            for g in &plan.groups {
                note(&g.device);
            }
        }
        let mut strictest: BTreeMap<String, mos::NarrowFinger> = BTreeMap::new();
        let mut record = |found: mos::NarrowFinger| match strictest.get_mut(&found.device) {
            Some(existing) if found.least > existing.least => *existing = found,
            Some(_) => {}
            None => {
                strictest.insert(found.device.clone(), found);
            }
        };
        if plan.symmetric {
            for found in mos::narrow_fingers(tech, &plan.groups, &plan.marks, plan.butted, true)? {
                record(found);
            }
            for found in mos::narrow_fingers(tech, &plan.images, &plan.marks, plan.butted, true)?
                .into_iter()
                .rev()
            {
                record(found);
            }
        } else {
            for found in mos::narrow_fingers(tech, &plan.groups, &plan.marks, plan.butted, false)? {
                record(found);
            }
        }
        for device in order {
            if let Some(found) = strictest.remove(&device) {
                problems.push(Problem {
                    path: format!("rows[{cell_index}]"),
                    wrong: format!(
                        "{} has fingers {} nm wide, {}",
                        found.device, found.width, found.reason
                    ),
                    valid: format!("widen its fingers to at least {} nm", found.least),
                });
            }
        }
    }
    Ok(problems)
}

/// Validate and place one frame's rows (native.py's `_place`), with the
/// meets and line-ups between its rows of cells, and its rows that its
/// symmetry statements make each other's images held to be mirror images
/// as drawn ([`check_images`]).
#[allow(clippy::too_many_arguments)]
fn place_frame(
    given: &Given<'_>,
    rows: &[Native],
    gaps: &[StatedGap],
    stated: Option<&[StatedGap]>,
    rail_widths: &[(String, Value)],
    meets: &[Meet],
    line_ups: &[LineUp],
    images: &[RowImage],
    what: &str,
    frame: &str,
    index: usize,
) -> Placing<Placement> {
    let prepared = prepare_frame(
        given,
        rows,
        gaps,
        stated,
        rail_widths,
        meets,
        line_ups,
        images,
        what,
        frame,
        index,
    )?;
    let problems = check_frame_widths(&prepared.tech, &prepared)?;
    if !problems.is_empty() {
        return Err(Failure::Problems {
            problems,
            frame: prepared.frame,
            index: prepared.index,
        });
    }
    finish_frame(given, prepared)
}

/// Validate one frame's declarations, draw its passive and instance rows,
/// and plan its transistor and tap rows.
#[allow(clippy::too_many_arguments)]
fn prepare_frame<'r>(
    given: &Given<'_>,
    rows: &'r [Native],
    gaps: &[StatedGap],
    stated: Option<&[StatedGap]>,
    rail_widths: &[(String, Value)],
    meets: &'r [Meet],
    line_ups: &[LineUp],
    images: &[RowImage],
    what: &str,
    frame: &str,
    index: usize,
) -> Placing<PreparedFrame<'r>> {
    let tech = given.tech;
    let mut names: BTreeSet<String> = BTreeSet::new();
    for row in rows {
        if matches!(row, Native::Other(_)) {
            return refused(format!(
                "{what} accepts only named row(...), tap(...), resistors(...), capacitors(...) \
                 and instances(...) declarations"
            ));
        }
        let name = row.name();
        if !matches!(row.name_value(), Value::Str(_)) || !plain(&name) {
            return refused(format!(
                "{what} requires each row and tap to have a name of letters, digits or '_'"
            ));
        }
        if !names.insert(name.clone()) {
            return refused(format!("{what} repeats row name {}", quoted(&name)));
        }
        if let Native::Cell(CellRow::Transistors(t)) = row
            && t.sd == Value::None
        {
            return refused(format!(
                "row {}: {what} requires sd='up' or sd='down'",
                quoted(&name)
            ));
        }
    }
    let cells: Vec<&CellRow> = rows
        .iter()
        .filter_map(|r| match r {
            Native::Cell(c) => Some(c),
            _ => None,
        })
        .collect();
    let passive: Vec<&Native> = rows.iter().filter(|r| r.passives().is_some()).collect();
    // A row of units draws some of a capacitor's units, and other rows of
    // units the rest; every other passive row draws its devices whole.
    let whole_passive: Vec<&Native> = passive
        .iter()
        .copied()
        .filter(|r| !matches!(r, Native::CapacitorUnits(_)))
        .collect();
    let mut twice: BTreeSet<String> = BTreeSet::new();
    for r in &whole_passive {
        for n in r.passives().unwrap_or_default() {
            let count = whole_passive
                .iter()
                .filter(|p| p.passives().unwrap_or_default().contains(&n))
                .count();
            if count > 1 {
                twice.insert(n);
            }
        }
    }
    if !twice.is_empty() {
        let twice: Vec<String> = twice.into_iter().collect();
        return refused(format!(
            "{what} draws {} in two passive rows; a resistor or a capacitor is drawn once",
            twice.join(", ")
        ));
    }
    let unit_rows: Vec<&CapacitorUnits> = rows
        .iter()
        .filter_map(|r| match r {
            Native::CapacitorUnits(u) => Some(u),
            _ => None,
        })
        .collect();
    let mut both: BTreeSet<String> = BTreeSet::new();
    for u in &unit_rows {
        for n in u.names() {
            if whole_passive
                .iter()
                .any(|p| p.passives().unwrap_or_default().contains(&n))
            {
                both.insert(n);
            }
        }
    }
    if !both.is_empty() {
        let both: Vec<String> = both.into_iter().collect();
        return refused(format!(
            "{what} draws {} in a row of its own and in rows of capacitor units; a capacitor is \
             drawn whole or as units",
            both.join(", ")
        ));
    }
    placed_once(rows, what)?;
    ringless(rows)?;
    // The rows that stack as one drawing each, outside wells, which end a
    // run of rows of transistors and taps in a well: passive rows and rows
    // of cells.
    let whole: Vec<&Native> = rows.iter().filter(|r| r.drawn_whole()).collect();
    let mut breaks: BTreeSet<usize> = BTreeSet::new();
    let mut seen = 0;
    for row in rows {
        if !row.drawn_whole() {
            seen += 1;
        } else if 0 < seen && seen < cells.len() {
            breaks.insert(seen);
        }
    }
    // A frame of rows of cells or of passive rows may hold tap rows and no
    // transistors: each a substrate tie beside them.
    let beside = !whole.is_empty();
    if !cells.is_empty() || whole.is_empty() {
        let owned_cells: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
        let problems = checking::native_problems(
            tech,
            &owned_cells,
            given.devices,
            given.grounds,
            &breaks,
            beside,
        );
        if !problems.is_empty() {
            return Err(Failure::Problems {
                problems,
                frame: frame.to_string(),
                index,
            });
        }
    }
    let rising: BTreeSet<usize> = breaks.iter().map(|k| cells.len() - k).collect();
    if !gaps.is_empty() && gaps.len() + 1 != rows.len() {
        return refused(format!(
            "{what} needs one gap per adjacent row pair, from top to bottom"
        ));
    }
    if let Some(k) = gaps.iter().position(StatedGap::wrong) {
        // At the source of the row above the first wrong gap, where the
        // diagram declares it, its derived source's line, as a row's own
        // refusal stands, where the gap has no place of its own: a stated
        // gap's statement is refused at its own place before the rows are
        // placed (messages.rs, `declared`).
        let words = wrong_gap(what, rows, k, &gaps[k]);
        return refused(located(&rows[k].source().map(str::to_string), &words));
    }
    let taps: BTreeSet<String> = cells
        .iter()
        .filter_map(|c| match c {
            CellRow::Taps(t) => Some(t.name.clone()),
            CellRow::Transistors(_) => None,
        })
        .collect();
    let mut sorted_widths: Vec<&(String, Value)> = rail_widths.iter().collect();
    sorted_widths.sort_by(|a, b| a.0.cmp(&b.0));
    let mut widths: Vec<(String, i64)> = Vec::new();
    for (name, width) in sorted_widths {
        if !taps.contains(name) {
            let all: Vec<&str> = taps.iter().map(String::as_str).collect();
            let listed = if all.is_empty() {
                "there are none".to_string()
            } else {
                all.join(", ")
            };
            return refused(format!(
                "{what} rail_widths names {}, which is no tap row's name ({listed})",
                quoted(name)
            ));
        }
        let nm = match width.int() {
            Some(nm) if nm > 0 => nm,
            _ => {
                return refused(format!(
                    "{what} rail_widths gives {} {}: a rail's width is a whole number of \
                     nanometres",
                    quoted(name),
                    width.repr()
                ));
            }
        };
        let declaration = cells
            .iter()
            .find_map(|c| match c {
                CellRow::Taps(t) if t.name == *name => Some(t),
                _ => None,
            })
            .expect("a tap row of the name");
        if declaration.rail_width != Value::None {
            return refused(format!(
                "{}: rail_width is also given by {what}'s rail_widths; state a tap row's \
                 width once, on tap(...)",
                CellRow::Taps(declaration.clone()).code()
            ));
        }
        widths.push((name.clone(), nm));
    }
    // The widths in the mapping's order, as `_tap_row` reads them, and as
    // the description writes them, by their reprs.
    let words: Vec<(String, String)> = rail_widths
        .iter()
        .map(|(n, w)| (n.clone(), w.repr()))
        .collect();
    let rail_widths: Vec<(String, i64)> = rail_widths
        .iter()
        .filter_map(|(n, w)| w.whole().map(|w| (n.clone(), w)))
        .collect();
    let given_gaps: Vec<StatedGap> = if gaps.is_empty() {
        vec![StatedGap::AtLeast(0); rows.len().saturating_sub(1)]
    } else {
        gaps.to_vec()
    };
    let actual: Vec<i64> = given_gaps.iter().map(StatedGap::nm).collect();
    let replay = stated.is_some();
    let stated: &[StatedGap] = stated.unwrap_or(&given_gaps);
    // The gaps as stated, and as their reprs write them, an int's of a
    // subclass of int's by its own.
    let stated_words: Vec<String> = stated.iter().map(StatedGap::repr).collect();
    let stated: Vec<Gap> = stated
        .iter()
        .map(|g| g.gap().unwrap_or(Gap::Pinned(0)))
        .collect();
    // Each row of cells, top to bottom, in its own coordinates, and placed
    // across by the meets, which join neighbouring rows across a pinned
    // gap, and the line-ups, which join nothing.
    let mut instance_rows: Vec<Named<'_>> = Vec::new();
    for r in rows {
        if let Native::Instances(declared) = r {
            instance_rows.push(Named {
                name: r.name(),
                declared,
                drawn: cells::drawn_in(
                    tech,
                    given.least,
                    &given.children,
                    declared,
                    given.fill_groups,
                )?,
            });
        }
    }
    let pairs = cells::met(tech, given.least, &mut instance_rows, meets, line_ups)?;
    // A pin refuses what the pins that its meets join it to refuse. A
    // line-up joins no pins, and nothing past here reads it: its rows stack
    // and are checked as any two rows are.
    cells::met_no_cuts(tech, &mut instance_rows, meets, &pairs)?;
    neighbours(rows, meets, &stated, &stated_words)?;
    // Each passive row's drawing, in its own coordinates, and of a row of a
    // capacitor or of its units, its bound's spaces of its own.
    let resistor_partners = resistor_image_partners(given, rows, images);
    let mut drawings: Vec<(String, Drawing)> = Vec::new();
    let mut spaces: Vec<(String, Vec<(String, i64)>)> = Vec::new();
    for r in &passive {
        let (drawing, bottom) = match r {
            Native::Resistors(declaration) => {
                let mut drawing =
                    resistor_row(given, declaration, resistor_partners.get(&r.name()))?;
                devices::named(&mut drawing.sized, &r.name());
                drawings.push((r.name(), drawing));
                continue;
            }
            Native::Diodes(declaration) => {
                let mut drawing = diode_row(given, declaration)?;
                devices::named(&mut drawing.sized, &r.name());
                drawings.push((r.name(), drawing));
                continue;
            }
            Native::Capacitors(declaration) => capacitor_row(given, declaration)?,
            Native::CapacitorUnits(declaration) => units_row(given, declaration)?,
            _ => continue,
        };
        let mut by: Vec<(String, i64)> = vec![(bottom, drawing.clearance)];
        for o in spacing::plate_obstacles(tech, &spacing_shapes(&drawing.shapes)) {
            match by.iter_mut().find(|(l, _)| l == o.layer) {
                Some((_, v)) => *v = 0,
                None => by.push((o.layer.to_string(), 0)),
            }
        }
        spaces.push((r.name(), by));
        drawings.push((r.name(), drawing));
    }
    units_counted(given, &unit_rows, what)?;
    check_images(given, rows, images, &drawings, what)?;
    let planned: Vec<planning::Row> = if !cells.is_empty() {
        let owned_cells: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
        let (device_image, net_image) =
            mirroring::mirror_map(&owned_cells, given.devices).map_err(Error::Rows)?;
        let plan_given = planning::Given {
            tech,
            devices: given.devices,
            net_image: &net_image.into_iter().collect(),
            device_image: &device_image.into_iter().collect(),
            matched: given.matched,
            current: given.current,
            grounds: given.grounds,
        };
        let planned = planning::plan(&owned_cells, &plan_given).map_err(planning_failure)?;
        // Reject forbidden nested n-well guard rings and ineligible butted
        // rows before aggregating finger-width problems, so neither is hidden
        // behind a widening hint that leaves the frame unplaceable.
        holes(tech, &planned)?;
        for row in planned.iter().rev() {
            if let planning::Row::Mos(plan) = row
                && plan.butted
            {
                mos::check_butted_row(tech, &plan.groups, plan.dummies, plan.symmetric)?;
                if plan.symmetric {
                    mos::check_butted_row(tech, &plan.images, plan.dummies, true)?;
                }
            }
        }
        planned
    } else {
        Vec::new()
    };
    // A frame whose rows stand under two sets of MOSFET markers or more
    // reads each row's view; any other its class's
    // (proposals/done/mosfet_classes.md, "Step 6 design").
    let mixed = if cells.is_empty() {
        None
    } else {
        let owned: Vec<CellRow> = cells.iter().map(|c| (*c).clone()).collect();
        MixedFrame::of(tech, &owned, given.devices, &breaks)?
    };
    let first_class: Option<String> = planned.iter().find_map(|row| match row {
        planning::Row::Mos(plan) => plan.groups.first().map(|g| g.device_class.clone()),
        planning::Row::Tap(_) => None,
    });
    let device_class = if mixed.is_some() { None } else { first_class };
    let frame_tech = match &device_class {
        Some(cls) => tech.of_class(cls)?,
        None => tech.clone(),
    };
    let marked_class: Option<String> = planned.iter().find_map(|row| match row {
        planning::Row::Mos(plan) => plan.groups.first().and_then(|g| {
            let entry = tech.mos_class_layout(&g.device_class)?;
            (!entry.markers.is_empty()).then(|| g.device_class.clone())
        }),
        planning::Row::Tap(_) => None,
    });
    if let Some(cls) = marked_class.filter(|_| !whole.is_empty()) {
        return refused(format!(
            "{what}: a frame of {cls} transistors cannot also hold passive rows or rows of cells; \
             put passive rows and rows of cells in a frame of their own"
        ));
    }
    Ok(PreparedFrame {
        rows,
        cells,
        passive,
        rising,
        words,
        rail_widths,
        actual,
        replay,
        stated_words,
        stated,
        instance_rows,
        pairs,
        drawings,
        spaces,
        planned,
        meets,
        images: images.to_vec(),
        what: what.to_string(),
        frame: frame.to_string(),
        index,
        device_class,
        tech: frame_tech,
        mixed,
    })
}

/// Stored device class name for a frame: omitted ("") when the frame has no
/// MOSFET class or its class is the descriptor's one marker-free class, so
/// existing stored records stay byte-identical.
fn stored_device_class(tech: &Tech, frame_class: Option<&str>) -> String {
    match frame_class {
        Some(cls) if tech.base_mos_class() != Some(cls) => cls.to_string(),
        _ => String::new(),
    }
}

/// A mixed frame's plan of its bands and bounds (proposals/done/mosfet_classes.md,
/// "Step 6 design"), its rows of transistors and taps bottom up: their
/// names, rows, views, connected wells' views and indices, and markers;
/// the stacking that holds every bound, between neighbours in their gaps
/// and beyond a neighbour by raising rows; and each run's band's edges'
/// constants.
struct MixedPlan<'a> {
    names: Vec<String>,
    rows: Vec<mos::Row>,
    views: Vec<&'a Tech>,
    wells: Vec<Vec<&'a Tech>>,
    well_of: Vec<Option<usize>>,
    markers: Vec<Vec<String>>,
    outward: Vec<stacking::Outward>,
    stacking: stacking::Mixed<'a>,
    bands: Vec<runs::Band>,
}

impl MixedPlan<'_> {
    /// The frame as the runs read it.
    fn frame<'p>(&'p self, tech: &'p Tech, least: LeastRows) -> runs::MarkedRows<'p> {
        runs::MarkedRows {
            tech,
            least,
            rows: &self.rows,
            names: &self.names,
            views: &self.views,
            wells: &self.wells,
            well_of: &self.well_of,
            markers: &self.markers,
            outward: &self.outward,
        }
    }

    /// How far the `k`th ring around a ring's well, which its tap rows
    /// `rows` (bottom up, its bottom and its top) stand in or around,
    /// encloses the taps of its ring or of the ring that it surrounds: its
    /// connected well's enclosure of taps, the base figure where neither
    /// stands in a well.
    fn annulus(&self, tech: &Tech, rows: (usize, usize)) -> Result<i64> {
        let (low, _) = rows;
        let mut found = stacking::well_enclosure(&self.wells[low], "tap")?;
        if let Some(inner) = self.wells.get(low + 1) {
            found = found.max(stacking::well_enclosure(inner, "tap")?);
        }
        if found == 0 {
            found = tech.enclosure("nwell", "tap")?.sides;
        }
        Ok(found)
    }
}

/// A ring around a ring's bottom and top tap rows, by their index bottom up.
type TapRowsOf = Vec<(usize, usize)>;

/// Of the rings around rings of `cells` (top down), where the rows `placed`
/// (bottom up) stand and `columns` stand their columns, each as `edged`
/// draws its well ([`Second`]), and its bottom and top tap rows by their
/// index bottom up, as native placement gives them once it has placed the
/// rings (`placed_rings`).
fn seconds_at(
    cells: &[&CellRow],
    placed: &[Stacked],
    columns: &[(String, rings::Columns)],
) -> Result<(Vec<Second>, TapRowsOf)> {
    let n = cells.len();
    let row = |k: usize| -> Result<mos::Row> {
        match &placed[n - 1 - k] {
            Stacked::Row(r) => Ok(r.clone()),
            Stacked::Drawing(_) | Stacked::Cells(_) => Err(Error::Assertion(String::new())),
        }
    };
    let spans = ring_taps(cells);
    let found_of = |name: &str| -> Result<&rings::Columns> {
        columns
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c)
            .ok_or_else(|| Error::Devices(devices::Error::Key(name.to_string())))
    };
    // A ring's columns' taps, from its net's lowest tap row's tap to its
    // highest's, as `placed_rings` gives them.
    let columns_of = |name: &str, top: usize, bottom: usize| -> Result<(Rect, Rect)> {
        let found = found_of(name)?;
        let taps: Vec<mos::Row> = (top..=bottom)
            .filter(|&k| matches!(cells[k], CellRow::Taps(t) if t.net == found.net))
            .map(row)
            .collect::<Result<_>>()?;
        let y0 = crate::least(taps.iter().map(|t| t.active.y0))?;
        let y1 = crate::most(taps.iter().map(|t| t.active.y1))?;
        Ok((
            Rect::checked(found.left, y0, found.left + found.width, y1)?,
            Rect::checked(found.right, y0, found.right + found.width, y1)?,
        ))
    };
    let mut seconds = Vec::new();
    let mut rows_of = Vec::new();
    for (name, (top, bottom)) in &spans {
        let CellRow::Taps(declaration) = cells[*top] else {
            continue;
        };
        if declaration.around.is_empty() {
            continue;
        }
        let Some((_, (inner_top, inner_bottom))) =
            spans.iter().find(|(n, _)| *n == declaration.around)
        else {
            continue;
        };
        let inner_columns = columns_of(&declaration.around, *inner_top, *inner_bottom)?;
        let mut around = vec![inner_columns.0, inner_columns.1];
        around.push(row(*inner_top)?.active);
        around.push(row(*inner_bottom)?.active);
        let low = row(*bottom)?;
        seconds.push(Second {
            kind: low.kind.clone(),
            columns: columns_of(name, *top, *bottom)?,
            taps: (low, row(*top)?),
            inner: devices::bounding(around)?,
        });
        rows_of.push((n - 1 - bottom, n - 1 - top));
    }
    Ok((seconds, rows_of))
}

/// A mixed frame's wells where its rows stand, `placed` (bottom up): every
/// piece of its connected wells, each span and each ring around a ring's
/// annulus, with its edges, by its rows' wells' figures; and its rings
/// around rings' tap rows (bottom up), by which the annuli's edges stand.
fn mixed_wells(
    tech: &Tech,
    plan: &MixedPlan<'_>,
    cells: &[&CellRow],
    placed: &[Stacked],
    columns: &[(String, rings::Columns)],
) -> Result<(Vec<stacking::Edged>, TapRowsOf)> {
    let (seconds, rows_of) = seconds_at(cells, placed, columns)?;
    let edged = stacking::edged_by(
        tech,
        placed,
        &[],
        &seconds,
        &|i, r| plan.stacking.reach(i, r),
        &|k| plan.annulus(tech, rows_of[k]),
    )?;
    let wells = edged
        .into_iter()
        .filter(|(s, _)| s.layer == "nwell")
        .collect();
    Ok((wells, rows_of))
}

/// The items that a band reads of `wells`, a mixed frame's well pieces
/// where its rows stand at `offsets` (bottom up), each edge by a row, an
/// annulus's by its ring's tap rows, `seconds`, each with its connected
/// well, `well_of`'s of the row that sets its bottom.
fn well_items(
    wells: &[stacking::Edged],
    seconds: &[(usize, usize)],
    offsets: &[i64],
    well_of: &[Option<usize>],
) -> Vec<runs::Item> {
    let row = |e: &stacking::Edge| -> usize {
        match e.row {
            Setter::Placed(i) => i,
            Setter::Second(k, end) => {
                if end == 0 {
                    seconds[k].0
                } else {
                    seconds[k].1
                }
            }
            Setter::Column(..) => unreachable!("a well's edge is a row's"),
        }
    };
    wells
        .iter()
        .map(|(s, (low, high))| {
            let (lo, hi) = (row(low), row(high));
            runs::Item {
                layer: s.layer.clone(),
                kind: runs::Kind::Well,
                rect: s.rect,
                low: (lo, low.y - offsets[lo]),
                high: (hi, high.y - offsets[hi]),
                well: well_of[lo],
            }
        })
        .collect()
}

/// A mixed frame's plan of its bands and bounds (proposals/done/mosfet_classes.md,
/// "Step 6 design"), of `m`, its rows' markers and views, `cells` (top
/// down), `built` (bottom up), stacked with the gaps `gaps` (bottom up),
/// and its rings' `columns`: its wells' bounds, which need no band;
/// a provisional placement, the rows stacked with those, where the
/// contributors' edges stand, each a row and a constant that no gap
/// changes; each run's band's constants; and every bound, of the five
/// kinds, between neighbours part of their gap and beyond a neighbour
/// raising its upper row.
fn plan_mixed<'a>(
    given: &Given<'_>,
    m: &'a MixedFrame,
    cells: &[&CellRow],
    built: &[Stacked],
    gaps: &[i64],
    columns: &[(String, rings::Columns)],
) -> Placing<MixedPlan<'a>> {
    let tech = given.tech;
    let n = built.len();
    let rows: Vec<mos::Row> = built
        .iter()
        .map(|r| match r {
            Stacked::Row(r) => Ok(r.clone()),
            Stacked::Drawing(_) | Stacked::Cells(_) => Err(Error::Assertion(
                "a mixed frame holds rows of transistors and taps alone".into(),
            )),
        })
        .collect::<Result<_>>()?;
    let mut plan = MixedPlan {
        names: cells.iter().rev().map(|c| cell_name(c)).collect(),
        rows,
        views: (0..n).map(|i| m.view(n - 1 - i)).collect(),
        wells: (0..n).map(|i| m.well_views(n - 1 - i)).collect(),
        well_of: (0..n).map(|i| m.wells[n - 1 - i]).collect(),
        markers: (0..n).map(|i| m.markers[n - 1 - i].clone()).collect(),
        outward: vec![(None, None); n],
        stacking: stacking::Mixed::default(),
        bands: Vec::new(),
    };
    // Each ring around a ring of a well's taps draws an annulus whose caps
    // reach past its outer tap rows to the n-well's least width, which may
    // be further than the well's enclosure of its taps (`stacking::annulus`).
    for (_, (top, bottom)) in ring_taps(cells) {
        let CellRow::Taps(declaration) = cells[top] else {
            continue;
        };
        let (low, high) = (n - 1 - bottom, n - 1 - top);
        if declaration.around.is_empty() || !crate::checking::in_well(&plan.rows[low].kind) {
            continue;
        }
        let least_width = tech.width("nwell")?;
        let enclosure = plan.annulus(tech, (low, high))?;
        let reach = |r: &mos::Row| {
            stacking::annulus_reach(enclosure, least_width, r.active.y1 - r.active.y0)
        };
        plan.outward[low].0 = Some(reach(&plan.rows[low]));
        plan.outward[high].1 = Some(reach(&plan.rows[high]));
    }
    let gaps_n = n.saturating_sub(1);
    let (neighbours, beyond) = runs::split(plan.frame(tech, given.least).well_bounds()?, gaps_n);
    plan.stacking = stacking::Mixed {
        views: plan.views.clone(),
        wells: plan.wells.clone(),
        neighbours,
        beyond,
        outward: plan.outward.clone(),
    };
    // The provisional placement, where the contributors' edges are read.
    let offsets = stacking::native_offsets_mixed(tech, given.least, built, gaps, &plan.stacking)?;
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&offsets)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let (wells, seconds) = mixed_wells(tech, &plan, cells, &placed, columns)?;
    let mut items = runs::owned_items(&plan.rows, &offsets);
    items.extend(well_items(&wells, &seconds, &offsets, &plan.well_of));
    let frame = plan.frame(tech, given.least);
    let bands = frame.constants(&frame.runs(), &items)?;
    let bounds = frame.bounds(&bands, &items)?;
    let (neighbours, beyond) = runs::split(bounds, gaps_n);
    plan.bands = bands;
    plan.stacking.neighbours = neighbours;
    plan.stacking.beyond = beyond;
    Ok(plan)
}

/// A mixed frame's latch-up reaches and their limits' steps, measured with
/// every gap at its least as the lowering reads it, `Rows.least`, which
/// no bound beyond a neighbour raises, every piece of its wells, a ring
/// around a ring's annulus among them, as the tap distance reads them
/// (proposals/done/mosfet_classes.md, "Step 6 design").
#[allow(clippy::too_many_arguments)]
fn least_measured_mixed(
    given: &Given<'_>,
    plan: &MixedPlan<'_>,
    planned: &[planning::Row],
    built: &[Stacked],
    cells: &[&CellRow],
    columns: &[(String, rings::Columns)],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let tech = given.tech;
    let (leasts, _) = stacking::least_mixed(tech, given.least, built, &plan.stacking)?;
    let mut least = vec![0];
    for gap in &leasts {
        least.push(least[least.len() - 1] + gap);
    }
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&least)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let (wells, seconds) = mixed_wells(tech, plan, cells, &placed, columns)?;
    let drawing = row_taps::drawing_of(&placed, wells.iter().map(|(s, _)| s.rect).collect())?;
    measures_at(
        tech, planned, &placed, &least, wells, &seconds, &drawing, rising, names, offsets, held,
    )
}

/// A mixed frame's bands where its rows stand, `offsets` (bottom up), from
/// `shapes`, its shapes so far, by their `owners` and `edges`, each added
/// to `shapes` with its edges by its run's outer rows; and step 3's bounds
/// that keep each contributor inside its band, run by run, each by its two
/// rows' names; or a refusal of a contributor that the rows leave outside
/// its band.
fn mixed_bands(
    given: &Given<'_>,
    plan: &MixedPlan<'_>,
    shapes: &mut Vec<Shape>,
    owners: &ByShape<String>,
    edges: &mut ByShape<Edges>,
    offsets: &[i64],
) -> Placing<Vec<Apart>> {
    let index_of = |name: &str| -> usize {
        plan.names
            .iter()
            .position(|n| n == name)
            .expect("a row of the frame")
    };
    let mut items = Vec::new();
    for s in shapes.iter() {
        let Some(kind) = runs::kind_of(&s.layer) else {
            continue;
        };
        let (low, high) = if let Some(((lo, lo_c), (hi, hi_c))) = edges.get(s) {
            ((index_of(lo), *lo_c), (index_of(hi), *hi_c))
        } else if let Some(owner) = owners.get(s) {
            let i = index_of(owner);
            ((i, s.rect.y0 - offsets[i]), (i, s.rect.y1 - offsets[i]))
        } else {
            return Err(Failure::Error(Error::Assertion(format!(
                "contributor {} {} has neither owner nor edges",
                s.layer, s.rect
            ))));
        };
        items.push(runs::Item {
            layer: s.layer.clone(),
            kind,
            rect: s.rect,
            low,
            high,
            well: (kind == runs::Kind::Well)
                .then(|| plan.well_of[low.0])
                .flatten(),
        });
    }
    let frame = plan.frame(given.tech, given.least);
    let (bands, bounds) = match frame.drawn(&plan.bands, &items, offsets)? {
        Ok(found) => found,
        Err(words) => return refused(words),
    };
    for (band, (lo, lo_c), (hi, hi_c)) in bands {
        edges.insert(
            &band,
            (
                (plan.names[lo].clone(), lo_c),
                (plan.names[hi].clone(), hi_c),
            ),
        );
        shapes.push(band);
    }
    Ok(bounds
        .into_iter()
        .map(|(b, reason)| Apart {
            lower: plan.names[b.lower].clone(),
            upper: plan.names[b.upper].clone(),
            least: b.least,
            reason,
        })
        .collect())
}

/// Assemble one marker band rectangle per MOSFET marker of `tech.markers()`
/// around the frame's contributors (diffusion, taps, poly, wells; never
/// implants), append each band to `shapes` with its outer-row `edges`, check
/// that every contributor stays enclosed at the placed `offsets`, and return
/// the deduplicated contributor bounds (`Rows.marker_bounds`).
#[allow(clippy::too_many_arguments)]
fn assemble_marker_bands(
    tech: &Tech,
    least: LeastRows,
    rows: &[Native],
    built: &[Stacked],
    groups: &[Option<usize>],
    offsets: &[i64],
    shapes: &mut Vec<Shape>,
    owners: &ByShape<String>,
    edges: &mut ByShape<Edges>,
) -> Placing<Vec<Apart>> {
    if tech.markers().is_empty() || rows.is_empty() {
        return Ok(Vec::new());
    }
    let n = rows.len();
    let index_of = |name: &str| -> usize {
        let k = rows.iter().position(|r| r.name() == name).expect("a row");
        n - 1 - k
    };
    let bottom_idx = 0usize;
    let top_idx = n - 1;
    let bottom_name = rows[n - 1].name();
    let top_name = rows[0].name();

    // Outer rows' least distance: depends only on `built` (independent of
    // stated or solved gaps) so band edges depend on outer rows alone and
    // re-placing after a solve reproduces the exact band.
    let zeros = vec![0; built.len().saturating_sub(1)];
    let least_offsets =
        stacking::native_offsets_abutting(tech, least, built, &zeros, &[], groups)?.0;
    let least_span = least_offsets[top_idx] - least_offsets[bottom_idx];

    let least_cap = tech.extension("poly", "diff")?;
    let cap_growth = tech
        .relaxed_end_cap()?
        .map_or(0, |relaxed| (relaxed - least_cap).max(0));

    #[derive(Clone, Copy)]
    enum Kind {
        Diffusion,
        Poly,
        Well,
    }
    struct Contributor<'a> {
        layer: &'a str,
        rect: Rect,
        kind: Kind,
        low_i: usize,
        low_c: i64,
        high_i: usize,
        high_c: i64,
    }

    let mut contributors: Vec<Contributor<'_>> = Vec::new();
    for s in shapes.iter() {
        let kind = match s.layer.as_str() {
            "diff" | "tap" => Kind::Diffusion,
            "poly" => Kind::Poly,
            "nwell" => Kind::Well,
            _ => continue,
        };
        let (low_i, low_c, high_i, high_c) = if let Some(((lo, lo_c), (hi, hi_c))) = edges.get(s) {
            (index_of(lo), *lo_c, index_of(hi), *hi_c)
        } else if let Some(owner) = owners.get(s) {
            let idx = index_of(owner);
            (idx, s.rect.y0 - offsets[idx], idx, s.rect.y1 - offsets[idx])
        } else {
            return Err(Failure::Error(Error::Assertion(format!(
                "contributor {} {} has neither owner nor edges",
                s.layer, s.rect
            ))));
        };
        contributors.push(Contributor {
            layer: s.layer.as_str(),
            rect: s.rect,
            kind,
            low_i,
            low_c,
            high_i,
            high_c,
        });
    }
    if contributors.is_empty() {
        return Ok(Vec::new());
    }

    let mut bands: Vec<(Shape, Edges)> = Vec::new();
    let mut bounds: Vec<Apart> = Vec::new();
    let mut record_bound = |lower: String, upper: String, need: i64, reason: String| {
        if let Some(existing) = bounds
            .iter_mut()
            .find(|b| b.lower == lower && b.upper == upper)
        {
            if need > existing.least {
                existing.least = need;
                existing.reason = reason;
            }
        } else {
            bounds.push(Apart {
                lower,
                upper,
                least: need,
                reason,
            });
        }
    };

    for marker_name in tech.markers() {
        let marker = tech.mos_marker(marker_name).expect("active MOSFET marker");
        let min_width = tech.layer(marker_name)?.min_width_nm;
        let reach_x = |kind: Kind| -> i64 {
            match kind {
                Kind::Diffusion => marker.diffusion_enclosure_nm,
                Kind::Poly => marker.poly_enclosure_nm,
                Kind::Well => 0,
            }
        };
        let reach_y = |kind: Kind| -> i64 {
            match kind {
                Kind::Diffusion => marker.diffusion_enclosure_nm,
                Kind::Poly => marker.poly_enclosure_nm + cap_growth,
                Kind::Well => 0,
            }
        };

        let raw_x0 = contributors
            .iter()
            .map(|c| c.rect.x0 - reach_x(c.kind))
            .min()
            .expect("non-empty contributors");
        let raw_x1 = contributors
            .iter()
            .map(|c| c.rect.x1 + reach_x(c.kind))
            .max()
            .expect("non-empty contributors");
        let mut x0 = tech.snap_down(raw_x0)?;
        let mut x1 = tech.snap_up(raw_x1)?;
        if x1 - x0 < min_width {
            let short = min_width - (x1 - x0);
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            x0 -= grow;
            x1 += grow;
        }

        let raw_bottom = contributors
            .iter()
            .filter(|c| c.low_i == bottom_idx)
            .map(|c| c.low_c - reach_y(c.kind))
            .min()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "bottom row {bottom_name} has no contributor for marker {marker_name}"
                )))
            })?;
        let raw_top = contributors
            .iter()
            .filter(|c| c.high_i == top_idx)
            .map(|c| c.high_c + reach_y(c.kind))
            .max()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "top row {top_name} has no contributor for marker {marker_name}"
                )))
            })?;
        let mut const_bottom = tech.snap_down(raw_bottom)?;
        let mut const_top = tech.snap_up(raw_top)?;
        let min_height = least_span + const_top - const_bottom;
        if min_height < min_width {
            let short = min_width - min_height;
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            const_bottom -= grow;
            const_top += grow;
        }

        let y0 = offsets[bottom_idx] + const_bottom;
        let y1 = offsets[top_idx] + const_top;
        let band = Shape::new(marker_name, Rect::checked(x0, y0, x1, y1)?, "");
        let band_edges = (
            (bottom_name.clone(), const_bottom),
            (top_name.clone(), const_top),
        );

        for c in &contributors {
            let enc = reach_y(c.kind);
            if c.low_i != bottom_idx {
                let need = const_bottom - c.low_c + enc;
                let actual_dist = offsets[c.low_i] - offsets[bottom_idx];
                let row_name = rows[n - 1 - c.low_i].name();
                if actual_dist < need {
                    let shortfall = need - actual_dist;
                    return refused(format!(
                        "row {row_name}'s {} shape {} breaks marker {marker_name}'s bottom edge \
                         by {shortfall} nm (needs {need} nm above bottom row {bottom_name}, \
                         placed at {actual_dist} nm)",
                        c.layer, c.rect
                    ));
                }
                let reason = format!(
                    "row {row_name} at least {} um above row {bottom_name}: keep {} inside \
                     marker {marker_name}'s bottom edge",
                    format_g(true_divide(need, 1000)),
                    c.layer
                );
                record_bound(bottom_name.clone(), row_name, need, reason);
            }
            if c.high_i != top_idx {
                let need = c.high_c + enc - const_top;
                let actual_dist = offsets[top_idx] - offsets[c.high_i];
                let row_name = rows[n - 1 - c.high_i].name();
                if actual_dist < need {
                    let shortfall = need - actual_dist;
                    return refused(format!(
                        "row {row_name}'s {} shape {} breaks marker {marker_name}'s top edge by \
                         {shortfall} nm (needs {need} nm below top row {top_name}, placed at \
                         {actual_dist} nm)",
                        c.layer, c.rect
                    ));
                }
                let reason = format!(
                    "row {top_name} at least {} um above row {row_name}: keep {} inside marker \
                     {marker_name}'s top edge",
                    format_g(true_divide(need, 1000)),
                    c.layer
                );
                record_bound(row_name, top_name.clone(), need, reason);
            }
        }
        bands.push((band, band_edges));
    }

    for (band, band_edges) in bands {
        edges.insert(&band, band_edges);
        shapes.push(band);
    }
    Ok(bounds)
}

/// Build, stack, and finish one prepared frame's rows.
fn finish_frame(given: &Given<'_>, prepared: PreparedFrame<'_>) -> Placing<Placement> {
    let PreparedFrame {
        rows,
        cells,
        passive,
        rising,
        words,
        rail_widths,
        actual,
        replay,
        stated_words,
        stated,
        instance_rows,
        pairs,
        drawings,
        spaces,
        mut planned,
        meets,
        images,
        what,
        frame,
        index,
        device_class,
        tech: frame_tech,
        mixed,
    } = prepared;
    let stored_class = stored_device_class(given.tech, device_class.as_deref());
    let frame_given = Given {
        tech: &frame_tech,
        ..*given
    };
    let given = &frame_given;
    let tech = given.tech;
    let frame = frame.as_str();
    // Each row of transistors and taps by its own view, by its index bottom
    // up: a mixed frame's under its markers (proposals/done/mosfet_classes.md,
    // "Step 6 design"), any other frame's its class's.
    let n_cells = cells.len();
    let view_of = |k: usize| -> &Tech {
        match &mixed {
            Some(m) => m.view(n_cells - 1 - k),
            None => tech,
        }
    };
    let views: Vec<&Tech> = (0..n_cells).map(view_of).collect();
    let mut built_cells: Vec<mos::Row> = Vec::new();
    let mut plans: Vec<(String, MosRow)> = Vec::new();
    let columns: Vec<(String, rings::Columns)>;
    if !cells.is_empty() {
        // Each transistor row's regions without a contact, once its groups
        // are planned: by rules 1 to 7, of the block's series nodes that no
        // tap row takes, then kept where a matched group would stand
        // contacted unalike (rule 8).
        let series = uncontacted::untapped(&given.uncontacted.series, tap_nets(rows));
        let mut judged: Vec<&mut MosRow> = Vec::new();
        for (k, plan) in planned.iter_mut().enumerate() {
            if let planning::Row::Mos(plan) = plan {
                plan.uncontacted = uncontacted::joins(views[k], plan, &series)?;
                judged.push(plan);
            }
        }
        uncontacted::alike(&mut judged, &given.uncontacted.matched)?;
        let widths: Vec<building::Widths> = planned
            .iter()
            .filter_map(|r| match r {
                planning::Row::Mos(r) => Some(building::Widths::of(r)),
                planning::Row::Tap(_) => None,
            })
            .collect();
        // Each planned row's untaken nets, by its name, as the plans and the
        // declarations stand in reverse.
        let untaken: Vec<Vec<String>> = cells
            .iter()
            .rev()
            .map(|c| {
                given
                    .untaken
                    .get(&cell_name(c))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        let mut upright = building::upright_by(
            &views,
            given.least,
            &planned,
            given.single,
            &widths,
            &untaken,
        )?;
        // The heads that the statements of single cuts name by their pins,
        // each row that has one drawn again with them one cut.
        let declared: Vec<&CellRow> = cells.iter().rev().copied().collect();
        let names: Vec<String> = declared.iter().map(|c| cell_name(c)).collect();
        let heads = named_heads(
            &upright,
            &planned,
            &names,
            given.single_at,
            given.single,
            |k, words| {
                let source = match declared[k] {
                    CellRow::Taps(t) => t.source.clone(),
                    CellRow::Transistors(t) => t.source.clone(),
                };
                Failure::Error(Error::Rows(located(
                    &source,
                    &format!("{}: {words}", declared[k].code()),
                )))
            },
        )?;
        let mut transistor_rows = 0;
        for (k, plan) in planned.iter().enumerate() {
            let planning::Row::Mos(plan) = plan else {
                continue;
            };
            let row_widths = &widths[transistor_rows];
            transistor_rows += 1;
            if heads[k].is_empty() {
                continue;
            }
            let nets = untaken.get(k).map_or(&[][..], Vec::as_slice);
            upright[k] = building::build_mos_with(
                views[k],
                given.least,
                plan,
                given.single,
                row_widths,
                nets,
                &heads[k],
            )?;
        }
        for (k, ((built, nets), declaration)) in upright
            .iter()
            .zip(&untaken)
            .zip(cells.iter().rev())
            .enumerate()
        {
            if let Some(words) = untaken_room(
                views[k],
                given.least,
                built,
                nets,
                &cell_name(declaration),
                given.script,
            )? {
                let source = match declaration {
                    CellRow::Taps(t) => t.source.clone(),
                    CellRow::Transistors(t) => t.source.clone(),
                };
                return refused(located(
                    &source,
                    &format!("{}: {words}", declaration.code()),
                ));
            }
        }
        let turning = building::facing(&planned, upright.len())?;
        let mut built: Vec<mos::Row> = Vec::with_capacity(upright.len());
        for (row, turn) in upright.into_iter().zip(turning) {
            built.push(if turn { building::turned(&row)? } else { row });
        }
        for (plan, declaration) in planned.iter().zip(cells.iter().rev()) {
            if let planning::Row::Mos(plan) = plan {
                plans.push((cell_name(declaration), plan.clone()));
            }
        }
        let only: Vec<&mos::Row> = built.iter().filter(|r| r.rail.is_none()).collect();
        // Tap rows span the rows of transistors, or in a frame with none,
        // each tap a substrate tie, the rows of cells, or where there are
        // none, the passive rows, on the frame's axis: as far either side
        // of it as their farther edge, as a passive row stands centred by
        // its own figures, not by its box (an empty place, a capacitor's
        // cuts beside its top plates).
        let (span, centred): (Vec<Rect>, bool) = if !only.is_empty() {
            (Vec::new(), false)
        } else if !instance_rows.is_empty() {
            (
                instance_rows
                    .iter()
                    .map(|r| r.drawn.bbox())
                    .collect::<Result<_>>()?,
                false,
            )
        } else {
            (
                drawings
                    .iter()
                    .map(|(_, d)| d.bbox())
                    .collect::<std::result::Result<_, devices::Error>>()?,
                true,
            )
        };
        let only: Vec<&mos::Row> = if only.is_empty() {
            built.iter().collect()
        } else {
            only
        };
        let (left, right) = if span.is_empty() {
            (
                crate::least(only.iter().map(|r| r.extent().x0))?,
                crate::most(only.iter().map(|r| r.extent().x1))?,
            )
        } else {
            let (left, right) = (
                crate::least(span.iter().map(|r| r.x0))?,
                crate::most(span.iter().map(|r| r.x1))?,
            );
            if centred {
                let half = right.max(-left);
                (-half, half)
            } else {
                (left, right)
            }
        };
        let matched_nets: BTreeSet<String> = built
            .iter()
            .flat_map(|r| {
                r.terminals
                    .iter()
                    .filter(|t| t.matched)
                    .map(|t| t.net.clone())
            })
            .collect();
        let (x0, x1) = (tech.snap_down(left)?, tech.snap_up(right)?);
        let mut tapped = Vec::with_capacity(built.len());
        for (k, (r, declaration)) in built.iter().zip(cells.iter().rev()).enumerate() {
            tapped.push(match declaration {
                CellRow::Taps(t) => tap_row(
                    &Given {
                        tech: views[k],
                        ..*given
                    },
                    r,
                    t,
                    x0,
                    x1,
                    &rail_widths,
                    matched_nets.contains(&r.net),
                )?,
                CellRow::Transistors(_) => r.clone(),
            });
        }
        let found = ringed(
            given,
            &cells,
            tapped,
            &rail_widths,
            &matched_nets,
            mixed.as_ref(),
        )?;
        built_cells = found.0;
        columns = found.1;
        check_transistor_images(given, rows, &images, &cells, &built_cells, &what)?;
    } else {
        columns = Vec::new();
    }
    // Of each row of cells, the pins of it that each meet joins, by the
    // meet's index, whose metal keeps no space from the other row's.
    let met_pins = met_pins(meets, &pairs, &instance_rows);
    let mut stacked_cells: Vec<(String, Stacked)> = Vec::with_capacity(instance_rows.len());
    for (r, pins) in instance_rows.iter().zip(&met_pins) {
        let found = r.drawn.stacked(tech, pins)?;
        stacked_cells.push((r.name.clone(), Stacked::Cells(found)));
    }
    let mut cell_rows = built_cells.into_iter();
    let mut built: Vec<Stacked> = Vec::with_capacity(rows.len());
    for r in rows.iter().rev() {
        if r.passives().is_some() {
            let name = r.name();
            let drawing = drawings
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("a passive row's drawing");
            built.push(Stacked::Drawing(drawing));
        } else if let Native::Instances(_) = r {
            let name = r.name();
            let drawn = stacked_cells
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("a row of cells as placed");
            built.push(drawn);
        } else {
            built.push(Stacked::Row(cell_rows.next().expect("a row as built")));
        }
    }
    let reversed: Vec<i64> = actual.iter().rev().copied().collect();
    // Two rows of cells abut, edge to edge, only across a gap that a
    // statement pins at 0, which no lowering widens.
    let pinned: Vec<bool> = stated.iter().rev().map(|g| *g == Gap::Pinned(0)).collect();
    // Each passive row's `exclude_fill`, bottom up: two of one, whose fill
    // exclusions the layout merges, keep no space between them.
    let groups = fill_groups(given, rows);
    // A mixed frame's bands and bounds, planned before its rows are stacked
    // with them (proposals/done/mosfet_classes.md, "Step 6 design").
    let plan = match &mixed {
        Some(m) => Some(plan_mixed(given, m, &cells, &built, &reversed, &columns)?),
        None => None,
    };
    let (offsets, abutted) = match &plan {
        Some(p) => (
            stacking::native_offsets_mixed(tech, given.least, &built, &reversed, &p.stacking)?,
            vec![false; built.len().saturating_sub(1)],
        ),
        None => stacking::native_offsets_abutting(
            tech,
            given.least,
            &built,
            &reversed,
            &pinned,
            &groups,
        )?,
    };
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&offsets)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    touching(
        given,
        rows,
        meets,
        &pairs,
        &instance_rows,
        &met_pins,
        &offsets,
    )?;
    joined(given, rows, meets, &pairs, &instance_rows, &offsets)?;
    let (placed_cells, _, _) = cells_of(&placed, &offsets);
    let drawing = match &plan {
        Some(p) => {
            let (wells, _) = mixed_wells(tech, p, &cells, &placed, &columns)?;
            row_taps::drawing_of(&placed, wells.iter().map(|(s, _)| s.rect).collect())?
        }
        None => row_taps::drawing(tech, &placed)?,
    };
    let held = row_taps::check_distances(tech, &planned, &placed_cells, &drawing, &rising)?;
    let cell_names: Vec<String> = cells.iter().rev().map(|c| cell_name(c)).collect();
    let (reaches, stepped) = match &plan {
        Some(p) => least_measured_mixed(
            given,
            p,
            &planned,
            &built,
            &cells,
            &columns,
            &rising,
            &cell_names,
            &offsets,
            &held,
        )?,
        None => least_limits(
            given,
            index,
            &planned,
            &built,
            &groups,
            &rising,
            &cell_names,
            &offsets,
            &held,
        )?,
    };
    let measured: Vec<(String, TapDistance)> = held
        .iter()
        .map(|h| {
            (
                cell_names[h.row].clone(),
                TapDistance {
                    furthest: h.actual,
                    limit: h.limit,
                    taps: h.sides.iter().map(|&j| cell_names[j].clone()).collect(),
                },
            )
        })
        .collect();
    let mut records = Records::default();
    let mut native: Vec<Row> = Vec::with_capacity(rows.len());
    let mut head_cuts: Vec<(String, Shape)> = Vec::new();
    let mut cell_shapes: Vec<CellShape> = Vec::new();
    for ((declaration, drawn), &offset) in rows
        .iter()
        .zip(placed.iter().rev())
        .zip(offsets.iter().rev())
    {
        let name = declaration.name();
        if let Native::Instances(declared) = declaration {
            let drawn = instance_rows
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.drawn.moved(0, offset))
                .expect("a row of cells as placed");
            let groups = cells::fill_tags(tech, &cells::refs(&drawn.cells));
            cell_shapes.extend(
                drawn
                    .shapes()
                    .into_iter()
                    .zip(groups)
                    .map(|(shape, group)| CellShape {
                        shape,
                        row: name.clone(),
                        group,
                    }),
            );
            native.push(instance_row(
                tech,
                declaration,
                &drawn,
                offset,
                &mut records,
                frame,
                instance_nets(given, declared),
            )?);
            continue;
        }
        let drawn = match drawn {
            Stacked::Cells(_) => unreachable!("a row of cells, placed above"),
            Stacked::Drawing(d) => {
                native.push(passive_row(
                    tech,
                    declaration,
                    d,
                    offset,
                    &mut records,
                    frame,
                )?);
                continue;
            }
            Stacked::Row(r) => r,
        };
        let Native::Cell(cell) = declaration else {
            return Err(Failure::Error(Error::Assertion(String::new())));
        };
        for s in &drawn.shapes {
            records.owners.insert(s, name.clone());
        }
        let mut contacts = Vec::with_capacity(drawn.terminals.len());
        let shapes = spacing_shapes(&drawn.shapes);
        for (key, terminal) in pin_names(&name, &drawn.terminals) {
            // The cuts of a head that a statement names by this pin, which
            // the row drew with one cut, under the pin's name.
            if terminal.side == "gate" {
                head_cuts.extend(
                    (drawn.heads.iter())
                        .filter(|h| {
                            h.cut.net == terminal.net
                                && (h.strap.x0, h.strap.x1)
                                    == (terminal.strap.x0, terminal.strap.x1)
                        })
                        .map(|h| (key.clone(), h.cut.clone())),
                );
            }
            let strap = spacing::Shape {
                layer: "m1",
                rect: terminal.strap,
                net: &terminal.net,
            };
            let (window, support) = placed::window::vertical_window(tech, &key, &strap, &shapes)
                .map_err(|e| match e {
                    placed::window::Error::Tech(e) => Failure::from(e),
                    placed::window::Error::Uncovered(words) => Failure::Error(Error::Rows(words)),
                    placed::window::Error::Empty(e) => Failure::from(e),
                })?;
            if terminal.side != "gate" && terminal.side != "sd" {
                return Err(Failure::Error(Error::Assertion(String::new())));
            }
            let contact = Contact {
                name: key.clone(),
                shape: Shape::new("m1", window, &terminal.net),
                region: support,
                kind: terminal.side,
                up: Some(terminal.strap.cy() > drawn.active.cy()),
                matched: terminal.matched,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            records.pins.insert(&key, contact.shape.clone());
            records.objects.insert(&contact.obstacle(), support);
            records.anchors.insert(&key, name.clone());
            records.anchors.insert(&contact.obstacle(), name.clone());
            contacts.push(contact);
        }
        let mut rail = None;
        if let Some(r) = drawn.rail {
            let key = format!("{name}.rail");
            let contact = Contact {
                name: key.clone(),
                shape: Shape::new("m1", r, &drawn.net),
                region: r,
                kind: "rail",
                up: None,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            records.pins.insert(&key, contact.shape.clone());
            records.objects.insert(&contact.obstacle(), r);
            records.anchors.insert(&key, name.clone());
            records.anchors.insert(&contact.obstacle(), name.clone());
            rail = Some(contact);
        }
        let bound = format!("row.{name}");
        records.objects.insert(&bound, drawn.active);
        records.anchors.insert(&bound, name.clone());
        records
            .object_layers
            .insert(&bound, own_layers(tech, &drawn.shapes));
        let metal = metal(
            &name,
            &drawn.shapes,
            &mut records.objects,
            &mut records.anchors,
        )?;
        let extent = devices::bounding(drawn.shapes.iter().map(|s| s.rect))?;
        contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
        native.push(Row {
            declaration: declaration.clone(),
            name: name.clone(),
            active: drawn.active,
            envelope: Rect::checked(extent.x0, drawn.bottom, extent.x1, drawn.top)?,
            contacts,
            rail,
            nets: own_nets(&[cell], given.devices),
            offset,
            frame: frame.to_string(),
            clearance: 0,
            tap_distance: measured
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, t)| t.clone()),
            metal,
            plan: plans
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, p)| p.clone()),
            placements: Vec::new(),
            markers: match &mixed {
                Some(m) => cells
                    .iter()
                    .position(|c| cell_name(c) == name)
                    .map(|k| m.markers[k].clone())
                    .unwrap_or_default(),
                None => Vec::new(),
            },
            placed_instances: Vec::new(),
            subcell_twice_axis_y: None,
        });
    }
    let mut ring_tops = Vec::new();
    let rings = placed_rings(
        given,
        &cells,
        &placed_cells,
        &columns,
        &mut records.owners,
        &mut ring_tops,
        mixed.as_ref(),
    )?;
    // Each placed row's index in `placed` by its name, and its offset.
    let index_of = |name: &str| -> usize {
        let k = rows.iter().position(|r| r.name() == name).expect("a row");
        rows.len() - 1 - k
    };
    let mut ring_columns = Vec::new();
    let mut column_rows = Vec::new();
    for ring in &rings {
        let (low, high) = (index_of(&ring.taps.1), index_of(&ring.taps.0));
        let row = |i: usize| match &placed[i] {
            Stacked::Row(r) => r.clone(),
            Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("a ring's tap row"),
        };
        let found = &columns
            .iter()
            .find(|(n, _)| *n == ring.name)
            .expect("a ring's columns")
            .1;
        ring_columns.push(stacking::RingColumns {
            taps: ring.columns,
            layer: stacking::implant_of(&ring.kind).to_string(),
            meeting: rings::meeting(found, tech)?,
            rows: (row(low), row(high)),
        });
        column_rows.push((low, high));
    }
    let mut seconds = Vec::new();
    let mut second_rows = Vec::new();
    for ring in rings.iter().filter(|r| !r.around.is_empty()) {
        let inner = rings
            .iter()
            .find(|r| r.name == ring.around)
            .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
        let (low, high) = (index_of(&ring.taps.1), index_of(&ring.taps.0));
        let row = |i: usize| match &placed[i] {
            Stacked::Row(r) => r.clone(),
            Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("a ring's tap row"),
        };
        let mut around = vec![inner.columns.0, inner.columns.1];
        for name in [&inner.taps.0, &inner.taps.1] {
            if let Stacked::Row(r) = &placed[index_of(name)] {
                around.push(r.active);
            }
        }
        seconds.push(Second {
            kind: ring.kind.clone(),
            columns: ring.columns,
            taps: (row(low), row(high)),
            inner: devices::bounding(around)?,
        });
        second_rows.push((low, high));
    }
    let implants = match &plan {
        Some(p) => stacking::edged_by(
            tech,
            &placed,
            &ring_columns,
            &seconds,
            &|i, r| p.stacking.reach(i, r),
            &|k| p.annulus(tech, second_rows[k]),
        )?,
        None => stacking::edged(tech, &placed, &ring_columns, &seconds)?,
    };
    // The rows' shapes, bottom up: a row of cells' none, its cells' shapes
    // being the instances' that the drawing step places.
    let mut shapes: Vec<Shape> = Vec::new();
    let mut sized: Vec<devices::Sized> = Vec::new();
    let mut units: Vec<Unit> = Vec::new();
    let mut finger_units: Vec<Unit> = Vec::new();
    for r in &placed {
        match r {
            Stacked::Row(r) => {
                shapes.extend(r.shapes.iter().cloned());
                sized.extend(r.sized.iter().cloned());
                finger_units.extend(r.channels.iter().cloned());
            }
            Stacked::Cells(_) => {}
            Stacked::Drawing(d) => {
                shapes.extend(d.shapes.iter().cloned());
                sized.extend(d.sized.iter().cloned());
                units.extend(d.units.iter().cloned());
            }
        }
    }
    let mut ring_shapes = Vec::with_capacity(rings.len());
    for ring in &rings {
        ring_shapes.push(shapes.len());
        shapes.extend(ring.shapes.iter().cloned());
    }
    shapes.extend(implants.iter().map(|(s, _)| s.clone()));
    let mut fingers: ByName<i64> = ByName::default();
    let mut dummies = Vec::new();
    for (r, plan) in placed_cells.iter().zip(planned.iter()) {
        for (device, count) in &r.fingers {
            let had = fingers.get(device).copied().unwrap_or(0);
            fingers.insert(device, had + count);
        }
        let plan = match plan {
            planning::Row::Mos(p) => Some(p),
            planning::Row::Tap(_) => None,
        };
        dummies.extend(dummies_of(given, r, plan));
    }
    let mut strips: ByName<i64> = ByName::default();
    let mut plates: ByName<i64> = ByName::default();
    let mut diodes: ByName<i64> = ByName::default();
    for r in &passive {
        match r {
            Native::Resistors(d) => {
                for n in d.names() {
                    strips.insert(&n, given.resistors[&n].multiplier);
                }
            }
            Native::Capacitors(d) => {
                for n in &d.names {
                    plates.insert(n, given.capacitors[n].multiplier);
                }
            }
            Native::CapacitorUnits(d) => {
                for n in d.names() {
                    let had = plates.get(&n).copied().unwrap_or(0);
                    let drawn = i64::try_from(unit_count(d, &n)).expect("units within 64 bits");
                    plates.insert(&n, had + drawn);
                }
            }
            Native::Diodes(d) => {
                for n in &d.names {
                    diodes.insert(n, 1);
                }
            }
            _ => {}
        }
    }
    let description = format!(
        "Native rows (top to bottom):\n{}",
        described(&native, &stated, &stated_words, &words, "")
    );
    // Each edge by the row that sets it, by name, and how far above its
    // offset it stands.
    let at = |setter: Setter, y: i64| -> (String, i64) {
        let i = match setter {
            Setter::Placed(i) => i,
            Setter::Column(k, end) => {
                if end == 0 {
                    column_rows[k].0
                } else {
                    column_rows[k].1
                }
            }
            Setter::Second(k, end) => {
                if end == 0 {
                    second_rows[k].0
                } else {
                    second_rows[k].1
                }
            }
        };
        (rows[rows.len() - 1 - i].name(), y - offsets[i])
    };
    let mut edges: ByShape<Edges> = ByShape::default();
    for (s, (low, high)) in &implants {
        edges.insert(s, (at(low.row, low.y), at(high.row, high.y)));
    }
    for (k, ring) in rings.iter().enumerate() {
        let (low, high) = column_rows[k];
        for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
            edges.insert(
                s,
                (
                    at(Setter::Placed(low), s.rect.y0),
                    at(Setter::Placed(high), s.rect.y1),
                ),
            );
        }
    }
    // A ring's conductor piece: its bottom by the row that owns it, its top
    // by the row above, at whose bottom it stands. No reader of the edges
    // but the lowering's moving shapes takes them of a shape that a row
    // owns, so the seams and the stacking read the piece as before.
    for (piece, above) in &ring_tops {
        let own = records.owners.get(piece).expect("a ring's piece's owner");
        edges.insert(
            piece,
            (
                at(Setter::Placed(index_of(own)), piece.rect.y0),
                at(Setter::Placed(index_of(above)), piece.rect.y1),
            ),
        );
    }
    // Of a mixed frame, the rows whose views each well and each ring's
    // column tap are read by (`Rows.viewed`), top down.
    let mut viewed: ByShape<Vec<String>> = ByShape::default();
    if let Some(m) = &mixed {
        for (s, (low, _)) in implants.iter().filter(|(s, _)| s.layer == "nwell") {
            let at = match low.row {
                Setter::Placed(i) => i,
                Setter::Second(k, _) => second_rows[k].0,
                Setter::Column(k, _) => column_rows[k].0,
            };
            if let Some(well) = m.wells[n_cells - 1 - at] {
                let names: Vec<String> = (0..n_cells)
                    .filter(|&k| m.wells[k] == Some(well))
                    .map(|k| cell_name(cells[k]))
                    .collect();
                viewed.insert(s, names);
            }
        }
        for (k, ring) in rings.iter().enumerate() {
            let (low, high) = column_rows[k];
            let names: Vec<String> = (n_cells - 1 - high..=n_cells - 1 - low)
                .map(|j| cell_name(cells[j]))
                .collect();
            for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
                viewed.insert(s, names.clone());
            }
        }
    }
    let marker_bounds = match &plan {
        Some(p) => mixed_bands(given, p, &mut shapes, &records.owners, &mut edges, &offsets)?,
        None => assemble_marker_bands(
            tech,
            given.least,
            rows,
            &built,
            &groups,
            &offsets,
            &mut shapes,
            &records.owners,
            &mut edges,
        )?,
    };
    // A mixed frame's leasts and its bounds beyond a neighbour, which hold
    // whatever the gaps stated; any other frame's as `least_apart` gives them.
    let (least, bounds, mixed_beyond) = match &plan {
        Some(p) => {
            let (leasts, given_bounds) =
                stacking::least_mixed(tech, given.least, &built, &p.stacking)?;
            let beyond: Vec<Apart> = given_bounds
                .into_iter()
                .map(|k| {
                    let (b, reason) = &p.stacking.beyond[k];
                    Apart {
                        lower: p.names[b.lower].clone(),
                        upper: p.names[b.upper].clone(),
                        least: b.least,
                        reason: reason.clone(),
                    }
                })
                .collect();
            (leasts, Vec::new(), beyond)
        }
        None => {
            let (least, bounds) = stacking::least_apart(
                tech,
                given.least,
                &built,
                &offsets,
                &abutted,
                &groups,
                &stated.iter().rev().cloned().collect::<Vec<Gap>>(),
            )?;
            (least, bounds, Vec::new())
        }
    };
    // Each bound by its rows' names; `built` is bottom up, `rows` top down.
    let mut beyond: Vec<Apart> = bounds
        .into_iter()
        .map(|b| {
            let (lower, upper) = (
                rows[rows.len() - 1 - b.lower].name(),
                rows[rows.len() - 1 - b.upper].name(),
            );
            let reason = format!(
                "row {upper} at least {} um above row {lower}: the rules that a passive row \
                 keeps beyond its neighbour",
                format_g(true_divide(b.least, 1000))
            );
            Apart {
                lower,
                upper,
                least: b.least,
                reason,
            }
        })
        .collect();
    beyond.extend(mixed_beyond);
    if !replay {
        check_fill_exclusion_limit(
            given,
            rows,
            &stated,
            &beyond,
            &placed,
            &offsets,
            &instance_rows,
        )?;
    }
    let mut object_spaces: ByName<Vec<(String, i64)>> = ByName::default();
    for (n, by) in spaces {
        object_spaces.insert(&format!("row.{n}"), by);
    }
    object_spaces.update(&records.object_spaces);
    let (matched_groups, placed_channels) =
        sorted_records(records.matched_groups, records.placed_channels);
    Ok(Placement {
        rows: native,
        shapes,
        ring_shapes,
        fingers,
        dummies: gathered(&dummies),
        pins: records.pins,
        objects: records.objects,
        description,
        object_layers: records.object_layers,
        anchors: records.anchors,
        owners: records.owners,
        reaches,
        stated,
        stated_words,
        strips,
        plates,
        diodes,
        object_spaces,
        object_net_spaces: records.object_net_spaces,
        object_crosses: records.object_crosses,
        object_cells: records.object_cells,
        no_layers: records.no_layers,
        matched_groups,
        placed_channels,
        frames: Vec::new(),
        frame_gaps: Vec::new(),
        align: None,
        rings,
        least: least.into_iter().rev().collect(),
        edges,
        stepped,
        beyond,
        marker_bounds,
        device_class: stored_class,
        viewed,
        sized,
        units,
        finger_units,
        head_cuts,
        cell_shapes,
    })
}

/// The pins of `terminals`, a transistor row's named `name`, as the rows
/// name them: each `<name>.<net>.<side>.<i>`, `i` its place among them all
/// from 0, sorted by side, net and its strap's centre across, so that a
/// head's pin is "pair.inp.gate.0", and a row's gate terminals of a net
/// stand left to right.
fn pin_names<'t>(name: &str, terminals: &'t [mos::Terminal]) -> Vec<(String, &'t mos::Terminal)> {
    let mut sorted: Vec<&mos::Terminal> = terminals.iter().collect();
    sorted.sort_by(|a, b| (a.side, &a.net, a.strap.cx()).cmp(&(b.side, &b.net, b.strap.cx())));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, t)| (format!("{name}.{}.{}.{i}", t.net, t.side), t))
        .collect()
}

/// Of each of `upright`'s rows, `rows` in turn (each a transistor row's
/// plan or a tap row's) and named as `names` gives, the heads that
/// `single_at` names by their pins ([`pin_names`]), which the row draws with
/// one cut: each by its gate net and its place among the row's gate
/// terminals of that net, left to right (`building::build_mos_with`); none
/// of a tap row. A mirrored row's named head whose image across its axis,
/// the gate terminal at the mirrored place, is neither named nor on a net
/// of `single`, is refused at the row's declaration, as the halves of a
/// mirrored row are drawn alike: each problem in `refused`'s words.
fn named_heads(
    upright: &[mos::Row],
    rows: &[planning::Row],
    names: &[String],
    single_at: &[String],
    single: &[String],
    refused: impl Fn(usize, String) -> Failure,
) -> Placing<Vec<Vec<(String, usize)>>> {
    let mut found = Vec::with_capacity(upright.len());
    for (k, (row, plan)) in upright.iter().zip(rows).enumerate() {
        let planning::Row::Mos(plan) = plan else {
            found.push(Vec::new());
            continue;
        };
        let pins: Vec<(String, &mos::Terminal)> = pin_names(&names[k], &row.terminals)
            .into_iter()
            .filter(|(_, t)| t.side == "gate")
            .collect();
        let named = |pin: &str| single_at.iter().any(|n| n == pin);
        let mut heads = Vec::new();
        for (pin, terminal) in pins.iter().filter(|(pin, _)| named(pin)) {
            if plan.symmetric
                && let Some((image, held)) = pins.iter().find(|(_, t)| {
                    (t.strap.x0, t.strap.x1) == (-terminal.strap.x1, -terminal.strap.x0)
                })
                && !named(image)
                && !single.contains(&held.net)
            {
                return Err(refused(
                    k,
                    format!(
                        "the layout's single cuts name its head {pin} but not that head's \
                         image across the row's axis, {image}: name it too, as a mirrored \
                         row's halves are drawn alike"
                    ),
                ));
            }
            let place = (pins.iter())
                .filter(|(_, t)| t.net == terminal.net)
                .position(|(p, _)| p == pin)
                .expect("a pin of its own net");
            heads.push((terminal.net.clone(), place));
        }
        found.push(heads);
    }
    Ok(found)
}
/// instance is one cell, placed once, as a device is drawn once.
fn placed_once(rows: &[Native], what: &str) -> Placing<()> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut twice: BTreeSet<String> = BTreeSet::new();
    for row in rows {
        let Native::Instances(declared) = row else {
            continue;
        };
        let names: BTreeSet<String> = declared.names().into_iter().collect();
        for name in names {
            if !seen.insert(name.clone()) {
                twice.insert(name);
            }
        }
    }
    if twice.is_empty() {
        return Ok(());
    }
    let twice: Vec<String> = twice.into_iter().collect();
    refused(format!(
        "{what} places {} in two rows of cells; an instance is placed once",
        twice.join(", ")
    ))
}

/// Refuse a passive row or a row of cells of `rows` that stands between a
/// guard ring's two tap rows, as the rows are declared, after its source
/// and its code: a ring surrounds rows of transistors and taps alone
/// (decisions/rows.md, under "What a ring surrounds"), and an outer ring
/// around a ring surrounds that ring alone, so that one between the outer
/// ring's tap and the inner's stands in the outer ring. The rows' checks
/// (`checking::native_problems`) see the rows of transistors and taps
/// alone, in which such a row stands nowhere.
fn ringless(rows: &[Native]) -> Placing<()> {
    // Each ring by its name, and the first and the last of its tap rows.
    let mut spans: Vec<(&str, usize, usize)> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        if let Native::Cell(CellRow::Taps(t)) = row
            && !t.ring.is_empty()
        {
            match spans.iter_mut().find(|(n, _, _)| *n == t.ring) {
                Some(span) => span.2 = k,
                None => spans.push((&t.ring, k, k)),
            }
        }
    }
    for (k, row) in rows.iter().enumerate() {
        if !row.drawn_whole() {
            continue;
        }
        if let Some((ring, _, _)) = spans
            .iter()
            .find(|(_, top, bottom)| *top < k && k < *bottom)
        {
            return refused(located(
                &row.source().map(str::to_string),
                &format!(
                    "{}: it stands in ring {}, between its tap rows, and a ring surrounds rows \
                     of transistors and taps alone: put it outside the ring",
                    row.code(),
                    quoted(ring)
                ),
            ));
        }
    }
    Ok(())
}

/// Refuse a meet whose rows, `rows`' (top to bottom), aren't neighbours,
/// or stand across a gap that the layout doesn't pin (`stated`, top to
/// bottom, as `words` write them), which a lowering may widen: a meet's
/// pins join by touching.
fn neighbours(rows: &[Native], meets: &[Meet], stated: &[Gap], words: &[String]) -> Placing<()> {
    for meet in meets {
        let at = |name: &str| {
            rows.iter()
                .position(|r| r.name() == name)
                .expect("a meet's row of cells")
        };
        let (a, b) = (at(&meet.a.row), at(&meet.b.row));
        let code = located(&meet.source, &meet_repr(meet));
        if a.abs_diff(b) != 1 {
            return refused(format!(
                "{code}: rows {} and {} aren't neighbours, so their pins can't touch: a meet \
                 joins the pins of two neighbouring rows",
                meet.a.row, meet.b.row
            ));
        }
        let k = a.min(b);
        if !matches!(stated[k], Gap::Pinned(_)) {
            return refused(format!(
                "{code}: the gap between rows {} and {} is {}, which a lowering may widen: a \
                 meet's pins join by touching, so pin that gap at 0",
                rows[k].name(),
                rows[k + 1].name(),
                words[k]
            ));
        }
    }
    Ok(())
}

/// Of each of `instance_rows`, the pins of it that each of `meets` joins,
/// by the meet's index: its `a` pins or its `b` pins of `pairs`.
fn met_pins(
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
) -> Vec<Vec<(usize, Vec<cells::PinAt>)>> {
    let mut found: Vec<Vec<(usize, Vec<cells::PinAt>)>> = vec![Vec::new(); instance_rows.len()];
    for (m, (meet, at)) in meets.iter().zip(pairs).enumerate() {
        for (pins, a) in [(&meet.a, true), (&meet.b, false)] {
            let k = instance_rows
                .iter()
                .position(|r| r.name == pins.row)
                .expect("a meet's row of cells");
            let these = at.iter().map(|p| if a { p.0 } else { p.1 }).collect();
            found[k].push((m, these));
        }
    }
    found
}

/// Refuse a meet whose pairs of pins, `pairs`', don't touch once the rows
/// stand at `offsets` (bottom up), or whose net's metal within its pins
/// (`met_pins`, by row of `instance_rows`, `rows`' rows of cells as placed
/// across), merged on each layer alone, doesn't join on the layer where
/// the rows meet, or leaves a gap under the layer's space between the two
/// rows' metal, a notch, corner to corner too ([`cells::unjoined`]): the
/// stacking keeps no space within the metal that a meet joins. Metal
/// outside the pins keeps its space from the other row as any other does,
/// and metal of two layers none.
#[allow(clippy::too_many_arguments)]
fn touching(
    given: &Given<'_>,
    rows: &[Native],
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
    met_pins: &[Vec<(usize, Vec<cells::PinAt>)>],
    offsets: &[i64],
) -> Placing<()> {
    // A row of cells as placed, its cells where they stand, and its index
    // among `instance_rows`.
    let standing = |name: &str| -> (cells::Drawn, usize) {
        let k = rows
            .iter()
            .position(|r| r.name() == name)
            .expect("a meet's row of cells");
        let at = instance_rows
            .iter()
            .position(|r| r.name == name)
            .expect("a row of cells");
        let drawn = instance_rows[at]
            .drawn
            .moved(0, offsets[rows.len() - 1 - k]);
        (drawn, at)
    };
    for (m, (meet, found)) in meets.iter().zip(pairs).enumerate() {
        let code = located(&meet.source, &meet_repr(meet));
        let row_pos = |name: &str| {
            rows.iter()
                .position(|r| r.name() == name)
                .expect("a meet's row of cells")
        };
        let a_is_upper = row_pos(&meet.a.row) < row_pos(&meet.b.row);
        let ((a, ka), (b, kb)) = (standing(&meet.a.row), standing(&meet.b.row));
        for (x, y) in found {
            let (pa, pb) = (a.pin(*x), b.pin(*y));
            if pa.checked_site || pb.checked_site {
                let (upper_drawn, upper_at, lower_drawn, lower_at) = if a_is_upper {
                    (&a, *x, &b, *y)
                } else {
                    (&b, *y, &a, *x)
                };
                let (up, lo) = (upper_drawn.pin(upper_at), lower_drawn.pin(lower_at));
                let up_rect = if up.checked_site {
                    up.site_designated_rect.unwrap_or(up.shape.rect)
                } else {
                    up.shape.rect
                };
                let lo_rect = if lo.checked_site {
                    lo.site_designated_rect.unwrap_or(lo.shape.rect)
                } else {
                    lo.shape.rect
                };
                let occ = |d: &cells::Drawn, at: cells::PinAt| {
                    let c = &d.cells[at.cell];
                    let p = &c.pins[at.pin];
                    if p.site_key.is_empty() {
                        format!("{}.{}", c.instance, p.port)
                    } else {
                        format!("{}.{} (site {:?})", c.instance, p.port, p.site_key)
                    }
                };
                let up_occ = occ(upper_drawn, upper_at);
                let lo_occ = occ(lower_drawn, lower_at);
                let min_width = given.tech.layer(&up.shape.layer)?.min_width_nm;
                if up.shape.layer != lo.shape.layer {
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) are on \
                         different layers (measured shared width: 0 nm)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                    ));
                }
                if up_rect.y0 != lo_rect.y1 {
                    let gap = i128::from(up_rect.y0) - i128::from(lo_rect.y1);
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) do not meet at \
                         zero gap (vertical offset {gap} nm, measured shared width: 0 nm, requires \
                         at least {min_width} nm)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                    ));
                }
                let overlap = (i128::from(up_rect.x1.min(lo_rect.x1))
                    - i128::from(up_rect.x0.max(lo_rect.x0)))
                .max(0);
                if overlap < i128::from(min_width) {
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) share only \
                         {overlap} nm on the seam, under {}'s minimum width of {min_width} nm \
                         (extra net metal cannot substitute for offered-end overlap)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                        up.shape.layer,
                    ));
                }
                continue;
            }
            let (p, q) = (pa.shape.rect, pb.shape.rect);
            if p.touches(&q) {
                continue;
            }
            let (above, below) = if a.bbox()?.y0 >= b.bbox()?.y1 {
                (a.bbox()?, b.bbox()?)
            } else {
                (b.bbox()?, a.bbox()?)
            };
            let apart = above.y0 - below.y1;
            let why = if apart > 0 {
                format!(
                    "rows {} and {} stand {apart} nm apart, as the gap stated between them or \
                     the rules between their other shapes ask",
                    meet.a.row, meet.b.row
                )
            } else {
                "a pin doesn't reach the edge of its cell that faces the other row".to_string()
            };
            return refused(format!(
                "{code}: {}'s pin of {} and {}'s of {} don't touch: {why}",
                a.cells[x.cell].instance, meet.a.net, b.cells[y.cell].instance, meet.b.net
            ));
        }
        let this = |pins: &[(usize, Vec<cells::PinAt>)]| -> Vec<(usize, Vec<cells::PinAt>)> {
            pins.iter().filter(|(n, _)| *n == m).cloned().collect()
        };
        // Each part keeps at least the space that the seam's table asks
        // between two shapes of its layer, as the stacking keeps the rest
        // of the two rows' shapes (`seams::clearance_above`).
        let (shapes_a, shapes_b) = (a.shapes(), b.shapes());
        let present: BTreeSet<&str> = shapes_a
            .iter()
            .chain(&shapes_b)
            .map(|s| s.layer.as_str())
            .collect();
        let seamed = |parts: Vec<cells::Part>| -> Result<Vec<cells::Part>> {
            parts
                .into_iter()
                .map(|p| {
                    let layer = p.shape.layer.as_str();
                    let space = seams::space(given.tech, given.least, layer, layer, &present)?;
                    Ok(cells::Part {
                        space: p.space.max(space),
                        ..p
                    })
                })
                .collect()
        };
        let ours = seamed(a.parts(given.tech, given.least, &this(&met_pins[ka]))?)?;
        let theirs = seamed(b.parts(given.tech, given.least, &this(&met_pins[kb]))?)?;
        // Every layer of the meet's pins, backed by metal or not.
        let layers: BTreeSet<String> = found
            .iter()
            .flat_map(|(x, y)| [a.pin(*x).shape.layer.clone(), b.pin(*y).shape.layer.clone()])
            .collect();
        let Some((layer, seam)) = cells::unjoined(given.tech, &ours, &theirs, &layers) else {
            // What the meet joins, the metal of its pins, asks no more than
            // its cells drew for; a piece that another meet of the rows
            // joins is that meet's.
            let shapes: Vec<&[Shape]> = a
                .cells
                .iter()
                .chain(&b.cells)
                .map(|c| c.shapes.as_slice())
                .collect();
            let pin_shapes: Vec<Shape> = found
                .iter()
                .flat_map(|(x, y)| {
                    let pa = a.pin(*x);
                    let pb = b.pin(*y);
                    let mut sa = pa.shape.clone();
                    if pa.checked_site
                        && let Some(dr) = pa.site_designated_rect
                    {
                        sa.rect = dr;
                    }
                    let mut sb = pb.shape.clone();
                    if pb.checked_site
                        && let Some(dr) = pb.site_designated_rect
                    {
                        sb.rect = dr;
                    }
                    [sa, sb]
                })
                .collect();
            let pins: Vec<(&str, Rect)> = pin_shapes
                .iter()
                .map(|s| (s.layer.as_str(), s.rect))
                .collect();
            let ours = stacking::joined_pieces(given.tech, given.least, &shapes)?
                .into_iter()
                .find(|j| j.holds_any(&pins));
            if let Some(found) = ours {
                let name = |k: usize| match a.cells.get(k) {
                    Some(c) => c.instance.clone(),
                    None => b.cells[k - a.cells.len()].instance.clone(),
                };
                return refused(format!(
                    "{code}: where rows {} and {} meet, {}",
                    meet.a.row,
                    meet.b.row,
                    joined_words(&found, &name)
                ));
            }
            continue;
        };
        let opening = format!(
            "{code}: the metal of {} on {layer} at the pins of rows {} and {} doesn't join \
             where they meet",
            meet.a.net, meet.a.row, meet.b.row
        );
        let (ra, rb) = (&meet.a.row, &meet.b.row);
        return refused(match seam {
            cells::Seam::Gap {
                first,
                second,
                squared,
                space,
            } => {
                let how = if squared == 0 {
                    "meet at a corner alone".to_string()
                } else {
                    format!(
                        "stand {} nm apart, under {layer}'s space of {space} nm",
                        (squared as f64).sqrt().round()
                    )
                };
                format!("{opening}: {ra}'s at {first} and {rb}'s at {second} {how}")
            }
            cells::Seam::Neck { from, to, width } => format!(
                "{opening}: {ra}'s and {rb}'s meet only from ({}, {}) to ({}, {}), {} nm, \
                 under {layer}'s least width of {width} nm, a neck of the joined metal",
                from.0,
                from.1,
                to.0,
                to.1,
                (to.0 - from.0) + (to.1 - from.1)
            ),
            _ => {
                let drawn = |parts: &[cells::Part]| parts.iter().any(|p| p.shape.layer == layer);
                match (drawn(&ours), drawn(&theirs)) {
                    (false, false) => format!(
                        "{opening}: neither row's cells draw metal of it at the pins there, \
                         and pins join only by their metal"
                    ),
                    (false, true) => {
                        format!("{opening}: {ra}'s cells draw no metal of it at the pins there")
                    }
                    (true, false) => {
                        format!("{opening}: {rb}'s cells draw no metal of it at the pins there")
                    }
                    (true, true) => format!("{opening}: none of {ra}'s there touches {rb}'s"),
                }
            }
        });
    }
    Ok(())
}

/// The words that refuse metal joined across seams that stand closed,
/// `found` (`stacking::joined_more`), of the cells that `name` names by
/// their indices.
fn joined_words(found: &stacking::Joined, name: &dyn Fn(usize) -> String) -> String {
    let list = |cells: &[usize]| -> String {
        let names: Vec<String> = cells.iter().map(|&k| name(k)).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    };
    format!(
        "the metal of {} on {} joins into {}, which the pieces of {} alone aren't: each cell \
         keeps from its other metal only what its own pieces ask, and its margins by its own \
         shapes",
        list(&found.cells),
        found.layer,
        found.what,
        list(&found.short)
    )
}

/// Refuse a placement where metal that joins across the seams that stand
/// closed between its rows of cells' cells, abutting or met, as the rows
/// stand at `offsets` (bottom up), asks more than a piece of one of its
/// cells' within it (`stacking::joined_pieces`): a backstop over the final
/// geometry, every row of cells' cells together, so that no join that a
/// path of the placement missed stands, as three rows that two meets join,
/// each two of whose plates join narrow and all three wide. A meet's join,
/// which its author asks for, is refused at the first meet whose pins'
/// metal, `pairs`' pins where the rows stand, is of the piece; an
/// abutment's, which the rows' placement falls back from wherever its
/// gates find one, at the row of its first cell.
fn joined(
    given: &Given<'_>,
    rows: &[Native],
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
    offsets: &[i64],
) -> Placing<()> {
    // Each row of cells where it stands, by its name.
    let mut standing: BTreeMap<&str, cells::Drawn> = BTreeMap::new();
    for r in instance_rows {
        let k = rows
            .iter()
            .position(|x| x.name() == r.name)
            .expect("a row of cells");
        standing.insert(&r.name, r.drawn.moved(0, offsets[rows.len() - 1 - k]));
    }
    // Each cell where it stands, its row's index among `instance_rows` and
    // its instance.
    let mut names: Vec<(usize, String)> = Vec::new();
    let mut shapes: Vec<&[Shape]> = Vec::new();
    for (at, r) in instance_rows.iter().enumerate() {
        for c in &standing[r.name.as_str()].cells {
            names.push((at, c.instance.clone()));
            shapes.push(&c.shapes);
        }
    }
    let Some(found) = stacking::joined_more(given.tech, given.least, &shapes)? else {
        return Ok(());
    };
    let name = |k: usize| names[k].1.clone();
    let words = joined_words(&found, &name);
    for (meet, at) in meets.iter().zip(pairs) {
        let (a, b) = (
            &standing[meet.a.row.as_str()],
            &standing[meet.b.row.as_str()],
        );
        let pins: Vec<(&str, Rect)> = at
            .iter()
            .flat_map(|(x, y)| [&a.pin(*x).shape, &b.pin(*y).shape])
            .map(|s| (s.layer.as_str(), s.rect))
            .collect();
        if found.holds_any(&pins) {
            let code = located(&meet.source, &meet_repr(meet));
            return refused(format!(
                "{code}: where rows {} and {} meet, {words}",
                meet.a.row, meet.b.row
            ));
        }
    }
    let row = instance_rows[names[found.cells[0]].0].declared;
    let code = located(&row.source, &instances_repr(row));
    let cells: Vec<String> = found.cells.iter().map(|&k| name(k)).collect();
    refused(format!(
        "{code}: {} abut where their merged metal needs more space: {words}",
        cells.join(", ")
    ))
}

/// Format a `FillGroup`'s statement header (`exclude_fill(...)`) using the row
/// names that authored it (falling back to raw members if none matched), after
/// its source where it has one.
fn fill_group_code(group: &FillGroup, statement_rows: &[&str]) -> String {
    let names: Vec<String> = if !statement_rows.is_empty() {
        statement_rows.iter().map(|r| format!("\"{r}\"")).collect()
    } else {
        (group.instances.iter())
            .chain(&group.rows)
            .map(|m| format!("\"{m}\""))
            .collect()
    };
    located(
        &group.source,
        &format!("exclude_fill({})", names.join(", ")),
    )
}

/// Refuse an `exclude_fill` group whose merged fill exclusion already exceeds
/// the PDK's area limit (`LayoutRules.fill_exclusion_limit`) as placed, before
/// lowering runs.
///
/// Checks only subsets whose merged area is a sound lower bound on what
/// `finish` (`fill_exclusion::oversized`) will measure:
/// - for a blocks-only group, each maximal contiguous run of non-transistor
///   rows joined only by pinned gaps (`Gap::Pinned`) keeps fixed relative cell
///   positions through lowering, so any bridge cluster formed by
///   `placed::cell_rules::bridges` within such a run, unioned with connected
///   `fill_exclusion` shapes in the run, can only stay the same or grow;
/// - for a group naming any passive row (or legacy passive device), `finish`
///   draws one bounding box over its named passive rows' drawn bounds and
///   named blocks' stated areas; within each maximal contiguous run of
///   non-transistor rows whose consecutive gaps are either pinned or outside
///   every `beyond` bound (which lowering may not shrink via gap trading,
///   `row_gaps::floor`), that run's contributor bounding box (unioned with
///   connected `fill_exclusion` shapes of its contributing cells) can only
///   stay the same or grow.
///
/// Cross-row merges across free gaps, spans across tradable `beyond` or
/// transistor-intervening gaps, gaps widened by lowering, and ungrouped shapes
/// are left to `finish` as the complete backstop.
fn check_fill_exclusion_limit(
    given: &Given<'_>,
    rows: &[Native],
    stated: &[Gap],
    beyond: &[Apart],
    placed: &[Stacked],
    offsets: &[i64],
    instance_rows: &[Named<'_>],
) -> Placing<()> {
    let rules = &given.tech.pdk().layout;
    let exclusion = rules.fill_exclusion.as_str();
    let Some(limit) = rules.fill_exclusion_limit.as_option() else {
        return Ok(());
    };
    if exclusion.is_empty() || given.fill_groups.is_empty() {
        return Ok(());
    }
    let most = i128::from(limit.area_nm2);
    let allowed = um2(most);
    let rule = limit.rule.as_str();
    let stated_layer = rules.stated_fill_exclusions.first().map(String::as_str);

    struct CellFill {
        instance: String,
        stated: Vec<Rect>,
        ndmy: Vec<Rect>,
    }

    enum RowPlaced {
        Cells {
            name: String,
            cells: Vec<CellFill>,
        },
        Passive {
            name: String,
            passives: Vec<String>,
            bound: Option<Rect>,
            ndmy: Vec<Rect>,
        },
        Transistor,
        Other,
    }

    let n = rows.len();
    let row_placed: Vec<RowPlaced> = (0..n)
        .map(|k| {
            let bottom_up = n - 1 - k;
            match &rows[k] {
                Native::Instances(_) => {
                    let name = rows[k].name();
                    let dy = offsets[bottom_up];
                    let drawn = &instance_rows
                        .iter()
                        .find(|r| r.name == name)
                        .expect("a row of cells as placed")
                        .drawn;
                    let cells = drawn
                        .cells
                        .iter()
                        .map(|cell| {
                            let mut stated = Vec::new();
                            let mut ndmy = Vec::new();
                            for shape in &cell.shapes {
                                if stated_layer == Some(shape.layer.as_str()) {
                                    stated.push(shape.rect.moved(0, dy));
                                }
                                if shape.layer == exclusion {
                                    ndmy.push(shape.rect.moved(0, dy));
                                }
                            }
                            CellFill {
                                instance: cell.instance.clone(),
                                stated,
                                ndmy,
                            }
                        })
                        .collect();
                    RowPlaced::Cells { name, cells }
                }
                Native::Cell(CellRow::Transistors(_)) => RowPlaced::Transistor,
                _ => match &placed[bottom_up] {
                    Stacked::Drawing(d) => RowPlaced::Passive {
                        name: rows[k].name(),
                        passives: rows[k].passives().unwrap_or_default(),
                        bound: Rect::bounding(d.shapes.iter().map(|s| s.rect)),
                        ndmy: d
                            .shapes
                            .iter()
                            .filter(|s| s.layer == exclusion)
                            .map(|s| s.rect)
                            .collect(),
                    },
                    Stacked::Row(_) | Stacked::Cells(_) => RowPlaced::Other,
                },
            }
        })
        .collect();

    // Gaps (top-to-bottom, index `k` between `rows[k]` and `rows[k + 1]`)
    // spanned by a `beyond` bound: a free gap here can shrink in lowering as
    // another gap in the same bound widens (`lowered_rows::floors`).
    let mut bounded = vec![false; n.saturating_sub(1)];
    for apart in beyond {
        if let (Some(u), Some(l)) = (
            rows.iter().position(|r| r.name() == apart.upper),
            rows.iter().position(|r| r.name() == apart.lower),
        ) {
            for flag in &mut bounded[u.min(l)..u.max(l)] {
                *flag = true;
            }
        }
    }

    let is_transistor = |k: usize| matches!(row_placed[k], RowPlaced::Transistor);
    let runs = |gap_allows: &dyn Fn(usize) -> bool| -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut start: Option<usize> = None;
        for k in 0..n {
            if is_transistor(k) {
                if let Some(lo) = start.take() {
                    found.push((lo, k - 1));
                }
                continue;
            }
            if let Some(lo) = start {
                if !gap_allows(k - 1) {
                    found.push((lo, k - 1));
                    start = Some(k);
                }
            } else {
                start = Some(k);
            }
        }
        if let Some(lo) = start {
            found.push((lo, n - 1));
        }
        found
    };
    let pinned_runs = runs(&|gap| matches!(stated[gap], Gap::Pinned(_)));
    let non_shrinking_runs = runs(&|gap| matches!(stated[gap], Gap::Pinned(_)) || !bounded[gap]);

    let refuse_piece = |group: &FillGroup,
                        statement_rows: &[&str],
                        piece_rows: &[&str],
                        piece_cells: &[&str],
                        is_passive_or_mixed: bool,
                        piece: &[Rect],
                        total: Option<i128>| {
        let bbox = Rect::bounding(piece.iter().copied()).expect("a piece has a shape");
        let code = fill_group_code(group, statement_rows);
        let subset_rows = if statement_rows.len() > 1
            && !piece_rows.is_empty()
            && piece_rows.len() < statement_rows.len()
        {
            Some(if piece_rows.len() == 1 {
                format!("row {}", piece_rows[0])
            } else {
                format!("rows {}", piece_rows.join(", "))
            })
        } else {
            None
        };
        let cells_label = (!piece_cells.is_empty()).then(|| {
            if piece_cells.len() == 1 {
                format!("cell {}", piece_cells[0])
            } else {
                format!("cells {}", piece_cells.join(", "))
            }
        });
        let detail = match (subset_rows, cells_label) {
            (Some(rows_label), Some(cells_label)) => format!(" ({rows_label}: {cells_label})"),
            (Some(rows_label), None) => format!(" ({rows_label})"),
            (None, Some(cells_label)) => format!(" ({cells_label})"),
            (None, None) => String::new(),
        };
        let offending_rows = if piece_rows.is_empty() {
            statement_rows.len()
        } else {
            piece_rows.len()
        };
        let remedy = if offending_rows > 1 {
            "split the exclusion across smaller groups of rows or leave rows ungrouped"
        } else if is_passive_or_mixed && piece_cells.is_empty() {
            "leave the row ungrouped or split it into smaller rows"
        } else {
            "leave the row ungrouped or split its cells across separate rows"
        };
        let total_words = total.map_or_else(|| "an area past 128 bits of nm^2".to_string(), um2);
        refused(format!(
            "{code}{detail}: {exclusion} at {bbox}, one merged fill exclusion as placed, is \
             {total_words}, past the {allowed} that {rule} allows: {remedy}",
        ))
    };

    for (group_idx, group) in given.fill_groups.iter().enumerate() {
        if group.instances.is_empty() && group.rows.is_empty() {
            continue;
        }
        let mut statement_rows: Vec<&str> = Vec::new();
        let mut is_passive_or_mixed = !group.rows.is_empty();
        for rp in &row_placed {
            match rp {
                RowPlaced::Cells { name, cells } => {
                    if cells.iter().any(|c| group.instances.contains(&c.instance))
                        && !statement_rows.contains(&name.as_str())
                    {
                        statement_rows.push(name.as_str());
                    }
                }
                RowPlaced::Passive { name, passives, .. } => {
                    let matched_passive = passives.iter().any(|d| group.instances.contains(d));
                    if matched_passive {
                        is_passive_or_mixed = true;
                    }
                    if (group.rows.contains(name) || matched_passive)
                        && !statement_rows.contains(&name.as_str())
                    {
                        statement_rows.push(name.as_str());
                    }
                }
                RowPlaced::Transistor | RowPlaced::Other => {}
            }
        }
        if !is_passive_or_mixed {
            if stated_layer.is_none() {
                continue;
            }
            for &(lo, hi) in &pinned_runs {
                let mut run_areas: Vec<(usize, Rect)> = Vec::new();
                let mut cell_areas: Vec<(&str, &str, Rect)> = Vec::new();
                for rp in &row_placed[lo..=hi] {
                    if let RowPlaced::Cells { name, cells } = rp {
                        for cell in cells {
                            if !group.instances.contains(&cell.instance) {
                                continue;
                            }
                            for &rect in &cell.stated {
                                run_areas.push((group_idx, rect));
                                cell_areas.push((name.as_str(), cell.instance.as_str(), rect));
                            }
                        }
                    }
                }
                if run_areas.len() < 2 {
                    continue;
                }
                let run_bridges: Vec<Rect> = placed::cell_rules::bridges(given.tech, &run_areas)
                    .into_iter()
                    .map(|(_, rect)| rect)
                    .collect();
                if run_bridges.is_empty() {
                    continue;
                }
                let bridge_count = run_bridges.len();
                let mut all_rects = run_bridges;
                for rp in &row_placed[lo..=hi] {
                    match rp {
                        RowPlaced::Cells { cells, .. } => {
                            for cell in cells {
                                all_rects.extend_from_slice(&cell.ndmy);
                            }
                        }
                        RowPlaced::Passive { ndmy, .. } => all_rects.extend_from_slice(ndmy),
                        RowPlaced::Transistor | RowPlaced::Other => {}
                    }
                }
                let roots = placed::cell_rules::pieces(&all_rects);
                let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
                for (i, &root) in roots.iter().enumerate() {
                    by_root.entry(root).or_default().push(i);
                }
                let mut components: Vec<Vec<usize>> = by_root.into_values().collect();
                components.sort_by_key(|c| c[0]);
                for indices in components {
                    if indices[0] >= bridge_count {
                        continue;
                    }
                    let piece: Vec<Rect> = indices.iter().map(|&i| all_rects[i]).collect();
                    let total = geometry::union_area(&piece);
                    if !total.is_some_and(|a| a <= most) {
                        let mut piece_rows: Vec<&str> = Vec::new();
                        let mut piece_cells: Vec<&str> = Vec::new();
                        for &(row_name, inst_name, rect) in &cell_areas {
                            if piece.iter().any(|p| p.meets(&rect)) {
                                if !piece_rows.contains(&row_name) {
                                    piece_rows.push(row_name);
                                }
                                if !piece_cells.contains(&inst_name) {
                                    piece_cells.push(inst_name);
                                }
                            }
                        }
                        return refuse_piece(
                            group,
                            &statement_rows,
                            &piece_rows,
                            &piece_cells,
                            false,
                            &piece,
                            total,
                        );
                    }
                }
            }
        } else {
            for &(lo, hi) in &non_shrinking_runs {
                let mut contributors: Vec<Rect> = Vec::new();
                let mut cell_ndmy: Vec<Rect> = Vec::new();
                let mut piece_rows: Vec<&str> = Vec::new();
                let mut piece_cells: Vec<&str> = Vec::new();
                for rp in &row_placed[lo..=hi] {
                    match rp {
                        RowPlaced::Passive {
                            name,
                            passives,
                            bound,
                            ..
                        } => {
                            if (group.rows.contains(name)
                                || passives.iter().any(|d| group.instances.contains(d)))
                                && let Some(bound) = bound
                            {
                                contributors.push(*bound);
                                if !piece_rows.contains(&name.as_str()) {
                                    piece_rows.push(name.as_str());
                                }
                            }
                        }
                        RowPlaced::Cells { name, cells } => {
                            if stated_layer.is_none() {
                                continue;
                            }
                            for cell in cells {
                                if !group.instances.contains(&cell.instance)
                                    || cell.stated.is_empty()
                                {
                                    continue;
                                }
                                contributors.extend_from_slice(&cell.stated);
                                if !piece_rows.contains(&name.as_str()) {
                                    piece_rows.push(name.as_str());
                                }
                                if !piece_cells.contains(&cell.instance.as_str()) {
                                    piece_cells.push(cell.instance.as_str());
                                }
                                cell_ndmy.extend_from_slice(&cell.ndmy);
                            }
                        }
                        RowPlaced::Transistor | RowPlaced::Other => {}
                    }
                }
                let Some(area) = Rect::bounding(contributors) else {
                    continue;
                };
                let mut all_rects = Vec::with_capacity(1 + cell_ndmy.len());
                all_rects.push(area);
                all_rects.extend(cell_ndmy);
                let roots = placed::cell_rules::pieces(&all_rects);
                let root = roots[0];
                let piece: Vec<Rect> = all_rects
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| roots[*i] == root)
                    .map(|(_, &r)| r)
                    .collect();
                let total = geometry::union_area(&piece);
                if !total.is_some_and(|a| a <= most) {
                    return refuse_piece(
                        group,
                        &statement_rows,
                        &piece_rows,
                        &piece_cells,
                        true,
                        &piece,
                        total,
                    );
                }
            }
        }
    }
    Ok(())
}

/// The nets of a row of cells' instances' connections, sorted.
fn instance_nets(given: &Given<'_>, declared: &Instances) -> BTreeSet<String> {
    declared
        .names()
        .iter()
        .filter_map(|n| given.children.instances.get(n))
        .flat_map(|i| i.connections.iter().map(|c| c.net.clone()))
        .collect()
}

/// Python's own error of the planning's, or its `RowsError`.
fn planning_failure(error: planning::Error) -> Failure {
    match error {
        planning::Error::Rows(words) => Failure::Error(Error::Rows(words)),
        planning::Error::Key(key) => Failure::Error(Error::Devices(devices::Error::Key(key))),
        planning::Error::Index(words) => {
            Failure::Error(Error::Devices(devices::Error::Index(words)))
        }
        planning::Error::Value(words) => Failure::Error(Error::value(words)),
        planning::Error::StopIteration => Failure::Raised("StopIteration", String::new()),
        planning::Error::Unshared { index, facing } => Failure::Raised(
            "RuntimeError",
            format!("unshared at {index}, facing {facing:?}"),
        ),
    }
}

/// Frames placed side by side, left to right (native.py's
/// `place_frames`): each frame's rows as [`place`] places one frame's,
/// about an axis of its own, aligned at their top rows' tops, their bottom
/// rows' bottoms, or the middles of the rails of the rows that `align`
/// names; each as near the frames before it as the rules between their
/// shapes allow, but at least the gap stated from the one before. Placed
/// again, `at` are each frame's gaps between its rows, and `apart` the gaps
/// between the frames. A frame of `frames` that is None is an item given
/// among them that is no frame. A frame's rows of cells stand among its
/// rows as in one frame's, their cells' shapes among those that keep the
/// frames apart; each meet of `meets` and each line-up of `line_ups` is the
/// frame's whose two rows it names, and one that names rows of two frames
/// is refused.
#[allow(clippy::too_many_arguments)]
pub fn place_frames(
    given: &Given<'_>,
    frames: &[Option<Frame>],
    gaps: &[StatedGap],
    align: &Value,
    rail_widths: &[(String, Value)],
    at: Option<&[Vec<i64>]>,
    apart: Option<&[i64]>,
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<Placement> {
    place_frames_linked(
        given,
        frames,
        gaps,
        align,
        &[],
        rail_widths,
        at,
        apart,
        meets,
        line_ups,
    )
}

/// Like [`place_frames`], with an optional tree of per-frame vertical
/// alignment links (`Declarations.align_links`) in place of `align`.
#[allow(clippy::too_many_arguments)]
pub fn place_frames_linked(
    given: &Given<'_>,
    frames: &[Option<Frame>],
    gaps: &[StatedGap],
    align: &Value,
    align_links: &[DeclaredAlignLink],
    rail_widths: &[(String, Value)],
    at: Option<&[Vec<i64>]>,
    apart: Option<&[i64]>,
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<Placement> {
    owned(frames_placed(
        given,
        frames,
        gaps,
        align,
        align_links,
        rail_widths,
        at,
        apart,
        meets,
        line_ups,
    ))
}

/// Validate and place frames side by side (native.py's `_place_frames`),
/// refusing a meet that joins rows of two frames, and a line-up that names
/// them.
#[allow(clippy::too_many_arguments)]
fn frames_placed(
    given: &Given<'_>,
    frames: &[Option<Frame>],
    gaps: &[StatedGap],
    align: &Value,
    align_links: &[DeclaredAlignLink],
    rail_widths: &[(String, Value)],
    at: Option<&[Vec<i64>]>,
    apart: Option<&[i64]>,
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<Placement> {
    let tech = given.tech;
    let Some(frames) = frames.iter().cloned().collect::<Option<Vec<Frame>>>() else {
        return refused("place_frames accepts only frame(...) declarations");
    };
    if frames.len() < 2 {
        return refused(
            "place_frames places two frames or more side by side; one frame's rows are \
             place_rows's",
        );
    }
    let names: Vec<&str> = frames.iter().map(|f| f.name.as_str()).collect();
    let twice: BTreeSet<&str> = names
        .iter()
        .copied()
        .filter(|n| names.iter().filter(|m| *m == n).count() > 1)
        .collect();
    if let Some(first) = twice.iter().next() {
        return refused(format!("place_frames repeats frame name {}", quoted(first)));
    }
    // Each meet joins two rows of one frame, edge to edge across a gap
    // pinned at 0, and is that frame's; frames side by side stand by the
    // rules between their shapes, their rows of cells' cells' among them,
    // so that no row meets another frame's, nor does a cell abut another
    // frame's cell. A meet that names no frame's row is the first frame's,
    // whose placement refuses it.
    let frame_of = |row: &str| {
        frames
            .iter()
            .position(|f| f.rows.iter().any(|r| r.name_value().str() == Some(row)))
    };
    let mut own_meets: Vec<Vec<Meet>> = vec![Vec::new(); frames.len()];
    for meet in meets {
        let (a, b) = (frame_of(&meet.a.row), frame_of(&meet.b.row));
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            return refused(format!(
                "{}: it joins row {} of frame {} to row {} of frame {}, but a meet joins two \
                 rows of one frame: frames side by side stand as far apart as the rules \
                 between their shapes ask, their cells' among them, so that no cell abuts \
                 another frame's; join the two by the routing, or place both rows in one frame",
                located(&meet.source, &meet_repr(meet)),
                quoted(&meet.a.row),
                quoted(&frames[a].name),
                quoted(&meet.b.row),
                quoted(&frames[b].name)
            ));
        }
        own_meets[a.or(b).unwrap_or(0)].push(meet.clone());
    }
    // Each line-up places a row within one frame, and is that frame's: a
    // frame's place beside another is its gaps' and its alignment's. One
    // that names no frame's row is the first frame's, whose placement
    // refuses it, as a meet's.
    let mut own_line_ups: Vec<Vec<LineUp>> = vec![Vec::new(); frames.len()];
    for line_up in line_ups {
        let (a, b) = (frame_of(&line_up.a.row), frame_of(&line_up.b.row));
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            return refused(format!(
                "{}: it lines up row {} of frame {} with row {} of frame {}, but a line_up places \
                 a row of cells within its frame: frames side by side stand beside each other by \
                 their gaps and their alignment; place both rows in one frame",
                located(&line_up.source, &line_up_repr(line_up)),
                quoted(&line_up.a.row),
                quoted(&frames[a].name),
                quoted(&line_up.b.row),
                quoted(&frames[b].name)
            ));
        }
        own_line_ups[a.or(b).unwrap_or(0)].push(line_up.clone());
    }
    unique_rows(&frames)?;
    // An instance is one cell, placed once across the frames too.
    let every_row: Vec<Native> = frames.iter().flat_map(|f| f.rows.iter().cloned()).collect();
    placed_once(&every_row, "place_frames")?;
    one_frame_each(given.fill_groups, &frames)?;
    let stated: Vec<StatedGap> = if gaps.is_empty() {
        vec![StatedGap::AtLeast(0); frames.len() - 1]
    } else {
        gaps.to_vec()
    };
    if stated.len() + 1 != frames.len() {
        return refused(format!(
            "place_frames needs one gap between each two neighbouring frames, left to right: \
             {} for {} frames, not {}",
            frames.len() - 1,
            frames.len(),
            gaps.len()
        ));
    }
    for (pair, gap) in names.windows(2).zip(&stated) {
        if gap.wrong() {
            return refused(wrong_frame_gap(pair[0], pair[1], gap));
        }
    }
    if !align_links.is_empty() && !matches!(align, Value::None) {
        return refused("place_frames: specify either align or align_links, not both");
    }
    let ordered_links = if align_links.is_empty() {
        Vec::new()
    } else {
        validate_align_links(&frames, align_links)?
    };
    let named = if ordered_links.is_empty() {
        named_rows(&frames, align)?
    } else {
        Vec::new()
    };
    let taps: Vec<(String, String)> = frames
        .iter()
        .flat_map(|f| {
            f.rows.iter().filter_map(move |r| match r {
                Native::Cell(CellRow::Taps(t)) => Some((t.name.clone(), f.name.clone())),
                _ => None,
            })
        })
        .collect();
    let tap_frame = |name: &str| {
        taps.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, f)| f.clone())
    };
    let mut sorted: Vec<&String> = rail_widths.iter().map(|(n, _)| n).collect();
    sorted.sort();
    for name in sorted {
        if tap_frame(name).is_none() {
            let all: BTreeSet<&str> = taps.iter().map(|(n, _)| n.as_str()).collect();
            let listed = if all.is_empty() {
                "there are none".to_string()
            } else {
                all.into_iter().collect::<Vec<_>>().join(", ")
            };
            return refused(format!(
                "place_frames rail_widths names {}, which is no tap row's name ({listed})",
                quoted(name)
            ));
        }
    }
    if at.is_some_and(|at| at.len() != frames.len()) {
        return refused("place_frames is placed again with one frame's gaps each");
    }
    if apart.is_some_and(|apart| apart.len() != stated.len()) {
        return refused("place_frames is placed again with one gap between each two frames");
    }
    // The units that no frame's rows draw, of the whole layout's count.
    let every: Vec<&Native> = frames.iter().flat_map(|f| &f.rows).collect();
    units_missing(given, &every, "place_frames")?;
    // The series nodes that no frame's tap row takes, which every frame's
    // rows judge, as a tap row in one frame is a third thing on its net in
    // all of them (rows/uncontacted.rs's `untapped`, rule 2).
    let narrowed = uncontacted::Circuit {
        series: uncontacted::untapped(&given.uncontacted.series, tap_nets(every.iter().copied())),
        matched: given.uncontacted.matched.clone(),
    };
    let given = &Given {
        uncontacted: &narrowed,
        ..*given
    };
    // Validate and plan every frame before aggregating finger-width problems
    // across all frames, so declaration and planning errors are never hidden
    // by a geometry failure in an earlier frame.
    let mut prepared: Vec<PreparedFrame<'_>> = Vec::with_capacity(frames.len());
    for (k, f) in frames.iter().enumerate() {
        let own: Vec<(String, Value)> = rail_widths
            .iter()
            .filter(|(n, _)| tap_frame(n).as_deref() == Some(f.name.as_str()))
            .cloned()
            .collect();
        let defaulted: Vec<StatedGap> = if f.gaps.is_empty() {
            vec![StatedGap::AtLeast(0); f.rows.len().saturating_sub(1)]
        } else {
            f.gaps.clone()
        };
        let found = match at {
            Some(at) => {
                let gaps: Vec<StatedGap> = at[k].iter().map(|&nm| StatedGap::Nm(nm)).collect();
                prepare_frame(
                    given,
                    &f.rows,
                    &gaps,
                    Some(&defaulted),
                    &own,
                    &own_meets[k],
                    &own_line_ups[k],
                    &f.images,
                    &format!("frame {}", quoted(&f.name)),
                    &f.name,
                    k,
                )
            }
            None => prepare_frame(
                given,
                &f.rows,
                &f.gaps,
                None,
                &own,
                &own_meets[k],
                &own_line_ups[k],
                &f.images,
                &format!("frame {}", quoted(&f.name)),
                &f.name,
                k,
            ),
        };
        prepared.push(found?);
    }
    let mut width_problems: Vec<FrameProblems> = Vec::new();
    for p in &prepared {
        let problems = check_frame_widths(&p.tech, p)?;
        if !problems.is_empty() {
            width_problems.push(FrameProblems {
                problems,
                frame: p.frame.clone(),
                index: p.index,
            });
        }
    }
    if !width_problems.is_empty() {
        if width_problems.len() == 1 {
            let one = width_problems.pop().expect("one frame with problems");
            return Err(Failure::Problems {
                problems: one.problems,
                frame: one.frame,
                index: one.index,
            });
        }
        return Err(Failure::FramesProblems(width_problems));
    }
    let mut placed: Vec<Placement> = Vec::with_capacity(frames.len());
    for p in prepared {
        placed.push(finish_frame(given, p)?);
    }
    let least: Vec<i64> = stated.iter().map(StatedGap::nm).collect();
    let first = placed[0].clone();
    let mut moved: Vec<Placement> = vec![first.clone()];
    let mut offsets = vec![0];
    let named_quarter = named_anchors(given, &frames, &placed, &named, align)?;
    let side = align.str();
    let step_quarter = 4 * i128::from(tech.grid());
    let mut dy_by_frame = vec![0i64; placed.len()];
    let mut resolved_links: Vec<AlignLink> = Vec::with_capacity(ordered_links.len());
    if !ordered_links.is_empty() {
        for link in &ordered_links {
            let own = resolve_anchor(
                given,
                &frames[link.frame],
                &placed[link.frame],
                &link.anchor,
                "place_frames",
            )?;
            let target = resolve_anchor(
                given,
                &frames[link.reference],
                &placed[link.reference],
                &link.ref_anchor,
                "place_frames",
            )?;
            let target_quarter = target.quarter_y + 4 * i128::from(dy_by_frame[link.reference]);
            let diff = target_quarter - own.quarter_y;
            if !(own.is_edge && target.is_edge) && diff.rem_euclid(step_quarter) != 0 {
                if own.is_rail && target.is_rail {
                    return refused(format!(
                        "place_frames: frame {}'s rail and frame {}'s rail can't stand level on \
                         the {} nm grid, the rails being {} and {} tall: make a tap row's a grid \
                         step taller or shorter (rail_width)",
                        quoted(&frames[link.reference].name),
                        quoted(&frames[link.frame].name),
                        tech.grid(),
                        target.detail,
                        own.detail,
                    ));
                }
                return refused(format!(
                    "place_frames: frame {}'s {} (at y = {}) and frame {}'s {} (at y = {}) can't \
                     stand level on the {} nm grid (their lines differ by {}, which is not a \
                     multiple of the {} nm grid): adjust a gap or conductor width so both lines \
                     share grid parity",
                    quoted(&frames[link.reference].name),
                    target.detail,
                    format_quarter_nm(target_quarter),
                    quoted(&frames[link.frame].name),
                    own.detail,
                    format_quarter_nm(own.quarter_y),
                    tech.grid(),
                    format_quarter_nm(diff),
                    tech.grid(),
                ));
            }
            dy_by_frame[link.frame] = stacking::reached(diff / 4, "a frame")?;
            resolved_links.push(AlignLink {
                frame: link.frame,
                reference: link.reference,
                row: own.row,
                ref_row: target.row,
            });
        }
    }
    for k in 1..placed.len() {
        let native = &placed[k];
        let dy = if !ordered_links.is_empty() {
            dy_by_frame[k]
        } else if !named_quarter.is_empty() {
            stacking::reached((named_quarter[0] - named_quarter[k]) / 4, "a frame")?
        } else if side == Some("bottom") {
            first.rows[first.rows.len() - 1].envelope.y0
                - native.rows[native.rows.len() - 1].envelope.y0
        } else {
            first.rows[0].envelope.y1 - native.rows[0].envelope.y1
        };
        let start = envelope(&moved[moved.len() - 1].rows)?.x1 - envelope(&native.rows)?.x0;
        let wide = i128::from;
        let dx = match apart {
            Some(apart) => {
                let dx = stacking::reached(wide(start) + wide(apart[k - 1]), "a frame")?;
                let between = format!("frames {} and {}", quoted(names[k - 1]), quoted(names[k]));
                checked_apart(
                    given,
                    &moved,
                    &shifted(native, dx, dy),
                    &stated[k - 1],
                    &between,
                )?;
                dx
            }
            None => {
                let least = stacking::reached(wide(start) + wide(least[k - 1]), "a frame")?;
                let trial = shifted(native, least, dy);
                let dx = stacking::reached(
                    wide(least) + wide(clearance(given, &moved, &trial)?),
                    "a frame",
                )?;
                tech.snap_up(dx)?
            }
        };
        stacking::reached(
            wide(dx) + wide(envelope(&native.rows)?.x1),
            "a frame's right edge",
        )?;
        moved.push(shifted(native, dx, dy));
        offsets.push(dx);
    }
    // Recheck every alignment link after final frame placement.
    for link in &ordered_links {
        let own_after = resolve_anchor(
            given,
            &frames[link.frame],
            &moved[link.frame],
            &link.anchor,
            "place_frames",
        )?;
        let target_after = resolve_anchor(
            given,
            &frames[link.reference],
            &moved[link.reference],
            &link.ref_anchor,
            "place_frames",
        )?;
        if own_after.quarter_y != target_after.quarter_y {
            return refused(format!(
                "place_frames: alignment verification failed between frame {}'s {} (at y = {}) \
                 and frame {}'s {} (at y = {})",
                quoted(&frames[link.reference].name),
                target_after.detail,
                format_quarter_nm(target_after.quarter_y),
                quoted(&frames[link.frame].name),
                own_after.detail,
                format_quarter_nm(own_after.quarter_y),
            ));
        }
    }
    let bridges: Vec<Vec<Bridge>> = moved.iter().map(|p| held_bridges(tech, p)).collect();
    let aligned = if !resolved_links.is_empty() {
        Align::Links(resolved_links)
    } else if !named.is_empty() {
        Align::Named(named)
    } else if side == Some("top") {
        Align::Top
    } else {
        Align::Bottom
    };
    let words: Vec<(String, String)> = rail_widths
        .iter()
        .map(|(n, w)| (n.clone(), w.repr()))
        .collect();
    merged(&frames, moved, bridges, &offsets, &stated, aligned, &words)
}

/// Refuse an `exclude_fill` group of `groups` whose members, rows of cells'
/// instances and passive rows, stand in two of `frames` or more: the fill
/// exclusion that its statement draws over them, one box over every member
/// where it names a passive row, would join the frames across the gaps
/// between them, which a lowering moves, and cover whatever stands there
/// (decisions/layout_library.md, "Frames side by side keep each
/// `exclude_fill`'s members in one frame, ...").
fn one_frame_each(groups: &[FillGroup], frames: &[Frame]) -> Placing<()> {
    for group in groups {
        let holds = |f: &Frame| {
            f.rows.iter().any(|r| match r {
                Native::Instances(i) => (i.left.iter())
                    .chain(i.right.iter().flatten())
                    .any(|n| group.instances.contains(n)),
                other => other
                    .name_value()
                    .str()
                    .is_some_and(|n| group.rows.iter().any(|g| g == n)),
            })
        };
        let found: Vec<String> = (frames.iter())
            .filter(|f| holds(f))
            .map(|f| quoted(&f.name))
            .collect();
        if found.len() > 1 {
            let members: Vec<String> = (group.instances.iter())
                .chain(&group.rows)
                .map(|m| quoted(m))
                .collect();
            return refused(format!(
                "place_frames: an `exclude_fill` of {} has members in frames {}, but a \
                 statement's members stand in one frame of frames side by side: the fill \
                 exclusion that it draws over them would join the frames across their gaps, \
                 which the routing moves; state one `exclude_fill` for each frame",
                members.join(", "),
                found.join(" and ")
            ));
        }
    }
    Ok(())
}

/// Refuse a row's name or a passive device in two of `frames` (native.py's
/// `_unique_rows`).
fn unique_rows(frames: &[Frame]) -> Placing<()> {
    let mut owner: Vec<(String, String)> = Vec::new();
    let mut drawn: Vec<(String, String)> = Vec::new();
    let setdefault = |entries: &mut Vec<(String, String)>, key: &str, value: &str| -> String {
        match entries.iter().find(|(k, _)| k == key) {
            Some((_, v)) => v.clone(),
            None => {
                entries.push((key.to_string(), value.to_string()));
                value.to_string()
            }
        }
    };
    for f in frames {
        for r in &f.rows {
            if let Value::Str(name) = r.name_value() {
                let had = setdefault(&mut owner, &name, &f.name);
                if had != f.name {
                    return refused(format!(
                        "place_frames places row {} in frames {} and {}: a row's name is \
                         unique across the frames, as a picture names the rows by them",
                        quoted(&name),
                        quoted(&had),
                        quoted(&f.name)
                    ));
                }
            }
            for device in r.passives().unwrap_or_default() {
                let had = setdefault(&mut drawn, &device, &f.name);
                if had != f.name {
                    return refused(format!(
                        "place_frames draws {device} in frames {} and {}; a resistor or a \
                         capacitor is drawn once",
                        quoted(&had),
                        quoted(&f.name)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The rows that `align` names, one of each frame, left to right, or none
/// where it is "top" or "bottom" (native.py's `_named`).
fn named_rows(frames: &[Frame], align: &Value) -> Placing<Vec<String>> {
    if matches!(align.str(), Some("top" | "bottom")) {
        return Ok(Vec::new());
    }
    let takes = "frames are aligned at their top rows' tops, \"top\", at their bottom rows' \
                 bottoms, \"bottom\", or at the rails of named rows, one in each frame, left \
                 to right (align=(\"ground\", \"rz\"))";
    let shown = align.repr();
    let Value::Tuple(items) = align else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    let Some(names) = items
        .iter()
        .map(|v| v.str().map(str::to_string))
        .collect::<Option<Vec<String>>>()
    else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    if names.len() != frames.len() {
        return refused(format!(
            "place_frames align={shown} names {} rows for {} frames: {takes}",
            names.len(),
            frames.len()
        ));
    }
    for (name, f) in names.iter().zip(frames) {
        let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
        if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
            let listed: Vec<String> = rows
                .iter()
                .map(|r| match r {
                    Value::Str(s) => s.clone(),
                    other => other.repr(),
                })
                .collect();
            return refused(format!(
                "place_frames align={shown}: frame {} has no row {} (its rows are {}): {takes}",
                quoted(&f.name),
                quoted(name),
                listed.join(", ")
            ));
        }
    }
    Ok(names)
}

/// Half of `twice`, as a height in nm, ".5" where it is odd.
fn halved(twice: i128) -> String {
    let sign = if twice < 0 { "-" } else { "" };
    let whole = twice.unsigned_abs();
    let half = if whole % 2 == 1 { ".5" } else { "" };
    format!("{sign}{}{half}", whole / 2)
}

fn validate_align_anchor(
    frames: &[Frame],
    f_idx: usize,
    anchor: &DeclaredAlignAnchor,
    nested: bool,
) -> Placing<()> {
    let f = &frames[f_idx];
    let frame_instances = |frame: &Frame| -> Vec<String> {
        frame
            .rows
            .iter()
            .filter_map(|r| match r {
                Native::Instances(i) => Some(i.names()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    match anchor {
        DeclaredAlignAnchor::Top | DeclaredAlignAnchor::Bottom => Ok(()),
        DeclaredAlignAnchor::Row(name) => {
            let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
            if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
                let listed: Vec<String> = rows
                    .iter()
                    .map(|r| match r {
                        Value::Str(s) => s.clone(),
                        other => other.repr(),
                    })
                    .collect();
                return refused(format!(
                    "place_frames align_links: frame {} has no row {} (its rows are {})",
                    quoted(&f.name),
                    quoted(name),
                    listed.join(", ")
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::Landmark { instance, .. }
        | DeclaredAlignAnchor::Site { instance, .. } => {
            let own_instances = frame_instances(f);
            if !own_instances.iter().any(|n| n == instance) {
                if let Some(other) = frames
                    .iter()
                    .find(|other| frame_instances(other).iter().any(|n| n == instance))
                {
                    return refused(format!(
                        "place_frames align_links: instance {} belongs to frame {}, not frame {}",
                        quoted(instance),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} places no instance {}",
                    quoted(&f.name),
                    quoted(instance)
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::ContactSet { pins, parts } => {
            fn find_cells<'a>(frame: &'a Frame, row_name: &str) -> Option<&'a Instances> {
                frame.rows.iter().find_map(|r| match r {
                    Native::Instances(cells) if cells.name.str() == Some(row_name) => Some(cells),
                    _ => None,
                })
            }
            let Some(cells) = find_cells(f, pins.row.as_str()) else {
                if let Some(other) = frames
                    .iter()
                    .find(|other| find_cells(other, pins.row.as_str()).is_some())
                {
                    return refused(format!(
                        "place_frames align_links: row {} belongs to frame {}, not frame {}",
                        quoted(&pins.row),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} has no row of cells {}",
                    quoted(&f.name),
                    quoted(&pins.row)
                ));
            };
            if pins.half != Half::Whole && cells.right.is_none() {
                return refused(format!(
                    "place_frames align_links: row {} in frame {} has no axis, and so no halves",
                    quoted(&pins.row),
                    quoted(&f.name),
                ));
            }
            if !parts.is_empty() {
                if pins.half == Half::Whole {
                    return refused(format!(
                        "place_frames align_links: `inner`/`outer` on row {} requires a half \
                         (`left(...)` or `right(...)`)",
                        quoted(&pins.row),
                    ));
                }
                for part in parts {
                    if part.count == 0 {
                        return refused(format!(
                            "place_frames align_links: `{}` count must be non-zero",
                            part.word()
                        ));
                    }
                }
            }
            Ok(())
        }
        DeclaredAlignAnchor::MidlinePair(first, second) => {
            if nested {
                return refused(
                    "place_frames align_links: nested midlines are not supported; pass two \
                     conductors directly",
                );
            }
            validate_align_anchor(frames, f_idx, first, true)?;
            validate_align_anchor(frames, f_idx, second, true)
        }
    }
}

/// Validate `links` for `frames`: `n - 1` links covering frames `1..n` once
/// each and forming a spanning tree rooted at frame `0`, with every named row
/// or instance present in its frame, returned in topological order (parent
/// before child).
fn validate_align_links(
    frames: &[Frame],
    links: &[DeclaredAlignLink],
) -> Placing<Vec<DeclaredAlignLink>> {
    if links.len() + 1 != frames.len() {
        return refused(format!(
            "place_frames align_links needs {} links for {} frames, not {}",
            frames.len() - 1,
            frames.len(),
            links.len()
        ));
    }
    let mut by_frame: Vec<Option<DeclaredAlignLink>> = vec![None; frames.len()];
    for link in links {
        if link.frame == 0
            || link.frame >= frames.len()
            || link.reference >= frames.len()
            || link.reference == link.frame
        {
            return refused(format!(
                "place_frames align_links links frame {} to frame {}: expected distinct frames in \
                 0..{} with frame >= 1",
                link.frame,
                link.reference,
                frames.len()
            ));
        }
        if by_frame[link.frame].is_some() {
            return refused(format!(
                "place_frames align_links links frame {} ({}) more than once",
                link.frame,
                quoted(&frames[link.frame].name)
            ));
        }
        validate_align_anchor(frames, link.frame, &link.anchor, false)?;
        validate_align_anchor(frames, link.reference, &link.ref_anchor, false)?;
        by_frame[link.frame] = Some(link.clone());
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); frames.len()];
    for (frame, link) in by_frame.iter().enumerate().skip(1) {
        let link = link.as_ref().expect("every frame 1..n linked");
        children[link.reference].push(frame);
    }
    let mut ordered = Vec::with_capacity(links.len());
    let mut queue = std::collections::VecDeque::from([0usize]);
    while let Some(parent) = queue.pop_front() {
        for &child in &children[parent] {
            ordered.push(by_frame[child].clone().expect("child linked"));
            queue.push_back(child);
        }
    }
    if ordered.len() != links.len() {
        return refused(
            "place_frames align_links forms a cycle instead of a tree rooted at frame 0",
        );
    }
    Ok(ordered)
}

/// One resolved alignment anchor in a placed frame: its row name, its vertical
/// coordinate in signed quarter-nm (`4 * y`), whether it is a rail or a frame
/// edge, and a short label for diagnostics.
struct ResolvedAnchor {
    row: String,
    quarter_y: i128,
    is_rail: bool,
    is_edge: bool,
    detail: String,
}

/// Resolves a single placed checked-site contact into a horizontal frame
/// alignment anchor (`ResolvedAnchor`), honoring both `straight_orientation`
/// and any `designated` conductor strip orientation via
/// [`placed_site_effective_orientation`].
fn resolve_checked_site_midline(
    row_name: &str,
    selected: &Contact,
    site_label: &str,
    detail: String,
    frame_name: &str,
    context: &str,
) -> Placing<ResolvedAnchor> {
    let Some(region) = &selected.site_region else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} has no checked physical \
             interface; publish a named landmark on the child block instead",
            quoted(frame_name),
        ));
    };
    let effective_axis = placed_site_effective_orientation(
        selected.site_orientation,
        selected.site_designated_rect.is_some(),
        selected.site_designated_orientation,
    );
    let Some(strip_rect) =
        placed_site_strip_rect(effective_axis, selected.site_designated_rect, Some(region))
    else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is not a straight directed \
             conductor; publish a named child landmark instead",
            quoted(frame_name),
        ));
    };
    if effective_axis != Axis::AXIS_HORIZONTAL {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is vertical after placement \
             and cannot align frames horizontally",
            quoted(frame_name),
        ));
    }
    let Some(quarter_y) = rect_midline_quarter_nm(strip_rect, Axis::AXIS_HORIZONTAL) else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is not a straight \
             horizontal conductor",
            quoted(frame_name),
        ));
    };
    Ok(ResolvedAnchor {
        row: row_name.to_string(),
        quarter_y,
        is_rail: false,
        is_edge: false,
        detail,
    })
}

/// Resolve `anchor` in `frame`'s placed `native` rows.
fn resolve_anchor(
    given: &Given<'_>,
    frame: &Frame,
    native: &Placement,
    anchor: &DeclaredAlignAnchor,
    context: &str,
) -> Placing<ResolvedAnchor> {
    match anchor {
        DeclaredAlignAnchor::Top => {
            let row = &native.rows[0];
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: 4 * i128::from(row.envelope.y1),
                is_rail: false,
                is_edge: true,
                detail: format!("top of row {}", quoted(&row.name)),
            })
        }
        DeclaredAlignAnchor::Bottom => {
            let row = &native.rows[native.rows.len() - 1];
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: 4 * i128::from(row.envelope.y0),
                is_rail: false,
                is_edge: true,
                detail: format!("bottom of row {}", quoted(&row.name)),
            })
        }
        DeclaredAlignAnchor::Row(name) => {
            let found: Vec<(usize, &Row)> = native
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.name == *name)
                .collect();
            let [(row_idx, row)] = found.as_slice() else {
                return Err(Failure::Error(Error::value(format!(
                    "{} values to unpack (expected 1{})",
                    if found.is_empty() {
                        "not enough"
                    } else {
                        "too many"
                    },
                    if found.is_empty() { ", got 0" } else { "" }
                ))));
            };
            if let Some(rail) = &row.rail {
                let rect = rail.shape.rect;
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * (i128::from(rect.y0) + i128::from(rect.y1)),
                    is_rail: true,
                    is_edge: false,
                    detail: format!("{name}'s {} nm", rect.height()),
                });
            }
            if matches!(row.declaration, Native::Instances(_)) {
                let [cell] = row.placements.as_slice() else {
                    return refused(format!(
                        "{context}: row {} of frame {} has no rail and places no subcell alone; \
                         frames align at named rows' rails, single-subcell rows of cells with a \
                         recorded horizontal axis, or self-image passive rows",
                        quoted(name),
                        quoted(&frame.name)
                    ));
                };
                if !given.children.subcells.contains_key(&cell.name) {
                    return refused(format!(
                        "{context}: row {} of frame {} has no rail and places no subcell alone; \
                         frames align at named rows' rails, single-subcell rows of cells with a \
                         recorded horizontal axis, or self-image passive rows",
                        quoted(name),
                        quoted(&frame.name)
                    ));
                }
                if cell.transform.rotation.rem_euclid(180) == 90 {
                    return refused(format!(
                        "{context}: row {} of frame {} turns subcell `{}` by {}, which lays its \
                         horizontal axis across, where no height can stand on it",
                        quoted(name),
                        quoted(&frame.name),
                        cell.name,
                        cell.transform.rotation
                    ));
                }
                let geometry = given.children.cells.get(&cell.cell).and_then(|lib| {
                    lib.cells.iter().find_map(|c| match &c.body {
                        Some(cell_rust_proto::ledare::cell::Body::Geometry(g))
                            if c.name == lib.top =>
                        {
                            Some(g)
                        }
                        _ => None,
                    })
                });
                let Some(own) = geometry.and_then(|g| g.twice_axis_y) else {
                    let unsettled = geometry.map(|g| g.axis_unsettled.as_str()).unwrap_or("");
                    let why = if unsettled.is_empty() {
                        "its layout says of no height that it is its own image about it: a \
                         diagram's `mirror_y` without `within` in its one frame, or a script's \
                         `top_to_bottom(axis = ...)`, says it"
                    } else {
                        unsettled
                    };
                    return refused(format!(
                        "{context}: row {} of frame {} places subcell `{}`, whose own drawing \
                         records no horizontal axis: {why}",
                        quoted(name),
                        quoted(&frame.name),
                        cell.name
                    ));
                };
                let beyond = || {
                    Failure::Error(Error::Overflow(format!(
                        "{context}: subcell `{}` in row {} of frame {} moves its axis past 128 \
                         bits",
                        cell.name,
                        quoted(name),
                        quoted(&frame.name)
                    )))
                };
                let (_, low) = cell.transform.wide_point(0, 0).ok_or_else(beyond)?;
                let (_, high) = cell.transform.wide_point(0, 1).ok_or_else(beyond)?;
                let twice_y = (high - low) * i128::from(own) + 2 * low;
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * twice_y,
                    is_rail: false,
                    is_edge: false,
                    detail: format!("subcell `{}` in row {}", cell.name, quoted(name)),
                });
            }
            if frame
                .images
                .iter()
                .any(|img| img.a == img.b && img.a == *row_idx)
            {
                let bounds = devices::bounding(
                    native
                        .owners
                        .entries
                        .iter()
                        .filter(|(shape, owner)| owner == name && !shape.net.is_empty())
                        .map(|(shape, _)| shape.rect),
                )?;
                let twice_y = i128::from(bounds.y0) + i128::from(bounds.y1);
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * twice_y,
                    is_rail: false,
                    is_edge: false,
                    detail: format!("self-image row {}", quoted(name)),
                });
            }
            if frame
                .images
                .iter()
                .any(|img| img.a != img.b && (img.a == *row_idx || img.b == *row_idx))
            {
                return refused(format!(
                    "{context}: row {} of frame {} is paired with another passive row rather than \
                     its own image; aligning frames at a horizontal axis anchors a single row (a \
                     rail, a single-subcell row of cells, or a self-image passive row): add a \
                     rail on the axis or wrap the frame in a subcell",
                    quoted(name),
                    quoted(&frame.name)
                ));
            }
            refused(format!(
                "{context}: row {} of frame {} has no rail; frames align at named rows' rails, a \
                 tap row's or a resistor or diode row's tap's, a single-subcell row of cells with \
                 a recorded horizontal axis, or a self-image passive row",
                quoted(name),
                quoted(&frame.name)
            ))
        }
        DeclaredAlignAnchor::Landmark { instance, landmark } => {
            let found = native.rows.iter().find_map(|row| {
                row.placed_instances
                    .iter()
                    .find(|inst| inst.instance == *instance)
                    .map(|inst| (row, inst))
            });
            let Some((row, inst)) = found else {
                let exists = native
                    .rows
                    .iter()
                    .any(|r| r.placements.iter().any(|p| p.name == *instance));
                if exists {
                    return refused(format!(
                        "{context}: landmark_of({}, {}) in frame {} requires a checked physical \
                         interface on instance {}",
                        quoted(instance),
                        quoted(landmark),
                        quoted(&frame.name),
                        quoted(instance),
                    ));
                }
                return refused(format!(
                    "{context}: frame {} places no instance {}",
                    quoted(&frame.name),
                    quoted(instance)
                ));
            };
            let Some(lm) = inst.landmarks.iter().find(|lm| lm.name == *landmark) else {
                let available: Vec<String> =
                    inst.landmarks.iter().map(|l| quoted(&l.name)).collect();
                let avail = if available.is_empty() {
                    "none".to_string()
                } else {
                    available.join(", ")
                };
                return refused(format!(
                    "{context}: instance {} in frame {} has no landmark {} (available landmarks: \
                     {avail})",
                    quoted(instance),
                    quoted(&frame.name),
                    quoted(landmark),
                ));
            };
            if lm.axis != Axis::AXIS_HORIZONTAL {
                return refused(format!(
                    "{context}: landmark_of({}, {}) in frame {} is vertical after placement and \
                     cannot align frames horizontally",
                    quoted(instance),
                    quoted(landmark),
                    quoted(&frame.name),
                ));
            }
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: i128::from(lm.coordinate_quarter_nm),
                is_rail: false,
                is_edge: false,
                detail: format!("landmark_of({}, {})", quoted(instance), quoted(landmark)),
            })
        }
        DeclaredAlignAnchor::Site {
            instance,
            port,
            site,
        } => {
            let found_row = native
                .rows
                .iter()
                .find(|row| row.placements.iter().any(|p| p.name == *instance));
            let Some(row) = found_row else {
                return refused(format!(
                    "{context}: frame {} places no instance {}",
                    quoted(&frame.name),
                    quoted(instance)
                ));
            };
            let matching: Vec<&Contact> = row
                .contacts
                .iter()
                .filter(|c| c.device == *instance && c.terminal == *port)
                .collect();
            if matching.is_empty() {
                return refused(format!(
                    "{context}: instance {} in frame {} has no port {}",
                    quoted(instance),
                    quoted(&frame.name),
                    quoted(port)
                ));
            }
            let selected: &Contact = if site.is_empty() {
                if matching.len() != 1 {
                    let available: Vec<String> = matching
                        .iter()
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| quoted(&c.site_key))
                        .collect();
                    return refused(format!(
                        "{context}: instance {} port {} in frame {} has multiple sites ({}); name \
                         a specific site",
                        quoted(instance),
                        quoted(port),
                        quoted(&frame.name),
                        available.join(", ")
                    ));
                }
                if !matching[0].site_key.is_empty() {
                    return refused(format!(
                        "{context}: `site(\"{instance}.{port}\")` expects an unnamed site, but \
                         {instance}.{port} in frame {} has named site {}: write \
                         `site(\"{instance}.{port}\", {})`",
                        quoted(&frame.name),
                        quoted(&matching[0].site_key),
                        quoted(&matching[0].site_key),
                    ));
                }
                matching[0]
            } else {
                let Some(contact) = matching.iter().copied().find(|c| c.site_key == *site) else {
                    let available: Vec<String> = matching
                        .iter()
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| quoted(&c.site_key))
                        .collect();
                    let avail = if available.is_empty() {
                        "none (unnamed site)".to_string()
                    } else {
                        available.join(", ")
                    };
                    return refused(format!(
                        "{context}: instance {} port {} in frame {} has no site {} (available \
                         sites: {avail})",
                        quoted(instance),
                        quoted(port),
                        quoted(&frame.name),
                        quoted(site),
                    ));
                };
                contact
            };
            let detail = if site.is_empty() {
                format!("midline({instance}.{port})")
            } else {
                format!("midline(site(\"{instance}.{port}\", \"{site}\"))")
            };
            resolve_checked_site_midline(
                &row.name,
                selected,
                &format!("{instance}.{port}"),
                detail,
                &frame.name,
                context,
            )
        }
        DeclaredAlignAnchor::ContactSet { pins, parts } => {
            let Some(row) = native.rows.iter().find(|r| r.name == pins.row) else {
                return refused(format!(
                    "{context}: frame {} has no placed row {}",
                    quoted(&frame.name),
                    quoted(&pins.row)
                ));
            };
            let Some(cells) = frame.rows.iter().find_map(|r| match r {
                Native::Instances(c) if c.name.str() == Some(pins.row.as_str()) => Some(c),
                _ => None,
            }) else {
                return refused(format!(
                    "{context}: row {} in frame {} is not a row of cells",
                    quoted(&pins.row),
                    quoted(&frame.name)
                ));
            };
            let half_devices: Vec<&str> = match pins.half {
                Half::Whole => cells
                    .left
                    .iter()
                    .chain(cells.right.iter().flatten())
                    .map(String::as_str)
                    .collect(),
                Half::Left => cells.left.iter().map(String::as_str).collect(),
                Half::Right => cells.right.iter().flatten().map(String::as_str).collect(),
            };
            let in_half = |device: &str| half_devices.contains(&device);
            let mut candidates: Vec<SiteCandidate<'_>> = Vec::new();
            for (idx, c) in row.contacts.iter().enumerate() {
                if !in_half(c.device.as_str()) || c.shape.net != pins.net {
                    continue;
                }
                candidates.push(SiteCandidate {
                    index: idx,
                    device: c.device.as_str(),
                    terminal: c.terminal.as_str(),
                    site_key: c.site_key.as_str(),
                    optional_site: c.optional_site,
                    checked_site: c.checked_site,
                });
            }
            struct PlacedRowAlignScope<'a> {
                pins: &'a Pins,
                half_devices: &'a [&'a str],
                contacts: &'a [Contact],
            }
            impl FilterScope for PlacedRowAlignScope<'_> {
                fn scope_name(&self) -> String {
                    match self.pins.half {
                        Half::Whole => format!("row {}", self.pins.row),
                        Half::Left => format!("the left half of row {}", self.pins.row),
                        Half::Right => format!("the right half of row {}", self.pins.row),
                    }
                }
                fn is_device_row(&self) -> bool {
                    false
                }
                fn has_device(&self, device: &str) -> bool {
                    self.half_devices.contains(&device)
                }
                fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
                    self.contacts
                        .iter()
                        .filter(|c| c.device == device && c.terminal == terminal)
                        .map(|c| c.shape.net.as_str())
                        .collect()
                }
            }
            let scope = PlacedRowAlignScope {
                pins,
                half_devices: &half_devices,
                contacts: &row.contacts,
            };
            let mut selected_indices = resolve_pin_site_filter(
                &candidates,
                &pins.net,
                pins.filter.as_ref(),
                &scope,
                false,
            )
            .map_err(|msg| Error::Rows(format!("{context}: {msg}")))?;
            let set_repr = parts.iter().fold(pins_repr(pins), |acc, part| {
                if part.count == 1 {
                    format!("{}({acc})", part.word())
                } else {
                    format!("{}({acc}, {})", part.word(), part.count)
                }
            });
            if !parts.is_empty() {
                // Order left to right by contact midpoint (matching Stick's
                // `contacts::select_checked` and `contacts::part`) before
                // counting from the frame axis.
                selected_indices.sort_by_key(|&idx| {
                    let r = row.contacts[idx].shape.rect;
                    i128::from(r.x0) + i128::from(r.x1)
                });
                let mut taken: Vec<usize> = match pins.half {
                    Half::Left => selected_indices.iter().rev().copied().collect(),
                    Half::Right => selected_indices,
                    Half::Whole => {
                        return refused(format!(
                            "{context}: `{set_repr}` requires a half (`left(...)` or `right(...)`)"
                        ));
                    }
                };
                for part in parts {
                    let available = taken.len();
                    let Some(next) = part.take(&taken) else {
                        return refused(format!(
                            "{context}: `{set_repr}` in frame {} asked for {}({}) on {available} \
                             available contact(s)",
                            quoted(&frame.name),
                            part.word(),
                            part.count,
                        ));
                    };
                    taken = next;
                }
                if pins.half == Half::Left {
                    taken.reverse();
                }
                selected_indices = taken;
            }
            let selected = match selected_indices.as_slice() {
                [only] => &row.contacts[*only],
                [] => {
                    return refused(format!(
                        "{context}: `{set_repr}` in frame {} matched 0 sites (expected exactly \
                         one horizontal site)",
                        quoted(&frame.name)
                    ));
                }
                many => {
                    let descs: Vec<String> = many
                        .iter()
                        .map(|&idx| {
                            let c = &row.contacts[idx];
                            if c.site_key.is_empty() {
                                format!("{}.{}", c.device, c.terminal)
                            } else {
                                quoted(&c.site_key)
                            }
                        })
                        .collect();
                    return refused(format!(
                        "{context}: `{set_repr}` in frame {} matched {} sites ({}); narrow to a \
                         single site with `only_sites` or `without_sites`",
                        quoted(&frame.name),
                        many.len(),
                        descs.join(", ")
                    ));
                }
            };
            resolve_checked_site_midline(
                &row.name,
                selected,
                &format!("{}.{}", selected.device, selected.terminal),
                format!("midline({set_repr})"),
                &frame.name,
                context,
            )
        }
        DeclaredAlignAnchor::MidlinePair(first, second) => {
            if matches!(**first, DeclaredAlignAnchor::MidlinePair(_, _))
                || matches!(**second, DeclaredAlignAnchor::MidlinePair(_, _))
            {
                return refused(format!(
                    "{context}: nested midlines are not supported; bisect two conductors directly"
                ));
            }
            let a = resolve_anchor(given, frame, native, first, context)?;
            let b = resolve_anchor(given, frame, native, second, context)?;
            if a.row != b.row {
                // Two rows in the same frame have a fixed relative offset iff
                // every gap between them is pinned (not `AtLeast`).
                let row_index = |name: &str| {
                    native
                        .rows
                        .iter()
                        .position(|r| r.name == name)
                        .expect("resolved row exists")
                };
                let ia = row_index(&a.row);
                let ib = row_index(&b.row);
                let (lo, hi) = if ia < ib { (ia, ib) } else { (ib, ia) };
                let has_free_gap = if frame.gaps.is_empty() {
                    true
                } else {
                    (lo..hi).any(|g| {
                        !matches!(
                            frame.gaps.get(g).and_then(StatedGap::gap),
                            Some(Gap::Pinned(_))
                        )
                    })
                };
                if has_free_gap {
                    return refused(format!(
                        "{context}: midpoint of {} (row {}) and {} (row {}) in frame {} depends \
                         on a free gap between those rows and cannot align frames before lowering",
                        a.detail,
                        quoted(&a.row),
                        b.detail,
                        quoted(&b.row),
                        quoted(&frame.name),
                    ));
                }
            }
            let sum = a.quarter_y.checked_add(b.quarter_y).ok_or_else(|| {
                Failure::Error(Error::Overflow(format!(
                    "{context}: midpoint coordinate overflowed 128-bit quarter-nm"
                )))
            })?;
            if sum.rem_euclid(2) != 0 {
                return refused(format!(
                    "{context}: midpoint of {} and {} in frame {} cannot be represented in exact \
                     quarter-nm",
                    a.detail,
                    b.detail,
                    quoted(&frame.name),
                ));
            }
            Ok(ResolvedAnchor {
                row: a.row,
                quarter_y: sum / 2,
                is_rail: false,
                is_edge: false,
                detail: format!("midline({}, {})", a.detail, b.detail),
            })
        }
    }
}

/// Vertical anchor coordinate in quarter-nm of each frame's named row, as
/// placed alone, left to right; empty where the frames align at their top or
/// bottom rows or via `align_links`.
fn named_anchors(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    named: &[String],
    align: &Value,
) -> Placing<Vec<i128>> {
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let context = format!("place_frames align={}", align.repr());
    let mut anchors = Vec::with_capacity(named.len());
    for ((name, f), native) in named.iter().zip(frames).zip(placed) {
        anchors.push(resolve_anchor(
            given,
            f,
            native,
            &DeclaredAlignAnchor::Row(name.clone()),
            &context,
        )?);
    }
    let step = 4 * i128::from(given.tech.grid());
    let all_rails = anchors.iter().all(|a| a.is_rail);
    if let Some((k, bad)) = anchors
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, a)| (a.quarter_y - anchors[0].quarter_y).rem_euclid(step) != 0)
    {
        if all_rails {
            let heights: Vec<&str> = anchors.iter().map(|a| a.detail.as_str()).collect();
            return refused(format!(
                "{context}: the rails' middles can't stand level on the {} nm grid, the rails \
                 being {} tall: make a tap row's a grid step taller or shorter (rail_width)",
                given.tech.grid(),
                heights.join(", ")
            ));
        }
        let diff = anchors[0].quarter_y - bad.quarter_y;
        return refused(format!(
            "{context}: frame {}'s {} (at y = {} nm) and frame {}'s {} (at y = {} nm) can't \
             stand level on the {} nm grid (their axes differ by {} nm, which is not a multiple \
             of the grid): adjust a gap between mirrored rows inside one of the frames or its \
             subcell by a grid step so both axes share grid parity",
            quoted(&frames[0].name),
            anchors[0].detail,
            halved(anchors[0].quarter_y / 2),
            quoted(&frames[k].name),
            bad.detail,
            halved(bad.quarter_y / 2),
            given.tech.grid(),
            halved(diff / 2),
        ));
    }
    Ok(anchors.into_iter().map(|a| a.quarter_y).collect())
}

/// The box of `rows`' envelopes.
fn envelope(rows: &[Row]) -> Result<Rect> {
    Ok(devices::bounding(rows.iter().map(|r| r.envelope))?)
}

/// A frame's rows as the facing reads them: the rows' own shapes, then
/// the shapes of the cells that its rows of cells place, at every depth, as
/// the stacking reads them (`stacking::Cells`), each owned by its row of
/// cells, so that it moves with the row, with each fill marker's
/// `exclude_fill` group; the facing keeps them as cells side by side and a
/// row of cells stacked with other rows keep theirs (`placed::cell_rules`;
/// decisions/routing.md, "Frames of rows stand side by side, ..."). Then
/// the boxes that its groups' statements draw over its cells' stated areas
/// (`bridges`), each owned by its row, with its group: the facing keeps the
/// other frames' fill exclusions their space from them, and from the band
/// across of a group's areas in two rows (layout_library.md, "Frames side by
/// side keep each `exclude_fill`'s members in one frame, ...").
fn facing_frame<'a>(native: &'a Placement, bridges: &'a [Bridge]) -> placed::facing::Frame<'a> {
    fn spaced(s: &Shape) -> spacing::Shape<'_> {
        spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        }
    }
    let cells = &native.cell_shapes;
    placed::facing::Frame {
        rows: native
            .rows
            .iter()
            .map(|r| placed::facing::Row {
                name: &r.name,
                offset: r.offset,
                envelope: r.envelope,
                clearance: r.clearance,
                cells: matches!(r.declaration, Native::Instances(_)),
            })
            .collect(),
        shapes: (native.shapes.iter())
            .chain(cells.iter().map(|c| &c.shape))
            .map(spaced)
            .chain(bridges.iter().map(|b| spacing::Shape {
                layer: &b.layer,
                rect: b.rect,
                net: "",
            }))
            .collect(),
        owners: (native.shapes.iter())
            .map(|s| native.owners.get(s).map(String::as_str))
            .chain(cells.iter().map(|c| Some(c.row.as_str())))
            .chain(bridges.iter().map(|b| Some(b.row.as_str())))
            .collect(),
        edges: (native.shapes.iter())
            .map(|s| native.edges.get(s).cloned())
            .chain(cells.iter().map(|_| None))
            .chain(bridges.iter().map(|_| None))
            .collect(),
        groups: (native.shapes.iter())
            .map(|_| None)
            .chain(cells.iter().map(|c| c.group))
            .chain(bridges.iter().map(|b| Some(b.group)))
            .collect(),
        device_class: (!native.device_class.is_empty()).then_some(native.device_class.as_str()),
        // A mixed frame's rows' markers and its unowned shapes' rows
        // (proposals/done/mosfet_classes.md, "Step 6 design").
        mixed: native.rows.iter().any(|r| !r.markers.is_empty()).then(|| {
            placed::facing::MixedViews {
                rows: (native.rows.iter())
                    .map(|r| {
                        (
                            r.name.as_str(),
                            r.markers.iter().map(String::as_str).collect(),
                        )
                    })
                    .collect(),
                viewed: (native.shapes.iter())
                    .map(|s| {
                        (native.viewed.get(s)).map(|rows| rows.iter().map(String::as_str).collect())
                    })
                    .chain(cells.iter().map(|_| None))
                    .chain(bridges.iter().map(|_| None))
                    .collect(),
            }
        }),
    }
}

/// How far the frame `right` must move right to keep the rules from the
/// frames `left` of it (`placed::facing::clearance`), each holding the
/// boxes that its groups' statements draw within it ([`held_bridges`]).
fn clearance(given: &Given<'_>, left: &[Placement], right: &Placement) -> Placing<i64> {
    let held: Vec<Vec<Bridge>> = left.iter().map(|p| held_bridges(given.tech, p)).collect();
    let own = held_bridges(given.tech, right);
    let views: Vec<_> = (left.iter().zip(&held))
        .map(|(p, b)| facing_frame(p, b))
        .collect();
    placed::facing::clearance(given.tech, given.least, &views, &facing_frame(right, &own)).map_err(
        |failure| match failure {
            placed::facing::Error::Tech(e) => Failure::from(e),
            placed::facing::Error::Unowned { frame, shape } => Failure::Error(Error::Assertion(
                format!("no row owns shape {shape} of frame {frame} or sets its edges"),
            )),
            placed::facing::Error::NoRow(_) => Failure::Raised("StopIteration", String::new()),
            placed::facing::Error::Empty(e) => Failure::from(e),
        },
    )
}

/// The boxes that the `exclude_fill` groups' statements draw over the
/// stated areas of `frame`'s cells, as they stand (`placed::cell_rules::bridges`),
/// of each group whose areas stand in one row of cells, each owned by that
/// row ([`Bridge`]): as a row's cells stand at one place among each other,
/// the box moves with the row, wherever a lowering moves it. A group's
/// areas in two rows or more are a band across, which the facing derives
/// from them (`placed::facing`'s `facing_bands`), as their box grows as the
/// lowering moves the rows apart. A frame's alone: a statement's members
/// stand in one frame ([`frames_placed`]).
fn held_bridges(tech: &Tech, frame: &Placement) -> Vec<Bridge> {
    let Some((exclusion, stated, _)) = placed::cell_rules::fill_exclusion(tech) else {
        return Vec::new();
    };
    let areas: Vec<(usize, Rect, &str)> = (frame.cell_shapes.iter())
        .filter(|c| c.shape.layer == stated)
        .filter_map(|c| c.group.map(|g| (g, c.shape.rect, c.row.as_str())))
        .collect();
    // Each group's rows, of which those of one row alone are held.
    let mut rows: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for &(g, _, row) in &areas {
        rows.entry(g).or_default().insert(row);
    }
    let plain: Vec<(usize, Rect)> = (areas.iter())
        .filter(|(g, _, _)| rows.get(g).is_some_and(|r| r.len() == 1))
        .map(|&(g, r, _)| (g, r))
        .collect();
    let mut held = Vec::new();
    for (group, rect) in placed::cell_rules::bridges(tech, &plain) {
        if let Some(row) = rows.get(&group).and_then(|r| r.first()) {
            held.push(Bridge {
                layer: exclusion.to_string(),
                rect,
                group,
                row: row.to_string(),
            });
        }
    }
    held
}

/// Refuse the frame `native`, placed again where a lowering's solve put
/// it, where its gap from the frame before it breaks the gap stated
/// between them or the rules between its shapes and those of the frames
/// `before` it (native.py's `_checked_apart`), which the first placement
/// and the lowering read alike.
fn checked_apart(
    given: &Given<'_>,
    before: &[Placement],
    native: &Placement,
    gap: &StatedGap,
    what: &str,
) -> Placing<()> {
    let apart = envelope(&native.rows)?.x0 - envelope(&before[before.len() - 1].rows)?.x1;
    // An int's of a subclass of int's is pinned at its value, as the
    // first placement takes it (`StatedGap::gap`).
    let (stated, free) = match gap.gap() {
        Some(Gap::AtLeast(nm)) => (nm, true),
        Some(Gap::Pinned(nm)) => (nm, false),
        None => (0, false),
    };
    let at_stated = shifted(native, stated - apart, 0);
    let required = given
        .tech
        .snap_up(stated + clearance(given, before, &at_stated)?)?;
    if apart < required || (!free && apart != required) {
        let asks = if free { "at least" } else { "exactly" };
        return refused(format!(
            "{what} placed again {apart} nm apart, where the gap stated between them, {}, and \
             the rules between their shapes ask {asks} {required} nm",
            gap.repr()
        ));
    }
    Ok(())
}

/// `native`, every shape, contact, pin and bound moved by `dx` across and
/// `dy` up, each row's offset `dy` higher (native.py's `_shifted`).
fn shifted(native: &Placement, dx: i64, dy: i64) -> Placement {
    let shift = geometry::Transform {
        x: dx,
        y: dy,
        rotation: 0,
        mirror: false,
    };
    // A contact moved, its shape and its region, as `_shifted`'s own.
    let contact = |c: &Contact, dx: i64, dy: i64| Contact {
        shape: moved(&c.shape, dx, dy),
        region: c.region.moved(dx, dy),
        site_region: c.site_region.as_ref().map(|r| {
            r.transform(&shift)
                .expect("shifted contact site region within 64-bit nm")
        }),
        site_designated_rect: c.site_designated_rect.map(|r| r.moved(dx, dy)),
        ..c.clone()
    };
    let rows = native
        .rows
        .iter()
        .map(|r| Row {
            active: r.active.moved(dx, dy),
            envelope: r.envelope.moved(dx, dy),
            contacts: r.contacts.iter().map(|c| contact(c, dx, dy)).collect(),
            rail: r.rail.as_ref().map(|c| contact(c, dx, dy)),
            offset: r.offset + dy,
            tap_distance: r.tap_distance.as_ref().map(|t| t.moved(dx, dy)),
            placements: r
                .placements
                .iter()
                .map(|p| CellPlacement {
                    transform: p.transform.moved(dx, dy),
                    ..p.clone()
                })
                .collect(),
            placed_instances: r
                .placed_instances
                .iter()
                .map(|inst| inst.moved(dx, dy))
                .collect(),
            subcell_twice_axis_y: r.subcell_twice_axis_y.map(|t| t + 2 * dy),
            ..r.clone()
        })
        .collect();
    let mut pins = ByName::default();
    for (n, s) in &native.pins.entries {
        pins.insert(n, moved(s, dx, dy));
    }
    let mut objects = ByName::default();
    for (n, r) in &native.objects.entries {
        objects.insert(n, r.moved(dx, dy));
    }
    let mut object_cells = ByName::default();
    for (n, cells) in &native.object_cells.entries {
        let moved_cells: Vec<(String, Rect)> = cells
            .iter()
            .map(|(instance, r)| (instance.clone(), r.moved(dx, dy)))
            .collect();
        object_cells.insert(n, moved_cells);
    }
    let by = |r: &Rect| r.moved(dx, dy);
    Placement {
        rows,
        shapes: native.shapes.iter().map(|s| moved(s, dx, dy)).collect(),
        pins,
        objects,
        object_cells,
        matched_groups: cells::matched_moved(&native.matched_groups, &by),
        placed_channels: cells::channels_moved(&native.placed_channels, &by),
        owners: native.owners.mapped(|s| moved(s, dx, dy)),
        rings: native.rings.iter().map(|r| r.moved(dx, dy)).collect(),
        edges: native.edges.mapped(|s| moved(s, dx, dy)),
        viewed: native.viewed.mapped(|s| moved(s, dx, dy)),
        sized: moved_sized(&native.sized, dx, dy),
        units: moved_units(&native.units, dx, dy),
        finger_units: moved_units(&native.finger_units, dx, dy),
        head_cuts: (native.head_cuts.iter())
            .map(|(name, cut)| (name.clone(), moved(cut, dx, dy)))
            .collect(),
        cell_shapes: native
            .cell_shapes
            .iter()
            .map(|c| CellShape {
                shape: moved(&c.shape, dx, dy),
                ..c.clone()
            })
            .collect(),
        ..native.clone()
    }
}

/// The frames `placed` side by side, moved right by `offsets`, as one
/// placement (native.py's `_merged`), each frame with the fill exclusions
/// that it holds, `bridges`.
fn merged(
    frames: &[Frame],
    placed: Vec<Placement>,
    bridges: Vec<Vec<Bridge>>,
    offsets: &[i64],
    stated: &[StatedGap],
    align: Align,
    rail_widths: &[(String, String)],
) -> Placing<Placement> {
    let gaps: Vec<Gap> = stated.iter().map(|g| g.gap().expect("a gap")).collect();
    let mut fingers: ByName<i64> = ByName::default();
    let mut pins = ByName::default();
    let mut objects = ByName::default();
    let mut object_layers = ByName::default();
    let mut anchors = ByName::default();
    let mut owners = ByShape::default();
    let mut strips = ByName::default();
    let mut plates = ByName::default();
    let mut diodes = ByName::default();
    let mut object_spaces = ByName::default();
    let mut object_net_spaces = ByName::default();
    let mut object_crosses = ByName::default();
    let mut object_cells = ByName::default();
    let mut no_layers = BTreeSet::new();
    let mut edges = ByShape::default();
    let mut viewed = ByShape::default();
    let mut dummies = Vec::new();
    let mut matched_groups = Vec::new();
    let mut placed_channels = Vec::new();
    for native in &placed {
        no_layers.extend(native.no_layers.iter().cloned());
        matched_groups.extend(native.matched_groups.iter().cloned());
        placed_channels.extend(native.placed_channels.iter().cloned());
        for (device, count) in &native.fingers.entries {
            let had = fingers.get(device).copied().unwrap_or(0);
            fingers.insert(device, had + count);
        }
        pins.update(&native.pins);
        objects.update(&native.objects);
        object_layers.update(&native.object_layers);
        anchors.update(&native.anchors);
        owners.update(&native.owners);
        strips.update(&native.strips);
        plates.update(&native.plates);
        diodes.update(&native.diodes);
        object_spaces.update(&native.object_spaces);
        object_net_spaces.update(&native.object_net_spaces);
        object_crosses.update(&native.object_crosses);
        object_cells.update(&native.object_cells);
        edges.update(&native.edges);
        viewed.update(&native.viewed);
        dummies.extend(native.dummies.iter().cloned());
    }
    let mut between = Vec::new();
    for pair in placed.windows(2) {
        between.push((envelope(&pair[1].rows)?.x0 - envelope(&pair[0].rows)?.x1).to_string());
    }
    let place = match &align {
        Align::Top => "their top rows' tops".to_string(),
        Align::Bottom => "their bottom rows' bottoms".to_string(),
        Align::Named(names) => {
            let all_rails = names.iter().zip(&placed).all(|(name, native)| {
                native
                    .rows
                    .iter()
                    .find(|r| r.name == *name)
                    .is_some_and(|r| r.rail.is_some())
            });
            if all_rails {
                format!("the middles of rows {}'s rails", names.join(", "))
            } else {
                format!("the horizontal axes of rows {}", names.join(", "))
            }
        }
        Align::Links(links) => {
            let parts: Vec<String> = links
                .iter()
                .map(|link| {
                    format!(
                        "{}:{} to {}:{}",
                        frames[link.frame].name,
                        link.row,
                        frames[link.reference].name,
                        link.ref_row
                    )
                })
                .collect();
            format!("linked rows ({})", parts.join(", "))
        }
    };
    let mut lines = vec![format!(
        "Native frames, left to right, aligned at {place}; gaps between them (nm): {}, stated \
         as {}:",
        tuple(between),
        tuple(stated.iter().map(StatedGap::repr).collect())
    )];
    let mut placed_frames = Vec::new();
    for (((f, native), &dx), held) in frames.iter().zip(&placed).zip(offsets).zip(bridges) {
        lines.push(format!(
            "frame {}, its axis at x = {} um:",
            quoted(&f.name),
            format_g(true_divide(dx, 1000))
        ));
        lines.push(described(
            &native.rows,
            &native.stated,
            &native.stated_words,
            rail_widths,
            "  ",
        ));
        placed_frames.push(PlacedFrame {
            name: f.name.clone(),
            rows: native.rows.iter().map(|r| r.name.clone()).collect(),
            offset: dx,
            envelope: envelope(&native.rows)?,
            // Every shape that it draws, its rows of cells' cells' too.
            extent: devices::bounding(
                (native.shapes.iter())
                    .chain(native.cell_shapes.iter().map(|c| &c.shape))
                    .map(|s| s.rect),
            )?,
            shapes: native.shapes.clone(),
            markers: (native.cell_shapes.iter())
                .filter_map(|c| c.group.map(|g| (c.shape.clone(), g)))
                .collect(),
            bridges: held,
            device_class: native.device_class.clone(),
        });
    }
    let (matched_groups, placed_channels) = sorted_records(matched_groups, placed_channels);
    let mut ring_shapes = Vec::new();
    let mut start = 0;
    for native in &placed {
        ring_shapes.extend(native.ring_shapes.iter().map(|at| start + at));
        start += native.shapes.len();
    }
    Ok(Placement {
        rows: placed.iter().flat_map(|n| n.rows.iter().cloned()).collect(),
        shapes: placed
            .iter()
            .flat_map(|n| n.shapes.iter().cloned())
            .collect(),
        ring_shapes,
        fingers,
        dummies: gathered(&dummies),
        pins,
        objects,
        description: lines.join("\n"),
        object_layers,
        anchors,
        owners,
        reaches: placed
            .iter()
            .flat_map(|n| n.reaches.iter().cloned())
            .collect(),
        stated: placed
            .iter()
            .flat_map(|n| n.stated.iter().copied())
            .collect(),
        stated_words: placed
            .iter()
            .flat_map(|n| n.stated_words.iter().cloned())
            .collect(),
        strips,
        plates,
        diodes,
        object_spaces,
        object_net_spaces,
        object_crosses,
        object_cells,
        no_layers,
        matched_groups,
        placed_channels,
        frames: placed_frames,
        frame_gaps: gaps,
        align: Some(align),
        rings: placed
            .iter()
            .flat_map(|n| n.rings.iter().cloned())
            .collect(),
        least: placed
            .iter()
            .flat_map(|n| n.least.iter().copied())
            .collect(),
        edges,
        stepped: placed
            .iter()
            .flat_map(|n| n.stepped.iter().cloned())
            .collect(),
        beyond: placed
            .iter()
            .flat_map(|n| n.beyond.iter().cloned())
            .collect(),
        marker_bounds: placed
            .iter()
            .flat_map(|n| n.marker_bounds.iter().cloned())
            .collect(),
        device_class: String::new(),
        viewed,
        sized: placed
            .iter()
            .flat_map(|n| n.sized.iter().cloned())
            .collect(),
        units: placed
            .iter()
            .flat_map(|n| n.units.iter().cloned())
            .collect(),
        finger_units: placed
            .iter()
            .flat_map(|n| n.finger_units.iter().cloned())
            .collect(),
        head_cuts: placed
            .iter()
            .flat_map(|n| n.head_cuts.iter().cloned())
            .collect(),
        cell_shapes: placed
            .iter()
            .flat_map(|n| n.cell_shapes.iter().cloned())
            .collect(),
    })
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
