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
//!
//! This file holds what the placement is given and what it gives, their
//! errors, and the entries, [`place`] of one frame and [`place_frames`] of
//! frames side by side. The rest is by its question:
//!
//! - [`prepare`]: is a frame's declaration sound, and what are its passive
//!   rows, its rows of cells and its planned rows before any is stacked?
//! - [`finish`]: how are a prepared frame's rows drawn, stacked and gathered
//!   into its placement?
//! - [`tap_rows`]: how wide is a tap row, and where do a guard ring's
//!   columns and pieces stand?
//! - [`transistor_rows`]: which fingers are too narrow, which contacts lack
//!   room, which heads keep single cuts, and which MOSFETs are the dummies?
//! - [`passive_rows`]: how is a row of resistors, of a capacitor, of its units
//!   or of a diode drawn, and are its devices' units all drawn?
//! - [`images`]: are two rows that a symmetry statement pairs each other's
//!   images as drawn?
//! - [`meets`]: do the pins and the metal of rows of cells that meet join?
//! - [`fill`]: which rows share an `exclude_fill`, and is one's fill
//!   exclusion past the PDK's area?
//! - [`records`]: which contacts, pins, objects, layers and nets does a
//!   placed row give?
//! - [`reaches`]: how far may rows move apart under the latch-up rules?
//! - [`marker_bands`] and [`mixed`]: where do the MOSFET markers' bands stand,
//!   of a frame of one class, and of one whose rows stand under two sets of
//!   markers or more?
//! - [`frames`], [`alignment`] and [`merged`]: how far apart do frames side
//!   by side stand, at which heights, and what is their one placement?

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_rust_proto::ledare::Mosfet;
use devices::passives::{self, Capacitor, Diode, Drawing, Resistor};
use devices::{Rect, Shape, Unit};
use ledare_literals::quoted;
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{Axis, MatingEnd, SiteOrigin};
use placed::{Align, Apart, Edges, Gap, MatchedGroup, PlacedChannels, Reach, Stepped};
use python_format::{format_fixed, format_g, true_divide};
use tech::{LeastRows, Tech};

use crate::checking::{self, Devices, Problem};
use crate::declarations::{
    CapacitorUnits, Capacitors, CellRow, Diodes, Instances, LineUp, Meet, Pins, Resistors,
    RowImage, capacitor_units_repr, capacitors_repr, diodes_repr, instances_repr, resistors_repr,
};
use crate::instances::{Children, PlacedInstanceInfo};
use crate::planning::MosRow;
use crate::stacking::Stacked;
use crate::text::Value;
use crate::{Error, building, uncontacted};

mod alignment;
mod fill;
mod finish;
mod frames;
mod images;
mod marker_bands;
mod meets;
mod merged;
mod mixed;
mod passive_rows;
mod prepare;
mod reaches;
mod records;
mod tap_rows;
mod transistor_rows;

use finish::finish_frame;
use frames::frames_placed;
use passive_rows::units_missing;
use prepare::prepare_frame;
pub use reaches::Digest;
#[cfg(test)]
pub(crate) use reaches::MEASURES;
pub use records::{Own, own_nets, own_nets_of};
pub use tap_rows::tap_width;
use transistor_rows::check_frame_widths;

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
/// of cells stands between them ([`fill::fill_groups`]).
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
    /// least placement's measures are kept by ([`reaches::MEASURED`]): of the
    /// request, its gaps and the gaps found left out
    /// (`messages::rows_digest`).
    pub rows: (u64, u64),
    /// The `exclude_fill` groups (`Declarations.fill_groups`): rows of
    /// cells' instances, whose cells' fill markers keep no space from each
    /// other's (`instances::drawn_in`), and passive rows' names, whose
    /// rows' fill exclusions keep none where no row of cells stands between
    /// them ([`fill::fill_groups`]).
    pub fill_groups: &'a [FillGroup],
    /// Of each capacitor that the layout and its subcells draw in part, the
    /// units that the layout's own rows of capacitor units are to draw
    /// (`PlaceRequest.units`): [`passive_rows::units_counted`] holds them to
    /// these, and to its multiplier a capacitor that isn't here.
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
    /// ([`frames::facing_frame`]).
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
/// stands furthest right in it ([`frames::held_bridges`]): the PDK's fill
/// exclusion, the box, its group and that row. Frames side by side keep another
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

/// Validate and place one frame's rows (native.py's `_place`), with the
/// meets and line-ups between its rows of cells, and its rows that its
/// symmetry statements make each other's images held to be mirror images
/// as drawn ([`images::check_images`]).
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

#[cfg(test)]
#[path = "native/fixtures_tests.rs"]
mod fixtures;
#[cfg(test)]
#[path = "native/line_ups_tests.rs"]
mod line_ups;
#[cfg(test)]
#[path = "native/rows_of_cells_tests.rs"]
mod rows_of_cells;
#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
