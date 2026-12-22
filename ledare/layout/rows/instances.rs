// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of cells (Stick's `cells`, declarations.proto's `Instances`): each
//! of the schematic's instances that it names placed as the cell that its
//! block's own layout drew, which the placement is given as data, by its
//! module (`PlaceRequest.cells`), and never draws again
//! (decisions/layout_library.md, "A placed block's cell is the one that its
//! own layout drew, ...").
//!
//! [`drawn`] places the row in its own coordinates: each cell mirrored left
//! to right where the row says, then turned counterclockwise where it says,
//! in one of the eight ways that a placement holds (cell.proto's convention
//! mirrors about the x axis and then turns, so that a cell mirrored left to
//! right is `mirror` with a turn of 180), its box's bottom at y = 0. A row
//! without an axis stands its cells side by side from left to right, each
//! as near the cells before it as the rules between their shapes allow
//! (`spacing::clearance`, as `Layout.side_by_side` placed blocks) and each
//! pair of their shapes the largest space that any rule asks between their
//! layers ([`crate::seams`]), and on a cut layer whose PDK holds an array's
//! cuts further apart, where the cuts that would join across the seam could
//! make an array, further than its decks join two cuts into one cluster
//! ([`array_clearance`]), snapped to the grid, and its box's middle then on
//! the axis, x = 0, as a row of resistors' strips' is; but a lone cell
//! whose module declares pairs, a cell with an axis of its own at its
//! x = 0, where the fill takes a block's axis to be, stands with that axis
//! on the row's, unless it is turned a quarter, which lays its axis
//! across. A mirrored row's halves
//! are mirror images about the axis: each cell of the right half, from the
//! axis out, as near the cells before it as the rules allow and as near
//! the axis as the rules between it and its image allow, its image the
//! left half's cell at the mirrored place, which the row states as the
//! same cell, one of the two mirrored and each turned the other's way. A
//! cell's box is its shapes', its pins' and its placed cells', at every
//! depth, as Python's `Cell.bbox` gives it.
//!
//! [`met`] then places the rows that the frame's meets and line-ups name
//! across, in one order of both: each statement's `b` row, or its half and
//! that half's image, moved once `a`'s row stands, the statements that
//! move one row or a mirrored row's halves agreeing. A meet moves it so
//! that the middles of its pins on the meet's net stand at those of its
//! `a` row's, pair by pair (proposals/done/stick_hierarchy.md, "What the
//! placement does"); a line-up, so that the middle of its set, halfway
//! between its leftmost pin's middle and its rightmost's, stands at the
//! middle of `a`'s, rounded towards zero to the grid, and joins nothing
//! (decisions/routing.md, "A `line_up` places its `b` row, ..."). Only the
//! meets' pins are paired, carry their refused cuts across
//! ([`met_no_cuts`]) and touch; a line-up's rows stack by the rules as any
//! two rows do.
//!
//! Of each cell it gives its placement, its box, its pins, each on the
//! layout's net that the instance's connection of its port names, a rail
//! where it spans the cell from its left edge to its right in the cell's
//! own coordinates, and with the cuts that no via of the routing may draw
//! on its metal or on metal of its layer joined to it ([`no_cuts`]), its
//! shapes at every depth, and those on the
//! layers that a row reads a cell's own shapes on ([`object_layers`]: the
//! routing's metals, and each cut between two of them), each with the
//! space that other shapes on its layer keep from it. Its shapes' nets
//! are the layout's that its instance joins them to, or, of a net within
//! the cell, the net's path, "X1/n", "X1/X3/n" one level further down, read
//! through the modules that the request gives (`PlaceRequest.modules`).
//! The cells' shapes are what the stacking reads of the row
//! ([`Drawn::stacked`]), and no message carries them: they are the
//! instances'. Of the row it gives the layers that its bound stands for
//! ([`bound_stands`]) and the spaces that the bound keeps from the
//! routing's metals and cuts ([`bound_spaces`]).
//!
//! Two cells stand edge to edge where both abut at the edges that face and
//! the seam between them holds ([`abutted`]): the edges that each cell
//! records (`Geometry.abutting`) where its placement puts them
//! ([`Side::placed`]); each shape of either at the edge touching one of the
//! other's, any two that touch of one net, and any two that don't the
//! seam's space apart ([`stacking::seam_holds`]); side by side, a mirrored
//! row's first two with each other's images at the axis and every seam of
//! its halves on its own instances' nets, as their cells' `abut` is their
//! authors' promise that each keeps its margins from the edge but for its
//! metal exported there; and only where every other shape that the cell
//! then faces keeps the rules from it, and no array that every cut would
//! make across the seam stands there.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::{Library, cell};
use circuit_rust_proto::ledare::{Instance, Module, intent, module, port};
use devices::{Rect, Shape};
use geometry::Transform;
use ledare_literals::quoted;
use physical_interface::{Region, transform_axis, transform_line_quarter_nm};
use physical_interface_rust_proto::ledare::{
    Axis, MatingEnd, PhysicalInterface, SiteOrigin, WholeForwardRequirement, guarantee, requirement,
};
use tech::{LeastRows, Tech};

use crate::declarations::{
    FilterScope, Half, Instances, LineUp, Meet, Pins, SiteCandidate, instances_repr, line_up_repr,
    located, meet_repr, pins_repr, resolve_pin_site_filter,
};
use placed::{MatchedGroup, MatchedMember, PlacedChannels};

use crate::stacking::{self, clear_of_arrays, own_spaces, reached};
use crate::{Error, Result, matched, seams};

/// What the placement is given of the blocks that rows of cells place: the
/// layout's module's instances, by name; the cells that each block's own
/// layout drew, by the module that they lay out (`Library.top`), the first
/// given of each; the modules of which two different Libraries are given
/// (`differing`), which a row of cells that places one refuses, as a layout
/// holds one cell of a name, and no other; the modules of the blocks, and
/// of those that they place, by name; and the subcells of the layout's own
/// stick diagram, by the name of the instance that places each
/// ([`Subcell`]), whose instance, cell and module the request's are among
/// those (`messages::subcells_of`).
#[derive(Clone, Copy)]
pub struct Children<'a> {
    pub instances: &'a BTreeMap<String, Instance>,
    pub cells: &'a BTreeMap<String, Library>,
    pub differing: &'a BTreeSet<String>,
    pub modules: &'a BTreeMap<String, Module>,
    pub subcells: &'a BTreeMap<String, Subcell>,
    /// Resolved checked `PhysicalInterface`s of placed direct child instances,
    /// keyed by schematic instance name (`PlaceRequest.child_interfaces`).
    pub child_interfaces: Option<&'a BTreeMap<String, PhysicalInterface>>,
}

/// Why a subcell that has an axis of its own, or that draws a member of a
/// pair of the schematic's, stands alone in its row ([`Subcell::alone`]),
/// after "the subcell <name> ", in the words that the rows' crate and
/// `Layout` refuse a row of cells that places one among other cells by.
pub const ALONE: &str = "stands among other cells of the row: a subcell with an axis of its own, or one that draws a member of a pair of the schematic's, stands alone in its row, its call the row's whole pattern, as the row's centring would move its axis off the row's, or its place against the block's axis, on which the pair's symmetry rests";

/// Why a subcell that draws a pair of the schematic's isn't turned a
/// quarter, after "the subcell <name> is turned <turn>, ", in the words
/// that the rows' crate and the front end refuse it by: it stands with its
/// axis on the row's, about which it mirrors the pair, and which a quarter
/// turn would lay across, as a lone cell of a block with pairs then stands
/// by its box's middle. A subcell with an axis and no pair isn't refused
/// so: the axis of its row `M0 | M0` mirrors nothing of the schematic's.
pub const PAIRED_TURN: &str = "but draws a pair of the schematic's about its axis: a quarter turn would lay its vertical axis across the row's or its horizontal axis upright, where the block's pairs and its fill are mirrored about those axes, so turn it 180, or not at all";

/// What a row of cells reads of a subcell beside its cell
/// (stick_format.md, "Subcells"; rows/placement.proto, `Subcell`): the nets
/// that cross its cut, its part's ports, which its pins are of; whether
/// its cell has an axis of its own, at its x = 0, which its rows align on,
/// as its part says (`Part.axis`), where a block's cell has one if its
/// module declares pairs ([`declares_pairs`]); whether it draws a pair
/// that the schematic declares, symmetric or mirrored, both of whose
/// members it owns ([`declared_pairs`]), which its axis mirrors
/// ([`PAIRED_TURN`]); and whether it draws a member of such a pair, one or
/// both, which makes it stand alone in its row ([`Subcell::alone`]). A
/// subcell is transparent: its shapes' nets are the layout's own,
/// unprefixed, and the blocks that it places stand at their own paths
/// ([`own`]).
pub struct Subcell {
    pub ports: BTreeSet<String>,
    pub axis: bool,
    pub paired: bool,
    pub member: bool,
    /// Resolved private `PhysicalInterface` when the subcell authored an
    /// explicit `interface(...)`; `None` for legacy subcells.
    pub interface: Option<PhysicalInterface>,
}

impl Subcell {
    /// Whether it stands alone in its row of cells ([`ALONE`]): where it
    /// has an axis of its own, which the row's centring among other cells
    /// would move off the row's; or where it draws a member of a pair of
    /// the schematic's, as a subcell that draws one member, whose image
    /// another cut draws, is placed against the block's axis by its row,
    /// which the pair's symmetry rests on, and centring among other cells
    /// would decide that place silently. One that draws both members has an
    /// axis, as the cut rules hold it (crate `cuts`). Any other stands among
    /// a row's cells as a child block's cell does: a script's array of
    /// subcells (procedural_layouts.md, "Subcells"); a diagram's front end
    /// places a subcell alone whatever it draws.
    pub fn alone(&self) -> bool {
        self.axis || self.member
    }
}

/// A placed cell's pin: its port, its metal where the row puts it on the
/// layout's net that the instance joins the port to, whether it is a rail,
/// spanning the cell from its left edge to its right in the cell's own
/// coordinates, whether that rail runs bottom to top where the row puts
/// it, after a quarter turn (`upright`), whatever its metal's shape, and
/// the cuts that no via of the routing may draw on its metal or on metal
/// of its layer joined to it, each with why ([`no_cuts`]), which the row
/// gives where its cells stand ([`bounded`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub port: String,
    pub shape: Shape,
    pub rail: bool,
    pub upright: bool,
    pub no_cuts: Vec<(String, String)>,
    /// The drawing of the cell's that drew the pin, its path in the cell,
    /// where the cell passes another drawing's pin on (cell.proto's
    /// `Pin.scope`); "" for the cell's own.
    pub scope: String,
    /// Site key on a checked child interface (`""` for single unnamed site or
    /// unchecked/legacy pin projection).
    pub site_key: String,
    /// Whether this pin is an optional site (excluded from default contact sets).
    pub optional_site: bool,
    /// Exact canonical region in parent coordinates for a checked child site.
    pub site_region: Option<Region>,
    /// Transformed straight-conductor orientation for a checked child site.
    pub site_orientation: Axis,
    /// Transformed designated-conductor strip rectangle in parent coordinates
    /// when `Site.designated` is set.
    pub site_designated_rect: Option<Rect>,
    /// Transformed designated-conductor orientation in parent coordinates when
    /// `Site.designated` is set.
    pub site_designated_orientation: Axis,
    /// Transformed mating and continuation ends of `Site.designated` in parent
    /// coordinates.
    pub site_mating_ends: Vec<MatingEnd>,
    /// Direct schematic child `SiteOrigin`s carried by this placed site.
    pub site_origins: Vec<SiteOrigin>,
    /// True iff this pin was projected from a checked `PhysicalInterface`.
    pub checked_site: bool,
}

/// One placed landmark of a checked child instance, transformed into row
/// coordinates in exact signed quarter-nanometers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedLandmark {
    pub name: String,
    pub axis: Axis,
    pub coordinate_quarter_nm: i64,
}

/// Authored port metadata of a placed checked child instance or private subcell.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedPort {
    pub name: String,
    pub net: String,
    pub single_unnamed_site: bool,
    pub site_keys: Vec<String>,
    pub whole_forward: Option<WholeForwardRequirement>,
}

/// Checked physical interface metadata carried alongside a placed child cell or
/// private subcell.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedInstanceInfo {
    pub instance: String,
    pub cell: String,
    pub is_subcell: bool,
    pub landmarks: Vec<PlacedLandmark>,
    pub ports: Vec<PlacedPort>,
}

impl PlacedInstanceInfo {
    /// Shifts every transformed landmark by `(dx, dy)` in integer nm.
    pub fn moved(&self, dx: i64, dy: i64) -> PlacedInstanceInfo {
        let landmarks = self
            .landmarks
            .iter()
            .map(|lm| {
                let delta = match lm.axis {
                    Axis::AXIS_HORIZONTAL => i128::from(dy) * 4,
                    Axis::AXIS_VERTICAL => i128::from(dx) * 4,
                    Axis::AXIS_UNSPECIFIED => 0,
                };
                let shifted = i128::from(lm.coordinate_quarter_nm) + delta;
                PlacedLandmark {
                    name: lm.name.clone(),
                    axis: lm.axis,
                    coordinate_quarter_nm: i64::try_from(shifted)
                        .expect("shifted landmark coordinate within 64-bit quarter-nm"),
                }
            })
            .collect();
        PlacedInstanceInfo {
            landmarks,
            ..self.clone()
        }
    }
}

/// A placed cell's shape on a layer that a row reads its cells' own shapes
/// on ([`object_layers`]: `m1` to `m5` and the cuts between them), where
/// the row puts it, on the
/// layout's net, and the space that other shapes on its layer keep from it
/// (`spacing::obstacles_of`): its layer's drawn space, a wide metal's at
/// its width, or a MIM capacitor's bottom plate's; a wide metal's where it
/// is of a piece of wide metal ([`stacking::wide_metal`]), as a stub of a
/// wide plate is, or of one exactly as wide as sky130A's rule; and a bottom
/// plate's on the bottom plate's metal of a cell that draws a top plate, a
/// strip beside the plate's too; the space that the routing's shapes of
/// its own net keep from it, which the decks ask whatever the nets, a
/// bottom plate's among them, without Ledare's relaxed space (`net_space`,
/// [`stacking::own_net_spaces`]); and the other layers of the routing that
/// its object stands for, each with its space of its own there (`also`,
/// [`open_also`]), which the row gives where its cells stand ([`bounded`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub shape: Shape,
    pub space: i64,
    pub net_space: i64,
    pub also: Vec<(String, i64)>,
}

/// An edge of a cell's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    /// Of a cell's message's edge (circuit.proto's `Port.Edge`), none for
    /// an edge unspecified or unknown.
    fn of(edge: port::Edge) -> Option<Side> {
        match edge {
            port::Edge::TOP => Some(Side::Top),
            port::Edge::BOTTOM => Some(Side::Bottom),
            port::Edge::LEFT => Some(Side::Left),
            port::Edge::RIGHT => Some(Side::Right),
            _ => None,
        }
    }

    /// The circuit proto edge corresponding to this side.
    fn to_edge(self) -> port::Edge {
        match self {
            Side::Top => port::Edge::TOP,
            Side::Bottom => port::Edge::BOTTOM,
            Side::Left => port::Edge::LEFT,
            Side::Right => port::Edge::RIGHT,
        }
    }

    /// The edge, of a cell's own box, where `transform` puts it, by its
    /// outward normal: cell.proto's mirror, about the x axis, takes the top
    /// to the bottom, and its turn counterclockwise then the right to the
    /// top by a quarter, as [`Transform::rect`] moves the cell's points.
    pub fn placed(self, transform: &Transform) -> Side {
        let (x, y) = match self {
            Side::Right => (1, 0),
            Side::Top => (0, 1),
            Side::Left => (-1, 0),
            Side::Bottom => (0, -1),
        };
        let y = if transform.mirror { -y } else { y };
        let (x, y) = match transform.rotation.rem_euclid(360) {
            90 => (-y, x),
            180 => (-x, -y),
            270 => (y, -x),
            _ => (x, y),
        };
        match (x, y) {
            (1, 0) => Side::Right,
            (0, 1) => Side::Top,
            (-1, 0) => Side::Left,
            _ => Side::Bottom,
        }
    }
}

/// A cell of a row of cells as placed: its instance, its cell (its
/// module's name), its placement, its box, its pins in its cell's order,
/// its shapes at every depth on the layout's nets, in the order of its
/// cell's shapes and placements, those on the layers that a row reads its
/// cells' own shapes on ([`object_layers`]), in that order; and the edges of its box, where it stands, at which
/// its cell states that it abuts its neighbours (`Geometry.abutting`, its
/// own edges where its placement puts them), at which a neighbour that
/// abuts it too stands edge to edge with it; and the `exclude_fill` group
/// of its instance, by its index among the layout's (`fill_groups`), whose
/// cells' fill markers the layout merges over the gaps between them; and
/// the records of the blocks that it holds, at any depth, where they stand
/// ([`crate::matched`]): their matched groups that a lowering holds, each
/// member's row unnamed until the row names it, and their channels by
/// provenance, by the cell that holds them, unsorted.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub instance: String,
    pub cell: String,
    pub transform: Transform,
    pub bbox: Rect,
    pub pins: Vec<Pin>,
    pub shapes: Vec<Shape>,
    pub open: Vec<Open>,
    pub abutting: BTreeSet<Side>,
    pub fill: Option<usize>,
    pub matched: Vec<MatchedGroup>,
    pub channels: Vec<PlacedChannels>,
    pub interface_info: Option<PlacedInstanceInfo>,
    pub subcell_twice_axis_y: Option<i64>,
}

impl Placed {
    /// Moved by (dx, dy), everything of it.
    fn moved(&self, dx: i64, dy: i64) -> Placed {
        let shift = Transform {
            x: dx,
            y: dy,
            rotation: 0,
            mirror: false,
        };
        Placed {
            transform: self.transform.moved(dx, dy),
            bbox: self.bbox.moved(dx, dy),
            pins: self
                .pins
                .iter()
                .map(|p| Pin {
                    shape: moved(&p.shape, dx, dy),
                    site_region: p.site_region.as_ref().map(|r| {
                        r.transform(&shift)
                            .expect("shifted site region within 64-bit nm")
                    }),
                    site_designated_rect: p.site_designated_rect.map(|r| r.moved(dx, dy)),
                    ..p.clone()
                })
                .collect(),
            shapes: self.shapes.iter().map(|s| moved(s, dx, dy)).collect(),
            open: self
                .open
                .iter()
                .map(|o| Open {
                    shape: moved(&o.shape, dx, dy),
                    ..o.clone()
                })
                .collect(),
            matched: matched_moved(&self.matched, &|r: &Rect| r.moved(dx, dy)),
            channels: channels_moved(&self.channels, &|r: &Rect| r.moved(dx, dy)),
            interface_info: self.interface_info.as_ref().map(|info| info.moved(dx, dy)),
            subcell_twice_axis_y: self.subcell_twice_axis_y.map(|t| t + 2 * dy),
            ..self.clone()
        }
    }

    /// Moved `dx` across, refused, a `RowsError`, where its box would stand
    /// past [`stacking::REACH`].
    fn across(&self, dx: i64) -> Result<Placed> {
        for edge in [self.bbox.x0, self.bbox.x1] {
            reached(i128::from(edge) + i128::from(dx), "a cell's edge")?;
        }
        Ok(self.moved(dx, 0))
    }
}

/// `groups` with every member's channel where `place` puts it.
pub fn matched_moved(groups: &[MatchedGroup], place: &dyn Fn(&Rect) -> Rect) -> Vec<MatchedGroup> {
    groups
        .iter()
        .map(|g| MatchedGroup {
            held: g
                .held
                .iter()
                .map(|m| MatchedMember {
                    channels: m.channels.iter().map(place).collect(),
                    ..m.clone()
                })
                .collect(),
            ..g.clone()
        })
        .collect()
}

/// `found` with every channel where `place` puts it.
pub fn channels_moved(
    found: &[PlacedChannels],
    place: &dyn Fn(&Rect) -> Rect,
) -> Vec<PlacedChannels> {
    found
        .iter()
        .map(|c| PlacedChannels {
            channels: c.channels.iter().map(place).collect(),
            ..c.clone()
        })
        .collect()
}

/// A row of cells as placed: its cells, left to right, whether it is a
/// lone cell standing with its own axis on the row's (`axis`), which no
/// meet or line-up moves, the layers that its bound stands for ([`bound_stands`]),
/// the spaces that its bound keeps from the routing's shapes, by the
/// routing's layer, a metal or a cut ([`bound_spaces`]), and the spaces
/// between a layer that its cells draw and one of the routing that the
/// seam asks more of than the rules ([`crosses`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub cells: Vec<Placed>,
    pub axis: bool,
    pub layers: Vec<String>,
    pub bound_spaces: Vec<(String, i64)>,
    pub crosses: Vec<(String, String, i64)>,
}

/// A part of a row of cells' metal of one of its pins that a meet joins
/// ([`pin_metal`]): the shape, the meets that join it, and the space that
/// other shapes of its layer keep from it (`spacing::obstacles_of`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub shape: Shape,
    pub meets: BTreeSet<usize>,
    pub space: i64,
}

/// Of `cell`'s shapes, each one's meets, of `pins`', whose pins hold it as
/// their metal, empty where none does: a shape on a pin's layer and net
/// that the pin overlaps, and every shape of that layer and net merged with
/// one ([`stacking::pieces`]), touching or overlapping it, as the decks
/// merge them into one conductor, such as the strips that the cell's own
/// lowering draws beside a line that it widens under gf180mcuD's G13, a
/// CDAC's top-plate column 280 nm wide and its pin to 310 nm. So the
/// metal that the meet joins is all of the pin's conductor on its layer,
/// whose notches the meet's own check finds ([`seam`]).
fn pin_metal(cell: &Placed, pins: &[(Shape, Vec<Rect>, BTreeSet<usize>)]) -> Vec<BTreeSet<usize>> {
    let mut found = vec![BTreeSet::new(); cell.shapes.len()];
    for (p, seeds, at) in pins {
        let on: Vec<usize> = (0..cell.shapes.len())
            .filter(|&i| cell.shapes[i].layer == p.layer && cell.shapes[i].net == p.net)
            .collect();
        let rects: Vec<Rect> = on.iter().map(|&i| cell.shapes[i].rect).collect();
        let piece = stacking::pieces(&rects);
        let held: BTreeSet<usize> = (0..on.len())
            .filter(|&k| seeds.iter().any(|seed| rects[k].overlaps(seed)))
            .map(|k| piece[k])
            .collect();
        for (k, &i) in on.iter().enumerate() {
            if held.contains(&piece[k]) {
                found[i].extend(at.iter().copied());
            }
        }
    }
    found
}

impl Drawn {
    /// Moved by (dx, dy), everything of it.
    pub fn moved(&self, dx: i64, dy: i64) -> Drawn {
        Drawn {
            cells: self.cells.iter().map(|c| c.moved(dx, dy)).collect(),
            axis: self.axis,
            layers: self.layers.clone(),
            bound_spaces: self.bound_spaces.clone(),
            crosses: self.crosses.clone(),
        }
    }

    /// The box of its cells' boxes.
    pub fn bbox(&self) -> Result<Rect> {
        Ok(devices::bounding(self.cells.iter().map(|c| c.bbox))?)
    }

    /// Every shape of its cells, at every depth, cell by cell, left to
    /// right.
    pub fn shapes(&self) -> Vec<Shape> {
        self.cells
            .iter()
            .flat_map(|c| c.shapes.iter().cloned())
            .collect()
    }

    /// The row's shapes as the stacking reads them ([`stacking::Cells`]),
    /// with `meets`' pins of it, each by its meet's index: every shape of
    /// its cells; its box; by the index of each shape of a pin's metal
    /// ([`pin_metal`]), its meets, which join it; and by the index of each
    /// fill marker of a cell of an `exclude_fill` group, on `tech`'s rules,
    /// its group ([`Placed::fill`]). So a meet's exception from the rules is
    /// its pins' conductors' metal alone, a group's its markers', and the
    /// rest of the row's shapes keep their spaces from the other row.
    pub fn stacked(&self, tech: &Tech, meets: &[(usize, Vec<PinAt>)]) -> Result<stacking::Cells> {
        let mut shapes = Vec::new();
        let mut joins: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        let mut fills: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, cell) in self.cells.iter().enumerate() {
            let metal = pin_metal(cell, &met_pins(cell, k, meets));
            let tags = fill_tags(tech, &[cell]);
            for ((s, at), tag) in cell.shapes.iter().zip(metal).zip(tags) {
                if !at.is_empty() {
                    joins.insert(shapes.len(), at);
                }
                if let Some(group) = tag {
                    fills.insert(shapes.len(), group);
                }
                shapes.push(s.clone());
            }
        }
        let boxes = self
            .cells
            .iter()
            .map(|c| stacking::CellBox {
                bbox: c.bbox,
                top: c.abutting.contains(&Side::Top),
                bottom: c.abutting.contains(&Side::Bottom),
                shapes: c.shapes.clone(),
            })
            .collect();
        Ok(stacking::Cells {
            shapes,
            bbox: self.bbox()?,
            joins,
            fills,
            boxes,
        })
    }

    /// Its metal of `meets`' pins of it, each by its meet's index: each
    /// shape of a pin's metal ([`pin_metal`]), with its meets and its space,
    /// which the seam's check reads where the rows stand.
    pub fn parts(
        &self,
        tech: &Tech,
        least: LeastRows,
        meets: &[(usize, Vec<PinAt>)],
    ) -> Result<Vec<Part>> {
        let mut found = Vec::new();
        for (k, cell) in self.cells.iter().enumerate() {
            let pins = met_pins(cell, k, meets);
            if pins.is_empty() {
                continue;
            }
            let metal = pin_metal(cell, &pins);
            let spaces = spacing::obstacles_of(tech, &spacing_shapes(&cell.shapes), least)?;
            for ((s, o), at) in cell.shapes.iter().zip(&spaces).zip(metal) {
                if !at.is_empty() {
                    found.push(Part {
                        shape: s.clone(),
                        meets: at,
                        space: o.space,
                    });
                }
            }
        }
        Ok(found)
    }

    /// Its pin `at`.
    pub fn pin(&self, at: PinAt) -> &Pin {
        &self.cells[at.cell].pins[at.pin]
    }
}

/// How one layer's metal of a meet's pins stands where the two rows
/// meet, merged ([`seam`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seam {
    /// The two rows' metal joins, by a stretch of edge or by sharing area,
    /// and no gap under the space stands between them.
    Joined,
    /// A gap under the space between the two rows' metal, which nothing of
    /// either fills: a rectangle of each beside it, as given, the square of
    /// their distance, 0 where they meet at a corner alone, and the space.
    Gap {
        first: Rect,
        second: Rect,
        squared: u128,
        space: i64,
    },
    /// The two rows' metal doesn't join, and no gap under the space stands
    /// between them.
    Apart,
    /// The two rows' metal joins, but over a stretch of edge shorter than
    /// the layer's least width, `width`, from `from` to `to`: a neck of the
    /// merged metal between two inner corners.
    Neck {
        from: (i64, i64),
        to: (i64, i64),
        width: i64,
    },
}

/// How `first`'s and `second`'s metal of one layer, the two rows' within
/// a meet's pins, each rectangle with the space that other metal of its
/// layer keeps from it, stands merged, as the decks merge each layer's
/// metal: on the grid of the rectangles' edges, each cell is filled or
/// empty, and a cell of `first`'s and one of `second`'s join where they
/// share a stretch of edge, or where one cell is both's; any other two,
/// nearer than the larger of their spaces, Euclidean, corner to corner
/// too, stand a gap under the space where no filled cell stands in the box
/// of the grid's cells from one to the other but the two themselves (a
/// filled cell there stands nearer one of them, and its own pair says
/// whether a gap is there), and where they meet at a corner alone, the two
/// cells that share that corner with them empty (else it is a piece's
/// inner corner). So a rectangle that another of its side covers adds
/// nothing, and metal that joins at one place but leaves a gap under the
/// space at another, a notch, is a gap. The gaps between a side's own
/// metal are its cells' to keep, as they keep their own rules. The least
/// gap, by its distance, then by where its cells stand. Where the two
/// join and no gap stands, each stretch of edge that a cell of each shares,
/// merged with the stretches beside it on its line, is at least `width`,
/// the layer's least, else the shortest is a neck: an m3 bar of each row
/// offset so that they share 100 nm of edge would join in a neck that
/// gf180mcuD's M3.1 refuses at 280. Where one cell is both's, they share
/// area, which no stretch measures.
pub fn seam(first: &[(Rect, i64)], second: &[(Rect, i64)], width: i64) -> Seam {
    let edges = |of: &dyn Fn(&Rect) -> [i64; 2]| -> Vec<i64> {
        let mut found: Vec<i64> = first
            .iter()
            .chain(second)
            .flat_map(|(r, _)| of(r))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    };
    let xs = edges(&|r| [r.x0, r.x1]);
    let ys = edges(&|r| [r.y0, r.y1]);
    let (nx, ny) = (xs.len().saturating_sub(1), ys.len().saturating_sub(1));
    let at = |v: &[i64], edge: i64| v.binary_search(&edge).expect("a rectangle's edge");
    // Of each cell, by side, the first rectangle that covers it and the
    // most space of those that do.
    let mut cover: Vec<[Option<(usize, i64)>; 2]> = vec![[None, None]; nx * ny];
    for (side, rects) in [first, second].into_iter().enumerate() {
        for (k, (r, space)) in rects.iter().enumerate() {
            for i in at(&xs, r.x0)..at(&xs, r.x1) {
                for j in at(&ys, r.y0)..at(&ys, r.y1) {
                    let found = &mut cover[i * ny + j][side];
                    *found = Some(found.map_or((k, *space), |(f, s)| (f, s.max(*space))));
                }
            }
        }
    }
    // The filled cells counted from the grid's corner, so that a box of
    // cells is counted at once.
    let mut sums = vec![0_usize; (nx + 1) * (ny + 1)];
    for i in 0..nx {
        for j in 0..ny {
            let filled = usize::from(cover[i * ny + j].iter().any(Option::is_some));
            sums[(i + 1) * (ny + 1) + j + 1] =
                filled + sums[i * (ny + 1) + j + 1] + sums[(i + 1) * (ny + 1) + j]
                    - sums[i * (ny + 1) + j];
        }
    }
    let filled_in = |(i0, i1): (usize, usize), (j0, j1): (usize, usize)| {
        sums[(i1 + 1) * (ny + 1) + j1 + 1] + sums[i0 * (ny + 1) + j0]
            - sums[i0 * (ny + 1) + j1 + 1]
            - sums[(i1 + 1) * (ny + 1) + j0]
    };
    let of = |side: usize| -> Vec<(usize, usize, usize, i64)> {
        (0..nx)
            .flat_map(|i| (0..ny).map(move |j| (i, j)))
            .filter_map(|(i, j)| cover[i * ny + j][side].map(|(k, space)| (i, j, k, space)))
            .collect()
    };
    // The gap between two cells along one axis: 0 where they are of one
    // column or row, or neighbours.
    let apart = |v: &[i64], p: usize, q: usize| -> u128 {
        let (low, high) = (p.min(q), p.max(q));
        if low == high {
            0
        } else {
            (i128::from(v[high]) - i128::from(v[low + 1])).unsigned_abs()
        }
    };
    let mut joined = false;
    // The stretches of edge that a cell of each shares, by the line that
    // they stand on: along y at an x, or along x at a y.
    let mut shared: BTreeMap<(bool, i64), Vec<(i64, i64)>> = BTreeMap::new();
    let mut least: Option<(u128, [usize; 4], Seam)> = None;
    let theirs = of(1);
    for (i, j, a, space_a) in of(0) {
        for &(k, l, b, space_b) in &theirs {
            let (di, dj) = (i.abs_diff(k), j.abs_diff(l));
            if di + dj <= 1 {
                joined = true;
                if di == 1 {
                    shared
                        .entry((true, xs[i.max(k)]))
                        .or_default()
                        .push((ys[j], ys[j + 1]));
                } else if dj == 1 {
                    shared
                        .entry((false, ys[j.max(l)]))
                        .or_default()
                        .push((xs[i], xs[i + 1]));
                }
                continue;
            }
            let (dx, dy) = (apart(&xs, i, k), apart(&ys, j, l));
            let Some(squared) = dx
                .checked_mul(dx)
                .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))
            else {
                continue;
            };
            let space = space_a.max(space_b);
            if squared >= u128::from(space.unsigned_abs()).pow(2) {
                continue;
            }
            if filled_in((i.min(k), i.max(k)), (j.min(l), j.max(l))) > 2 {
                continue;
            }
            let key = (squared, [j.min(l), i.min(k), j.max(l), i.max(k)]);
            if least.as_ref().is_none_or(|(s, k, _)| key < (*s, *k)) {
                let gap = Seam::Gap {
                    first: first[a].0,
                    second: second[b].0,
                    squared,
                    space,
                };
                least = Some((key.0, key.1, gap));
            }
        }
    }
    if let Some((_, _, gap)) = least {
        return gap;
    }
    if !joined {
        return Seam::Apart;
    }
    // The shortest merged stretch under the width.
    let mut neck: Option<(i64, Seam)> = None;
    for ((upright, at), mut stretches) in shared {
        stretches.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (from, to) in stretches {
            match merged.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        for (from, to) in merged {
            let length = to - from;
            if length >= width || neck.as_ref().is_some_and(|(l, _)| *l <= length) {
                continue;
            }
            let (from, to) = if upright {
                ((at, from), (at, to))
            } else {
                ((from, at), (to, at))
            };
            neck = Some((length, Seam::Neck { from, to, width }));
        }
    }
    neck.map_or(Seam::Joined, |(_, found)| found)
}

/// Of the two rows' metal of a meet's pins, `first`'s and `second`'s,
/// the first of `layers`, the meet's pins' layers, by name, on which it
/// doesn't join where the rows meet, merged on that layer alone
/// ([`seam`]), its least width `tech`'s, and how it stands there: a layer
/// on which only one row, or neither, has such metal joins nothing, as pins
/// that no metal backs join nothing by touching. Metal of two layers keeps
/// no space between them.
pub fn unjoined(
    tech: &Tech,
    first: &[Part],
    second: &[Part],
    layers: &BTreeSet<String>,
) -> Option<(String, Seam)> {
    let layers: BTreeSet<&str> = layers
        .iter()
        .map(String::as_str)
        .chain(first.iter().chain(second).map(|p| p.shape.layer.as_str()))
        .collect();
    layers.into_iter().find_map(|layer| {
        let on = |parts: &[Part]| -> Vec<(Rect, i64)> {
            parts
                .iter()
                .filter(|p| p.shape.layer == layer)
                .map(|p| (p.shape.rect, p.space))
                .collect()
        };
        let width = tech.layer(layer).map_or(0, |l| l.min_width_nm);
        match seam(&on(first), &on(second), width) {
            Seam::Joined => None,
            found => Some((layer.to_string(), found)),
        }
    })
}

/// The pins of `cell`, the `k`th of its row, that `meets` name, each with
/// the meets that name it.
fn met_pins(
    cell: &Placed,
    k: usize,
    meets: &[(usize, Vec<PinAt>)],
) -> Vec<(Shape, Vec<Rect>, BTreeSet<usize>)> {
    let mut found: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (m, pins) in meets {
        for at in pins.iter().filter(|at| at.cell == k) {
            found.entry(at.pin).or_default().insert(*m);
        }
    }
    found
        .into_iter()
        .map(|(pin, at)| {
            let p = &cell.pins[pin];
            let seeds = if p.checked_site {
                p.site_region
                    .as_ref()
                    .expect("checked site carries a non-empty canonical region")
                    .rects()
                    .to_vec()
            } else {
                vec![p.shape.rect]
            };
            (p.shape.clone(), seeds, at)
        })
        .collect()
}

/// A pin of a row of cells: its cell's index in the row and its own among
/// that cell's pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PinAt {
    pub cell: usize,
    pub pin: usize,
}

fn moved(shape: &Shape, dx: i64, dy: i64) -> Shape {
    Shape::new(&shape.layer, shape.rect.moved(dx, dy), &shape.net)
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

/// The layers on which a row of cells reads a cell's own shapes, each an
/// object of its layer and net, rather than its bound: the metals that
/// blocks route on (`LayoutRules.metals`, `m1` to `m5` on both PDKs), over
/// which a parent routes on any block, its fill giving way under the
/// parent's metal (decisions/layout_library.md, "A placed block's fill
/// gives way to the metal that its placers draw over it, ..."); and each
/// cut of the PDK that joins only layers among them. The one set by which
/// a row of cells' bound stands for the rest ([`bound_layers`]) and its
/// cells' shapes on these are objects, a cut's among them, the same in
/// every cell.
pub fn object_layers(tech: &Tech) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = tech.pdk().layout.metals.iter().cloned().collect();
    let metals = found.clone();
    for cut in &tech.pdk().layout.cuts {
        let mut joined = cut.below.iter().chain(std::iter::once(&cut.above));
        if joined.all(|layer| metals.contains(layer)) {
            found.insert(cut.name.clone());
        }
    }
    found
}

/// How much further `right` must move right, from where it stands, for its
/// cuts to stand clear of `left`'s on each cut layer whose PDK holds the
/// cuts of an array further apart than others (`Cut::array_space_nm`,
/// GF180MCU's V*.2b), where the two sides' cuts would join across the seam,
/// as they stand, into a cluster that the PDK reads as an array (the gate
/// of [`stacking::array_pass`], whose single pass this is): further apart
/// than the reach at which its decks join two cuts into one cluster
/// (`array_reach_nm`), corner to corner
/// too, by a grid step, so that no cut of one cell joins a cluster of
/// another's; at least the array's space where the descriptor gives no
/// reach. Holding the array's space alone across the seam isn't enough: a
/// cluster of cuts at the ordinary space within the reach of another cell's
/// array joins it, and its cuts are then held to the array's space. Where
/// the cuts that would join are too few, or span too little either way, to
/// make an array, the ordinary space holds, which `spacing::clearance` keeps.
/// 0 where no cut asks for more; refused past [`crate::stacking::REACH`].
pub fn array_clearance(tech: &Tech, left: &[Shape], right: &[Shape]) -> Result<i64> {
    stacking::array_pass(tech, left, right, false, true)
}

/// The placement that mirrors a cell left to right where `mirrored`, then
/// turns it counterclockwise by `turn` degrees, at the origin: of
/// cell.proto's, which mirrors about the x axis and then turns, a mirror
/// left to right is the mirror with a turn of 180 more.
pub fn oriented(mirrored: bool, turn: i64) -> Transform {
    let turn = if mirrored { turn + 180 } else { turn };
    Transform {
        x: 0,
        y: 0,
        rotation: i32::try_from(turn.rem_euclid(360)).expect("a turn within 360"),
        mirror: mirrored,
    }
}

struct OwnPin {
    port: String,
    shape: Shape,
    scope: String,
    site_key: String,
    optional_site: bool,
    site_region: Option<Region>,
    site_orientation: Axis,
    site_designated_rect: Option<Rect>,
    site_designated_orientation: Axis,
    site_mating_ends: Vec<MatingEnd>,
    site_origins: Vec<SiteOrigin>,
    checked_site: bool,
}

/// A cell of the row in its own coordinates, its module's name, its shapes
/// at every depth on the layout's nets, its pins with their ports and the
/// drawings that drew them (cell.proto's `Pin.scope`) and its box; and the records
/// of the blocks that it holds ([`crate::matched`]), in its coordinates.
struct Own {
    cell: String,
    shapes: Vec<Shape>,
    pins: Vec<OwnPin>,
    bbox: Rect,
    abutting: BTreeSet<Side>,
    matched: Vec<MatchedGroup>,
    channels: Vec<PlacedChannels>,
    has_checked_interface: bool,
    is_subcell: bool,
    own_landmarks: Vec<PlacedLandmark>,
    own_ports: Vec<PlacedPort>,
    subcell_twice_axis_y: Option<i64>,
}

/// A rectangle of a cell's message, or what is wrong with it: unset or
/// empty.
fn rect_of(
    found: &buffa::MessageField<
        cell_rust_proto::ledare::Rect,
        buffa::Inline<cell_rust_proto::ledare::Rect>,
    >,
    what: &str,
) -> std::result::Result<Rect, String> {
    let r = found.as_option().cloned().unwrap_or_default();
    Rect::checked(r.x0, r.y0, r.x1, r.y1).map_err(|empty| format!("{what}: {empty}"))
}

/// A placement's turn as a cell's message holds it, or what is wrong with
/// it: none of the four.
fn turn_of(rotation: i32, what: &str) -> std::result::Result<i32, String> {
    if [0, 90, 180, 270].contains(&rotation) {
        return Ok(rotation);
    }
    Err(format!(
        "{what} is turned by {rotation} degrees, not 0, 90, 180 or 270"
    ))
}

/// What [`flat`] reads beside a cell: the cells, the modules, and the
/// cells that place the one that it reads, in turn, which it may not
/// place again; and, where it records them, the records of the blocks
/// that it reads ([`crate::matched`]), with the PDK's MOSFET classes, which
/// their fingers are held to.
struct Flattening<'a> {
    library: &'a Library,
    modules: &'a BTreeMap<String, Module>,
    path: Vec<String>,
    shapes: Vec<Shape>,
    rects: Vec<Rect>,
    records: Option<(matched::Records, fingers::Classes<'a>)>,
}

/// A cell that [`flat`]'s walk reads, with how its placer placed it: the
/// placement's transform, its instance's connections by port and the
/// placement's name, none of the walk's top cell; its module's instances;
/// and the next of its placements to read. Its block is the walk's while it
/// reads the cell ([`Walk::entered`]).
struct Level<'a> {
    name: &'a str,
    geometry: &'a cell_rust_proto::ledare::Geometry,
    from: Option<(Transform, BTreeMap<&'a str, &'a str>, &'a str)>,
    instances: BTreeMap<&'a str, &'a Instance>,
    next: usize,
}

/// Where the walk's top cell puts `r`, a rectangle of the deepest of
/// `levels`: each level's placement in its placer, the deepest's first,
/// then the top's `place`, as each placer's placement composes with its
/// own.
fn placed_at(levels: &[Level<'_>], place: &dyn Fn(&Rect) -> Rect, r: &Rect) -> Rect {
    let mut at = *r;
    for (transform, _, _) in levels.iter().rev().filter_map(|l| l.from.as_ref()) {
        at = transform.rect(&at);
    }
    place(&at)
}

/// The net that the walk's top cell names its own `n`, a net of the
/// deepest of `levels`: through each level's instance's connections, the
/// deepest's first, a port that none connects the placement's own,
/// `<placement>/<net>`, then the top's `net`.
fn net_at(levels: &[Level<'_>], net: &dyn Fn(&str) -> String, n: &str) -> String {
    // A connection's net borrowed, a private net's name alone made.
    let mut name = std::borrow::Cow::Borrowed(n);
    for (_, connections, placement) in levels.iter().rev().filter_map(|l| l.from.as_ref()) {
        name = match connections.get(name.as_ref()) {
            Some(outer) => std::borrow::Cow::Borrowed(*outer),
            None => std::borrow::Cow::Owned(format!("{placement}/{name}")),
        };
    }
    net(&name)
}

/// The shapes of cell `name` of the library and of the cells that it
/// places, at every depth, where `place` puts each, each on the net that
/// `net` names its own by; and the rectangles of its box, its shapes' and
/// its pins'; or what is wrong with them. The cell is block `block`'s, or,
/// where it is none, a subcell's own drawing's, which is the layout's own:
/// where `found` records, each block's records, of its own shapes, as
/// [`matched::record`] makes them, each block that a cell places
/// [`matched::Block::inside`] that cell's. Each cell is read before the
/// cells that it places, in their order, on a stack of the walk's own
/// rather than the thread's, so that a cell nested however deep is read
/// (decisions/layout_library.md).
fn flat(
    found: &mut Flattening<'_>,
    name: &str,
    place: &dyn Fn(&Rect) -> Rect,
    net: &dyn Fn(&str) -> String,
    block: Option<&matched::Block>,
) -> std::result::Result<(), String> {
    let mut levels: Vec<Level<'_>> = Vec::new();
    // The library's cells by name, the first of each name, as a search of
    // them finds it, and the cells on the path, each found once a level.
    let mut cells: HashMap<&str, &cell_rust_proto::ledare::Cell> = HashMap::new();
    for c in &found.library.cells {
        cells.entry(c.name.as_str()).or_insert(c);
    }
    let mut walk = Walk {
        cells,
        active: found.path.iter().cloned().collect(),
        block: block.cloned(),
        lengths: Vec::new(),
    };
    let top = Entered { name, from: None };
    enter(found, &mut walk, &mut levels, top, place, net)?;
    while let Some(level) = levels.last_mut() {
        let Some(p) = level.geometry.placements.get(level.next) else {
            if levels.pop().is_some_and(|l| l.from.is_some()) {
                walk.left();
            }
            if let Some(left) = found.path.pop() {
                walk.active.remove(&left);
            }
            continue;
        };
        level.next += 1;
        let cell = level.name;
        let Some(instance) = level.instances.get(p.name.as_str()) else {
            return Err(format!(
                "its cell {cell} places {}, which is no instance of its module",
                quoted(&p.name)
            ));
        };
        let inner = Transform {
            x: p.x,
            y: p.y,
            rotation: turn_of(p.rotation, &format!("{cell}'s {}", p.name))?,
            mirror: p.mirror,
        };
        let connections: BTreeMap<&str, &str> = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let entered = Entered {
            name: p.cell.as_str(),
            from: Some((inner, connections, p.name.as_str())),
        };
        walk.entered(&p.name);
        enter(found, &mut walk, &mut levels, entered, place, net)?;
    }
    Ok(())
}

/// What [`flat`]'s walk looks its cells up by: the library's cells by name,
/// and the names on the path, which a cell may not place again.
struct Walk<'a> {
    cells: HashMap<&'a str, &'a cell_rust_proto::ledare::Cell>,
    active: HashSet<String>,
    block: Option<matched::Block>,
    lengths: Vec<Option<usize>>,
}

impl Walk<'_> {
    /// The block of the cell that the walk enters as `name`: of the block
    /// of the cell that places it, inside it
    /// ([`matched::Block::inside`]), its path grown by the name; the path's
    /// length before kept, so that [`Walk::left`] cuts it back, each block's
    /// path made once rather than kept at every level.
    fn entered(&mut self, name: &str) {
        match self.block.as_mut() {
            Some(block) => {
                self.lengths.push(Some(block.path.len()));
                block.path.push('/');
                block.path.push_str(name);
            }
            None => {
                self.lengths.push(None);
                self.block = Some(matched::Block::placed(name));
            }
        }
    }

    /// The block of the cell that placed the one that the walk leaves.
    fn left(&mut self) {
        match self.lengths.pop() {
            Some(Some(length)) => {
                if let Some(block) = self.block.as_mut() {
                    block.path.truncate(length);
                }
            }
            Some(None) => self.block = None,
            None => {}
        }
    }
}

/// A cell that [`flat`]'s walk enters: its name, and how its placer placed
/// it.
struct Entered<'a, 'n> {
    name: &'n str,
    from: Option<(Transform, BTreeMap<&'a str, &'a str>, &'a str)>,
}

/// [`flat`]'s reading of the cell `entered` names, a level below the
/// deepest of `levels`: its shapes, where the walk's top cell puts them
/// and on its nets, its block's records, and its pins' rectangles, then
/// its module's instances, which it places; the level pushed on `levels`,
/// and its name on the path; or what is wrong with it.
fn enter<'a>(
    found: &mut Flattening<'a>,
    walk: &mut Walk<'a>,
    levels: &mut Vec<Level<'a>>,
    entered: Entered<'a, '_>,
    place: &dyn Fn(&Rect) -> Rect,
    net: &dyn Fn(&str) -> String,
) -> std::result::Result<(), String> {
    let name = entered.name;
    let library = found.library;
    let Some(cell) = walk.cells.get(name).copied() else {
        return Err(format!(
            "its cells, of {}, hold none named {}",
            library.top,
            quoted(name)
        ));
    };
    let geometry = match &cell.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        Some(cell::Body::ExternalGds(_)) => {
            return Err(format!(
                "its cell {name} is drawn elsewhere, a GDS, whose shapes the rows' placement \
                 doesn't read"
            ));
        }
        None => return Err(format!("its cell {name} has no body")),
    };
    if walk.active.contains(name) {
        return Err(format!(
            "its cell {name} places itself, through {}",
            found.path.join(", ")
        ));
    }
    found.path.push(name.to_string());
    walk.active.insert(name.to_string());
    let name = cell.name.as_str();
    levels.push(Level {
        name,
        geometry,
        from: entered.from,
        instances: BTreeMap::new(),
        next: 0,
    });
    let placed = |r: &Rect| placed_at(levels, place, r);
    let within = |n: &str| net_at(levels, net, n);
    let mut own = Vec::with_capacity(geometry.shapes.len());
    for (k, s) in geometry.shapes.iter().enumerate() {
        let at = rect_of(&s.rect, &format!("{name}'s shapes[{k}]"))?;
        let rect = placed(&at);
        let on = if s.net.is_empty() {
            String::new()
        } else {
            within(&s.net)
        };
        found.shapes.push(Shape::new(&s.layer, rect, &on));
        found.rects.push(rect);
        own.push(matched::Own {
            layer: &s.layer,
            rect: at,
            net: &s.net,
        });
    }
    if let (Some(block), Some((records, classes))) = (walk.block.as_ref(), found.records.as_mut()) {
        let read = matched::Read {
            block,
            cell: name,
            geometry,
            shapes: &own,
            module: found.modules.get(name),
            classes,
        };
        matched::record(records, &read, &placed, &within)?;
    }
    for (k, p) in geometry.pins.iter().enumerate() {
        found
            .rects
            .push(placed(&rect_of(&p.rect, &format!("{name}'s pins[{k}]"))?));
    }
    if !geometry.placements.is_empty() {
        let Some(module) = found.modules.get(name) else {
            return Err(format!(
                "its cell {name} places cells, but the request gives no module {name}, whose \
                 instances' connections their nets are read through"
            ));
        };
        let instances: BTreeMap<&str, &Instance> = match &module.body {
            Some(module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.as_str(), i))
                .collect(),
            _ => BTreeMap::new(),
        };
        if let Some(level) = levels.last_mut() {
            level.instances = instances;
        }
    }
    Ok(())
}

/// The cell of instance `name` of the row, in its own coordinates, or what
/// is wrong with it. A block's private nets, which no connection of its
/// instance joins, are `<name>/<net>`; a subcell's are none, as each net of
/// its cell is the layout's own, and a block that it places has its private
/// nets at its own path, `X1/<net>`, as it would were the layout to place it
/// itself ([`Subcell`]), its pins each on a net that crosses its cut.
fn own(tech: &Tech, children: &Children<'_>, name: &str) -> std::result::Result<Own, String> {
    let instance = &children.instances[name];
    let module = &instance.module;
    if children.differing.contains(module) {
        return Err(format!(
            "the request's cells hold two different Libraries of {name}'s module, {module}, \
             and a layout holds one cell of a name: two different cells are named {module}"
        ));
    }
    let Some(library) = children.cells.get(module) else {
        return Err(format!(
            "no cells are given of {name}'s module, {module}: a row of cells places a block \
             as the cell that the block's own layout drew, given as data and found by its \
             module's name; name the block's target in the parent's `children` \
             (ledare_block), whose layout's cells the build then gives the rows' placement \
             and the drawing"
        ));
    };
    if library.pdk != tech.name() {
        return Err(format!(
            "the cells given of {name}'s module, {module}, are drawn on {}, not on {}",
            quoted(&library.pdk),
            tech.name()
        ));
    }
    let connections: BTreeMap<&str, &str> = instance
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    let subcell = children.subcells.get(name);
    let net = |n: &str| match connections.get(n) {
        Some(outer) => outer.to_string(),
        None if subcell.is_some() => n.to_string(),
        None => format!("{name}/{n}"),
    };
    let mut found = Flattening {
        library,
        modules: children.modules,
        path: Vec::new(),
        shapes: Vec::new(),
        rects: Vec::new(),
        records: Some((
            matched::Records::default(),
            fingers::Classes::of(&tech.pdk().layout),
        )),
    };
    // A block's cell is the block's own drawing; a subcell's is the
    // layout's, and the blocks that it places are their own.
    let block = subcell.is_none().then(|| matched::Block::placed(name));
    flat(&mut found, module, &|r: &Rect| *r, &net, block.as_ref())?;
    let Some(bbox) = Rect::bounding(found.rects.iter().copied()) else {
        return Err(format!("its cell, {module}, draws nothing"));
    };
    let geometry = library
        .cells
        .iter()
        .find_map(|c| match (&c.body, c.name == *module) {
            (Some(cell::Body::Geometry(geometry)), true) => Some(geometry),
            _ => None,
        })
        .expect("a cell that `flat` read");
    let checked_interface = if let Some(sc) = subcell {
        sc.interface.as_ref()
    } else {
        children
            .child_interfaces
            .and_then(|map| map.get(name))
            .filter(|iface| !iface.identity.as_option().is_none_or(|id| id.unchecked))
    };

    let mut abutting: BTreeSet<Side> = geometry
        .abutting
        .iter()
        .filter_map(|e| e.as_known().and_then(Side::of))
        .collect();

    let (pins, has_checked_interface, own_landmarks, own_ports) = if let Some(iface) =
        checked_interface
    {
        for g in &iface.guarantees {
            if let Some(guarantee::Kind::Abutment(abut)) = &g.kind {
                for edge in &abut.edges {
                    if let Some(side) = edge.as_known().and_then(Side::of) {
                        abutting.insert(side);
                    }
                }
            }
        }
        let mut whole_forwards_by_port: BTreeMap<&str, WholeForwardRequirement> = BTreeMap::new();
        for req in &iface.requirements {
            if let Some(requirement::Kind::WholeForward(wf)) = &req.kind {
                whole_forwards_by_port.insert(req.port.as_str(), (**wf).clone());
            }
        }
        let mut pins = Vec::new();
        let mut own_ports = Vec::with_capacity(iface.ports.len());
        for port in &iface.ports {
            let outer = net(&port.name);
            let mut site_keys = Vec::with_capacity(port.sites.len());
            for site in &port.sites {
                let Some(proto_region) = site.region.as_option() else {
                    return Err(format!(
                        "its physical interface port {} site {} has no region",
                        quoted(&port.name),
                        quoted(&site.key)
                    ));
                };
                let region = Region::from_proto_normalized(proto_region).map_err(|e| {
                    format!(
                        "its physical interface port {} site {} has an invalid region: {e}",
                        quoted(&port.name),
                        quoted(&site.key)
                    )
                })?;
                let bounds = region.bounds().ok_or_else(|| {
                    format!(
                        "its physical interface port {} site {} has an empty region",
                        quoted(&port.name),
                        quoted(&site.key)
                    )
                })?;
                let orientation = site
                    .straight_orientation
                    .as_known()
                    .unwrap_or(Axis::AXIS_UNSPECIFIED);
                let (designated_rect, designated_orientation, mating_ends) =
                    if let Some(des) = site.designated.as_option() {
                        if des.x0 >= des.x1 || des.y0 >= des.y1 {
                            return Err(format!(
                                "its physical interface port {} site {} has an empty \
                                     designated conductor",
                                quoted(&port.name),
                                quoted(&site.key)
                            ));
                        }
                        (
                            Some(Rect::new(des.x0, des.y0, des.x1, des.y1)),
                            des.orientation.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED),
                            des.mating_ends.clone(),
                        )
                    } else {
                        (None, Axis::AXIS_UNSPECIFIED, Vec::new())
                    };
                // Recover `Pin.scope` from the underlying drawn `geometry.pins`
                // when every overlapping physical pin on `(port.name, site.layer)`
                // shares one drawing scope (so relaxation/finish scope tracking
                // stays exact across forwarded child pins and private subcells).
                let mut common_scope: Option<&str> = None;
                let mut mixed_scope = false;
                for gp in &geometry.pins {
                    if gp.net != port.name || gp.layer != site.layer {
                        continue;
                    }
                    if let Some(gr) = gp.rect.as_option()
                        && let Ok(pin_rect) = Rect::checked(gr.x0, gr.y0, gr.x1, gr.y1)
                        && region.overlaps_interior_rect(&pin_rect)
                    {
                        match common_scope {
                            None => common_scope = Some(gp.scope.as_str()),
                            Some(prev) if prev == gp.scope.as_str() => {}
                            Some(_) => mixed_scope = true,
                        }
                    }
                }
                let scope = if mixed_scope {
                    String::new()
                } else {
                    common_scope.unwrap_or("").to_string()
                };
                let site_origins = if subcell.is_some() {
                    site.origins.clone()
                } else {
                    vec![SiteOrigin {
                        instance: name.to_string(),
                        port: port.name.clone(),
                        site_key: site.key.clone(),
                        ..Default::default()
                    }]
                };
                site_keys.push(site.key.clone());
                pins.push(OwnPin {
                    port: port.name.clone(),
                    shape: Shape::new(&site.layer, bounds, &outer),
                    scope,
                    site_key: site.key.clone(),
                    optional_site: site.optional_site,
                    site_region: Some(region),
                    site_orientation: orientation,
                    site_designated_rect: designated_rect,
                    site_designated_orientation: designated_orientation,
                    site_mating_ends: mating_ends,
                    site_origins,
                    checked_site: true,
                });
            }
            own_ports.push(PlacedPort {
                name: port.name.clone(),
                net: outer,
                single_unnamed_site: port.single_unnamed_site,
                site_keys,
                whole_forward: whole_forwards_by_port.get(port.name.as_str()).cloned(),
            });
        }
        let mut own_landmarks = Vec::with_capacity(iface.landmarks.len());
        let landmark_limit_q = i128::from(stacking::REACH) * 4;
        for lm in &iface.landmarks {
            let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
            if axis == Axis::AXIS_UNSPECIFIED {
                return Err(format!(
                    "its physical interface landmark {} has an unspecified axis",
                    quoted(&lm.name)
                ));
            }
            if i128::from(lm.coordinate_quarter_nm).abs() > landmark_limit_q {
                return Err(format!(
                    "its physical interface landmark {} coordinate {} quarter-nm exceeds the \
                     placement coordinate limit (±{landmark_limit_q} quarter-nm)",
                    quoted(&lm.name),
                    lm.coordinate_quarter_nm,
                ));
            }
            own_landmarks.push(PlacedLandmark {
                name: lm.name.clone(),
                axis,
                coordinate_quarter_nm: lm.coordinate_quarter_nm,
            });
        }
        (pins, true, own_landmarks, own_ports)
    } else {
        let mut pins = Vec::with_capacity(geometry.pins.len());
        for (k, p) in geometry.pins.iter().enumerate() {
            let Some(outer) = connections.get(p.net.as_str()) else {
                if subcell.is_some() {
                    return Err(format!(
                        "its cell has a pin of {}, which doesn't cross its cut: a subcell's \
                             pins are of the nets that cross it, its part's ports",
                        quoted(&p.net)
                    ));
                }
                return Err(format!(
                    "its cell has a pin of {}, which is no port of its module, {module}",
                    quoted(&p.net)
                ));
            };
            let rect = rect_of(&p.rect, &format!("{module}'s pins[{k}]"))?;
            pins.push(OwnPin {
                port: p.net.clone(),
                shape: Shape::new(&p.layer, rect, outer),
                scope: p.scope.clone(),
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
        (pins, false, Vec::new(), Vec::new())
    };
    if subcell.is_some() {
        drawn_blocks(children, library, module, geometry)?;
    }
    let subcell_twice_axis_y = if subcell.is_some() {
        geometry.twice_axis_y
    } else {
        None
    };
    let records = found
        .records
        .map(|(records, _)| records)
        .unwrap_or_default();
    Ok(Own {
        cell: module.clone(),
        shapes: found.shapes,
        pins,
        bbox,
        abutting,
        channels: records.placed_channels(),
        matched: records.groups,
        has_checked_interface,
        is_subcell: subcell.is_some(),
        own_landmarks,
        own_ports,
        subcell_twice_axis_y,
    })
}

/// Whether each block that the subcell's cell `module`, of `library`, whose
/// geometry is `geometry`, places draws something, the rectangles of its
/// cell's shapes and pins at every depth, as [`own`] takes a block's; or
/// the first that draws nothing, by its instance and its cell, which the
/// subcell's own box can't say.
fn drawn_blocks(
    children: &Children<'_>,
    library: &Library,
    module: &str,
    geometry: &cell_rust_proto::ledare::Geometry,
) -> std::result::Result<(), String> {
    for p in &geometry.placements {
        let mut flattened = Flattening {
            library,
            modules: children.modules,
            path: vec![module.to_string()],
            shapes: Vec::new(),
            rects: Vec::new(),
            records: None,
        };
        flat(
            &mut flattened,
            &p.cell,
            &|r: &Rect| *r,
            &|n: &str| n.to_string(),
            None,
        )?;
        if flattened.rects.is_empty() {
            return Err(format!(
                "its cell places {}, whose cell, {}, draws nothing",
                quoted(&p.name),
                quoted(&p.cell)
            ));
        }
    }
    Ok(())
}

/// Whether `module` declares pairs, symmetric or mirrored: a block whose
/// cell has an axis of its own, at its x = 0, as the fill takes it
/// (fill/fill.py's `declares`).
fn declares_pairs(module: &Module) -> bool {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return false;
    };
    netlist.intents.iter().any(|i| {
        matches!(
            i.kind,
            Some(intent::Kind::Symmetry(_) | intent::Kind::Mirrored(_))
        )
    })
}

/// The pairs that `module` declares, symmetric and mirrored, each as its
/// two members, in the order of its intents: those of which a subcell draws
/// one where it owns both ([`Subcell::paired`]). Whether they make a
/// symmetry is the pairs' check's to say (`inputs::check_pairs_among`).
pub fn declared_pairs(module: &Module) -> Vec<(String, String)> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Vec::new();
    };
    netlist
        .intents
        .iter()
        .filter_map(|i| match &i.kind {
            Some(intent::Kind::Symmetry(pair)) => Some((pair.a.clone(), pair.b.clone())),
            Some(intent::Kind::Mirrored(pair)) => Some((pair.a.clone(), pair.b.clone())),
            _ => None,
        })
        .collect()
}

/// A cell of a row as it is to stand, before the row places it: its
/// instance, its cell in its own coordinates, the layers on which the row
/// reads its own shapes ([`object_layers`]), the space that other shapes keep from each of its
/// shapes (`spacing::obstacles_of`) and the space that shapes of its own
/// net keep ([`stacking::own_net_spaces`]), whether the row mirrors it and
/// how far it turns it, that orientation at the origin, and its instance's
/// `exclude_fill` group (`Placed::fill`).
struct Standing {
    name: String,
    own: Own,
    objects: BTreeSet<String>,
    spaces: Vec<i64>,
    net_spaces: Vec<i64>,
    mirrored: bool,
    turn: i64,
    orientation: Transform,
    fill: Option<usize>,
}

impl Standing {
    /// The cell placed by `transform`, which is its orientation moved.
    fn placed(&self, transform: Transform) -> Placed {
        let own = &self.own;
        let shapes: Vec<Shape> = own
            .shapes
            .iter()
            .map(|s| Shape::new(&s.layer, transform.rect(&s.rect), &s.net))
            .collect();
        let open = shapes
            .iter()
            .zip(self.spaces.iter().zip(&self.net_spaces))
            .filter(|(s, _)| self.objects.contains(&s.layer) && !s.net.is_empty())
            .map(|(s, (&space, &net_space))| Open {
                shape: s.clone(),
                space,
                net_space,
                also: Vec::new(),
            })
            .collect();
        // A quarter turn stands a rail that runs left to right upright; a
        // mirror, about x, keeps its way.
        let quarter = transform.rotation % 180 == 90;
        let pins = own
            .pins
            .iter()
            .map(|p| {
                if p.checked_site {
                    let transformed_region = p
                        .site_region
                        .as_ref()
                        .expect("checked site carries a non-empty canonical region")
                        .transform(&transform)
                        .expect("placed site region within 64-bit nm");
                    let rect = transformed_region
                        .bounds()
                        .expect("checked site carries a non-empty canonical region");
                    let site_orientation = transform_axis(p.site_orientation, &transform)
                        .expect("valid placement rotation");
                    let site_designated_rect = p.site_designated_rect.map(|r| transform.rect(&r));
                    let site_designated_orientation =
                        transform_axis(p.site_designated_orientation, &transform)
                            .expect("valid placement rotation");
                    let site_mating_ends = p
                        .site_mating_ends
                        .iter()
                        .filter_map(|end| {
                            let edge = end.side.as_known()?;
                            let placed_side = Side::of(edge)?.placed(&transform);
                            Some(MatingEnd {
                                side: buffa::EnumValue::from(placed_side.to_edge()),
                                continuable: end.continuable,
                                ..Default::default()
                            })
                        })
                        .collect();
                    Pin {
                        port: p.port.clone(),
                        shape: Shape::new(&p.shape.layer, rect, &p.shape.net),
                        rail: false,
                        upright: false,
                        no_cuts: Vec::new(),
                        scope: p.scope.clone(),
                        site_key: p.site_key.clone(),
                        optional_site: p.optional_site,
                        site_region: Some(transformed_region),
                        site_orientation,
                        site_designated_rect,
                        site_designated_orientation,
                        site_mating_ends,
                        site_origins: p.site_origins.clone(),
                        checked_site: true,
                    }
                } else {
                    let rail = p.shape.rect.x0 == own.bbox.x0 && p.shape.rect.x1 == own.bbox.x1;
                    Pin {
                        port: p.port.clone(),
                        shape: Shape::new(
                            &p.shape.layer,
                            transform.rect(&p.shape.rect),
                            &p.shape.net,
                        ),
                        rail,
                        upright: rail && quarter,
                        no_cuts: Vec::new(),
                        scope: p.scope.clone(),
                        site_key: String::new(),
                        optional_site: false,
                        site_region: None,
                        site_orientation: Axis::AXIS_UNSPECIFIED,
                        site_designated_rect: None,
                        site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                        site_mating_ends: Vec::new(),
                        site_origins: Vec::new(),
                        checked_site: false,
                    }
                }
            })
            .collect();
        let interface_info = own.has_checked_interface.then(|| {
            let landmarks = own
                .own_landmarks
                .iter()
                .map(|lm| {
                    let (axis, coord_q) =
                        transform_line_quarter_nm(lm.axis, lm.coordinate_quarter_nm, &transform)
                            .expect("valid landmark transform");
                    PlacedLandmark {
                        name: lm.name.clone(),
                        axis,
                        coordinate_quarter_nm: i64::try_from(coord_q)
                            .expect("transformed landmark coordinate within 64-bit quarter-nm"),
                    }
                })
                .collect();
            PlacedInstanceInfo {
                instance: self.name.clone(),
                cell: own.cell.clone(),
                is_subcell: own.is_subcell,
                landmarks,
                ports: own.own_ports.clone(),
            }
        });
        let subcell_twice_axis_y = if transform.rotation.rem_euclid(180) == 0 {
            own.subcell_twice_axis_y.map(|own_twice| {
                let (_, low) = transform
                    .wide_point(0, 0)
                    .expect("placed subcell transform within 128-bit nm");
                let (_, high) = transform
                    .wide_point(0, 1)
                    .expect("placed subcell transform within 128-bit nm");
                let twice_y = (high - low) * i128::from(own_twice) + 2 * low;
                i64::try_from(twice_y).expect("placed subcell twice_axis_y within 64-bit nm")
            })
        } else {
            None
        };
        Placed {
            instance: self.name.clone(),
            cell: own.cell.clone(),
            transform,
            bbox: transform.rect(&own.bbox),
            pins,
            shapes,
            open,
            abutting: own.abutting.iter().map(|s| s.placed(&transform)).collect(),
            fill: self.fill,
            matched: matched_moved(&own.matched, &|r: &Rect| transform.rect(r)),
            channels: channels_moved(&own.channels, &|r: &Rect| transform.rect(r)),
            interface_info,
            subcell_twice_axis_y,
        }
    }

    /// The cell with its box's left edge at `x` and its bottom at y = 0;
    /// refused, a `RowsError`, where it would stand past
    /// [`stacking::REACH`].
    fn at(&self, x: i64) -> Result<Placed> {
        let at = self.orientation.rect(&self.own.bbox);
        let dx = reached(i128::from(x) - i128::from(at.x0), "a cell")?;
        let placed = self.placed(self.orientation.moved(dx, -at.y0));
        reached(i128::from(placed.bbox.x1), "a cell's right edge")?;
        Ok(placed)
    }
}

/// How far shapes `right` must move right to stand beside `left` as cells
/// of a row do, on the grid: as near as the rules between their shapes
/// allow (`spacing::clearance_joined`), a top plate's no-straddle layers
/// among them, and each pair of their shapes the largest space that any
/// rule asks between their layers ([`seams::apart`]), then further where
/// the cuts that would join across the seam there could make an array,
/// every cut layer checked again at each move ([`clear_of_arrays`]); but
/// no space between a shape of `left` and one of `right` that `joined`
/// takes for one, by their indices.
fn beside_except(
    tech: &Tech,
    least: LeastRows,
    left: &[Shape],
    right: &[Shape],
    joined: &dyn Fn(usize, usize) -> bool,
) -> Result<i64> {
    let ordinary = tech.snap_up(
        spacing::clearance_joined(
            tech,
            &spacing_shapes(left),
            &spacing_shapes(right),
            least,
            joined,
        )?
        .max(seams::apart(tech, least, left, right, false, joined)?),
    )?;
    clear_of_arrays(tech, left, right, ordinary, false, true)
}

/// Each of `cells`, by reference.
pub(crate) fn refs(cells: &[Placed]) -> Vec<&Placed> {
    cells.iter().collect()
}

/// The PDK's fill markers: its fill exclusion (`LayoutRules.fill_exclusion`,
/// GF180MCU's NDMY) and the layers that keep its fill out of an area that a
/// block states fill-sensitive (`stated_fill_exclusions`, GF180MCU's PMNDMY,
/// SKY130's waffle drops), which `Layout.exclude_fill` draws over the box of
/// a statement's members.
fn fill_markers(tech: &Tech) -> BTreeSet<&str> {
    let layout = &tech.pdk().layout;
    std::iter::once(layout.fill_exclusion.as_str())
        .chain(layout.stated_fill_exclusions.iter().map(String::as_str))
        .filter(|l| !l.is_empty())
        .collect()
}

/// Of `cells`' shapes, cell by cell, each fill marker's `exclude_fill`
/// group, of a cell in one ([`Placed::fill`]), where its cell's stated
/// areas cover it, the shapes of the PDK's first stated fill exclusion
/// (`stated_fill_exclusions`, GF180MCU's PMNDMY), as
/// the drawing's `stated_areas` reads a placed block's; None for every
/// other shape. A group's statement draws the PDK's fill exclusions over the box of its
/// members' stated areas wherever two of them stand nearer than the fill
/// exclusion's space (`Layout._excluded_areas`): two markers that the
/// stated areas cover, nearer than the space, have their areas nearer too,
/// so the statement draws the box, which covers them both, and their
/// markers merge. A marker that no stated area of its cell covers, as a
/// MIM capacitor's own NDMY beyond them, has no such box.
pub(crate) fn fill_tags(tech: &Tech, cells: &[&Placed]) -> Vec<Option<usize>> {
    let markers = fill_markers(tech);
    let stated = tech.pdk().layout.stated_fill_exclusions.first();
    cells
        .iter()
        .flat_map(|c| {
            let areas: Vec<Rect> = match (c.fill, stated) {
                (Some(_), Some(layer)) => c
                    .shapes
                    .iter()
                    .filter(|s| &s.layer == layer)
                    .map(|s| s.rect)
                    .collect(),
                _ => Vec::new(),
            };
            c.shapes
                .iter()
                .map(|s| {
                    c.fill
                        .filter(|_| markers.contains(s.layer.as_str()) && covered(&s.rect, &areas))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `by` cover `rect`, every point of it, together.
fn covered(rect: &Rect, by: &[Rect]) -> bool {
    let mut left = vec![*rect];
    for cut in by {
        left = left.iter().flat_map(|r| outside(r, cut)).collect();
        if left.is_empty() {
            return true;
        }
    }
    left.is_empty()
}

/// The pieces of `r` outside `cut`: below and above it, then left and
/// right of it between; `r` itself where they don't overlap.
fn outside(r: &Rect, cut: &Rect) -> Vec<Rect> {
    if !r.overlaps(cut) {
        return vec![*r];
    }
    let mut found = Vec::new();
    if cut.y0 > r.y0 {
        found.push(Rect::new(r.x0, r.y0, r.x1, cut.y0));
    }
    if cut.y1 < r.y1 {
        found.push(Rect::new(r.x0, cut.y1, r.x1, r.y1));
    }
    let (y0, y1) = (r.y0.max(cut.y0), r.y1.min(cut.y1));
    if cut.x0 > r.x0 {
        found.push(Rect::new(r.x0, y0, cut.x0, y1));
    }
    if cut.x1 < r.x1 {
        found.push(Rect::new(cut.x1, y0, r.x1, y1));
    }
    found
}

/// [`beside_except`] of the cells `left` and `right`, their shapes cell by cell,
/// but no space between two fill markers on one layer of two cells of one
/// `exclude_fill` group, each within its cell's stated areas
/// ([`fill_tags`]), which the layout merges over the gap between them
/// (`Layout.exclude_fill`): gf180mcuD's NDMY keeps 20 um from another's
/// (DE.4), which the DAC comparator's arrays, a group, merge instead. A
/// cell in no group, or in another, and a marker beyond its cell's stated
/// areas, keep the whole space; and so does a cell of a group where the
/// waiver would bring the box that its group's statement draws too near
/// another marker ([`waiver_holds`]).
fn beside_cells(tech: &Tech, least: LeastRows, left: &[&Placed], right: &[&Placed]) -> Result<i64> {
    let shapes = |cells: &[&Placed]| -> Vec<Shape> {
        cells
            .iter()
            .flat_map(|c| c.shapes.iter().cloned())
            .collect()
    };
    let (mut first, second) = (shapes(left), shapes(right));
    let (mut here, there) = (fill_tags(tech, left), fill_tags(tech, right));
    // Where a group's statement will draw the PDK's fill exclusion over the
    // box of its cells' stated areas that stand near each other, as `left`
    // stands, a marker of `right` keeps the space from the box, but one of
    // the group's own that its stated areas cover.
    let exclusion = &tech.pdk().layout.fill_exclusion;
    for (group, bridge) in bridges(tech, left) {
        first.push(Shape::new(exclusion, bridge, ""));
        here.push(Some(group));
    }
    let need = beside_except(tech, least, &first, &second, &|i, j| {
        here[i].is_some() && here[i] == there[j] && first[i].layer == second[j].layer
    })?;
    if there.iter().any(Option::is_some) && !waiver_holds(tech, left, right, tech.snap_up(need)?)? {
        return beside_except(tech, least, &first, &second, &|_, _| false);
    }
    Ok(need)
}

/// Whether `right`'s cells, moved `dx` across beside `left`'s where
/// [`beside_cells`] waives the fill markers' space between cells of one
/// group, are shown to leave the PDK's fill exclusion its space: each box
/// that a group of theirs then forms or grows over its cells' stated areas
/// ([`bridges`]), which its statement draws, stands at least the fill
/// exclusion's space (GF180MCU's DE.4, 20 um) from every other shape of the
/// fill exclusion that the placement knows: every one among the cells that
/// its group's stated areas don't cover, of a cell of no group, of another,
/// or beyond its own cell's areas, and every other group's box. One that
/// touches or overlaps it counts as nearer: the two would merge, and a
/// merge alone doesn't show the merged outline free of notches, which
/// this doesn't measure. Else the cell keeps the whole space: the placement
/// may leave a cell further than it need be, never nearer than it shows
/// the layer stands. Every cell here is wholly in the request, as
/// [`flat`] refuses one drawn elsewhere, an external GDS. What this doesn't
/// see, as a box that a stacked row's cells grow, or where stated areas
/// stand nearer each other than their markers, `Layout.finish` measures,
/// on the fill exclusion of the cell and its blocks, merged.
fn waiver_holds(tech: &Tech, left: &[&Placed], right: &[&Placed], dx: i64) -> Result<bool> {
    let Some((exclusion, _, _)) = placed::cell_rules::fill_exclusion(tech) else {
        return Ok(true);
    };
    let moved: Vec<Placed> = right.iter().map(|c| c.across(dx)).collect::<Result<_>>()?;
    let mut all: Vec<&Placed> = left.to_vec();
    all.extend(moved.iter());
    // The stated areas of `right`'s cells of a group, by which a box is
    // one that they form or grow.
    let theirs = stated_areas(tech, &refs(&moved));
    let others: Vec<(Rect, Option<usize>)> = all
        .iter()
        .flat_map(|c| c.shapes.iter())
        .zip(fill_tags(tech, &all))
        .filter(|(s, _)| s.layer == exclusion)
        .map(|(s, tag)| (s.rect, tag))
        .collect();
    let areas = stated_areas(tech, &all);
    Ok(placed::cell_rules::crowded(tech, &areas, &theirs, &others).is_empty())
}

/// Of `cells`, the stated areas of each `exclude_fill` group's cells, each
/// with its group, cell by cell, the shapes of the PDK's first stated fill
/// exclusion (`stated_fill_exclusions`, GF180MCU's PMNDMY).
fn stated_areas(tech: &Tech, cells: &[&Placed]) -> Vec<(usize, Rect)> {
    let Some(stated) = tech.pdk().layout.stated_fill_exclusions.first() else {
        return Vec::new();
    };
    cells
        .iter()
        .filter_map(|c| c.fill.map(|g| (g, c)))
        .flat_map(|(g, c)| {
            c.shapes
                .iter()
                .filter(|s| &s.layer == stated)
                .map(move |s| (g, s.rect))
        })
        .collect()
}

/// Of `cells`, the box of each cluster of the stated areas of an
/// `exclude_fill` group's cells among them, over which the group's
/// statement draws the PDK's fill exclusion (`placed::cell_rules::bridges`);
/// none on a PDK without one.
fn bridges(tech: &Tech, cells: &[&Placed]) -> Vec<(usize, Rect)> {
    placed::cell_rules::bridges(tech, &stated_areas(tech, cells))
}

/// `cells` side by side from left to right, the first's box's left edge at
/// x = 0, their boxes' bottoms at y = 0, each as near the cells before it
/// as the rules between their shapes allow ([`beside_cells`]), snapped to the
/// grid; but edge to edge with the cell before it where both abut there
/// ([`abutted`]).
fn side_by_side(tech: &Tech, least: LeastRows, cells: &[Standing]) -> Result<Vec<Placed>> {
    let mut placed: Vec<Placed> = Vec::with_capacity(cells.len());
    for cell in cells {
        let left = placed.last().map_or(0, |p| p.bbox.x1);
        let mut found = cell.at(left)?;
        if let Some(neighbour) = placed.last() {
            let others: Vec<&Placed> = placed[..placed.len() - 1].iter().collect();
            if !abutted(tech, least, neighbour, &found, &others)? {
                let before: Vec<&Placed> = placed.iter().collect();
                let need = beside_cells(tech, least, &before, &[&found])?;
                found = found.across(tech.snap_up(need)?)?;
            }
        }
        placed.push(found);
    }
    Ok(placed)
}

/// Whether `cell`, standing edge to edge with `neighbour` on its left, its
/// box's left edge at the neighbour's right, may stand there: where the
/// neighbour's right edge and the cell's left, where they stand, are both
/// edges at which their cells state that they abut, the seam between them
/// holding as an abutting one ([`facing_abut`]);
/// `others`, every other cell that stands so far, stand as far from it as
/// the rules ask ([`beside_cells`] asks for no move); no cluster of cuts that the
/// cell's and every other's, the neighbour's among them, would make across
/// the seam is an array ([`array_clearance`]); and no metal that joins
/// across this seam and the others makes more of a cell's metal than its
/// cell held it to ([`stacking::joins_more`]), as a wide plate of three
/// cells' narrow ones. Two
/// cells that abut each other keep no other rule between them, as their
/// cells' `abut` is their authors' promise that each keeps its margins
/// from the edge but for its metal exported there, which joins the other's
/// on one net (layout_library.md, "A cell states that it abuts its
/// neighbours, ..."); an array that a third cell's cuts complete through
/// the two is no promise of theirs. Standing apart by less than the rules
/// ask, they would keep none, so anything else stands them as near as the
/// rules between their shapes allow.
fn abutted(
    tech: &Tech,
    least: LeastRows,
    neighbour: &Placed,
    cell: &Placed,
    others: &[&Placed],
) -> Result<bool> {
    let edge_to_edge = facing_abut(tech, least, neighbour, cell)?;
    let mut every: Vec<Shape> = others.iter().flat_map(|p| p.shapes.clone()).collect();
    if !edge_to_edge || (!every.is_empty() && beside_cells(tech, least, others, &[cell])? != 0) {
        return Ok(false);
    }
    every.extend(neighbour.shapes.iter().cloned());
    if array_clearance(tech, &every, &cell.shapes)? != 0 {
        return Ok(false);
    }
    let mut cells: Vec<&[Shape]> = others.iter().map(|p| p.shapes.as_slice()).collect();
    cells.extend([neighbour.shapes.as_slice(), cell.shapes.as_slice()]);
    Ok(!stacking::joins_more(tech, least, &cells)?)
}

/// Whether `left` and `right`, side by side, stand edge to edge and abut
/// there: the left's box's right edge at the right's left, both edges at
/// which their cells abut (`Placed::abutting`), and the seam between them
/// holding as an abutting one ([`stacking::seam_holds`]), their shapes on
/// the layout's nets, which the instances' connections give them.
fn facing_abut(tech: &Tech, least: LeastRows, left: &Placed, right: &Placed) -> Result<bool> {
    Ok(left.bbox.x1 == right.bbox.x0
        && left.abutting.contains(&Side::Right)
        && right.abutting.contains(&Side::Left)
        && stacking::seam_holds(
            tech,
            least,
            (&left.shapes, &left.bbox),
            (&right.shapes, &right.bbox),
            false,
        )?)
}

/// Whether a mirrored row's halves, `lefts` and `rights`, each left to
/// right, keep the rules between them where they stand: their boxes apart
/// as near as the rules between their shapes allow ([`beside_cells`]); or edge
/// to edge at the axis, its innermost two cells abutting there, every other
/// two of the halves as the rules ask, no array that every cut of the two
/// halves would make across the axis, and no metal joined across the
/// halves' seams that asks more than its cells held it to, as [`abutted`]
/// holds two cells.
fn halves_clear(
    tech: &Tech,
    least: LeastRows,
    lefts: &[Placed],
    rights: &[Placed],
) -> Result<bool> {
    let shapes = |c: &[Placed]| -> Vec<Shape> { c.iter().flat_map(|p| p.shapes.clone()).collect() };
    let (Some((inner, outer_lefts)), Some((first, outer_rights))) =
        (lefts.split_last(), rights.split_first())
    else {
        return Ok(true);
    };
    if !facing_abut(tech, least, inner, first)? {
        return Ok(beside_cells(tech, least, &refs(lefts), &refs(rights))? == 0);
    }
    for (left, right) in [
        (refs(outer_lefts), refs(rights)),
        (vec![inner], refs(outer_rights)),
    ] {
        if !left.is_empty() && !right.is_empty() && beside_cells(tech, least, &left, &right)? != 0 {
            return Ok(false);
        }
    }
    if array_clearance(tech, &shapes(lefts), &shapes(rights))? != 0 {
        return Ok(false);
    }
    let cells: Vec<&[Shape]> = lefts
        .iter()
        .chain(rights)
        .map(|p| p.shapes.as_slice())
        .collect();
    Ok(!stacking::joins_more(tech, least, &cells)?)
}

/// A mirrored row's halves, `left` and `right`, as mirror images about
/// x = 0, left to right: each cell of the right half from the axis out,
/// its box's left edge first where the cell before it ends, or at the
/// axis, then as near the cells placed before it as the rules allow, then
/// as near the axis as the rules between it and its image allow, its image
/// the left half's cell at the mirrored place, placed by its own
/// orientation, which is the right's mirrored; and then, against the cells
/// before it and its image together, as the finished row has them, further
/// where their cuts would only then join into an array, again until none
/// asks for more; but edge to edge, the first with its image at the axis
/// and any other with the cell before it, where both abut there
/// ([`abutted`]). A cell moved right stands further from those before it,
/// and its image further from theirs, so that each step keeps what the ones
/// before it found. Where two cells at mirrored places are of different
/// `exclude_fill` groups, each check also runs with every cell taking its
/// image's group, the left half's check reflected, so that a cell stands
/// as far as either half asks. Refused, after
/// `code`, where two cells at mirrored places can't be mirror images: of
/// two cells, both or neither mirrored, or turned other than each the
/// other's way.
fn mirrored(
    tech: &Tech,
    least: LeastRows,
    left: &[Standing],
    right: &[Standing],
    code: &str,
) -> Result<Vec<Placed>> {
    let n = right.len();
    let refused = |words: String| Error::Rows(format!("{code}: {words}"));
    for (l, r) in left.iter().rev().zip(right) {
        let at = format!("{} and {} stand at mirrored places", l.name, r.name);
        if l.own.cell != r.own.cell {
            return Err(refused(format!(
                "{at}, but their cells differ, {} and {}: a mirrored row's halves are mirror \
                 images, each two cells at mirrored places one cell",
                l.own.cell, r.own.cell
            )));
        }
        if l.mirrored == r.mirrored {
            let (which, verb) = if l.mirrored {
                ("both", "are")
            } else {
                ("neither", "is")
            };
            return Err(refused(format!(
                "{at}, but {which} {verb} mirrored: one of the two is (mirrored), so that \
                 each is the other's mirror image"
            )));
        }
        if (l.turn + r.turn).rem_euclid(360) != 0 {
            return Err(refused(format!(
                "{at}, but {} is turned by {} degrees and {} by {}: a mirror image turns the \
                 other way, so {} turns by {}",
                l.name,
                l.turn,
                r.name,
                r.turn,
                l.name,
                (360 - r.turn).rem_euclid(360)
            )));
        }
    }
    // Each two cells at mirrored places are each other's images, but their
    // instances may be of different `exclude_fill` groups (`Placed::fill`),
    // which waive the fill markers' space in one half and not the other
    // ([`beside_cells`]). Where they are, each check of a right cell runs
    // again with every cell taking its image's group: the left half's
    // check, reflected, which the image's own shapes would face. A cell
    // then stands as far as either half asks, so that no waiver holds in
    // one half that the other doesn't show too.
    let partners: BTreeMap<&str, Option<usize>> = left
        .iter()
        .rev()
        .zip(right)
        .flat_map(|(l, r)| [(l.name.as_str(), r.fill), (r.name.as_str(), l.fill)])
        .collect();
    let differ = left.iter().rev().zip(right).any(|(l, r)| l.fill != r.fill);
    let swapped = |p: &Placed| Placed {
        fill: partners.get(p.instance.as_str()).copied().flatten(),
        ..p.clone()
    };
    let beside_both = |others: &[&Placed], cell: &Placed| -> Result<i64> {
        let mine = beside_cells(tech, least, others, &[cell])?;
        if !differ {
            return Ok(mine);
        }
        let theirs: Vec<Placed> = others.iter().map(|p| swapped(p)).collect();
        Ok(mine.max(beside_cells(
            tech,
            least,
            &refs(&theirs),
            &[&swapped(cell)],
        )?))
    };
    let abutted_both = |neighbour: &Placed, cell: &Placed, others: &[&Placed]| -> Result<bool> {
        if !abutted(tech, least, neighbour, cell, others)? {
            return Ok(false);
        }
        if !differ {
            return Ok(true);
        }
        let theirs: Vec<Placed> = others.iter().map(|p| swapped(p)).collect();
        abutted(
            tech,
            least,
            &swapped(neighbour),
            &swapped(cell),
            &refs(&theirs),
        )
    };
    let mut rights: Vec<Placed> = Vec::with_capacity(n);
    let mut lefts: Vec<Placed> = Vec::with_capacity(n);
    for (l, r) in left.iter().rev().zip(right) {
        let start = rights.last().map_or(0, |p| p.bbox.x1);
        let mut found = r.at(start)?;
        let before: Vec<&Placed> = rights.iter().chain(&lefts).collect();
        let image = |placed: &Placed| {
            let t = placed.transform;
            l.placed(l.orientation.moved(-t.x, t.y))
        };
        // Edge to edge with its neighbour where both abut there: the first
        // with its own image at the axis, any other with the cell before
        // it, and its image with that cell's, each seam on its own cells'
        // nets, which the left half's instances may join otherwise; every
        // other shape of the row as it then stands as far from it as the
        // rules ask.
        let abuts = match rights.last() {
            None => {
                let others: Vec<&Placed> = rights.iter().chain(&lefts).collect();
                abutted_both(&image(&found), &found, &others)?
            }
            Some(neighbour) => {
                let k = rights.len() - 1;
                let reflected = image(&found);
                let others: Vec<&Placed> = rights[..k]
                    .iter()
                    .chain(&lefts)
                    .chain([&reflected])
                    .collect();
                let inner = lefts.last().expect("the image of the cell before it");
                abutted_both(neighbour, &found, &others)?
                    && facing_abut(tech, least, &reflected, inner)?
            }
        };
        loop {
            if abuts {
                break;
            }
            if !before.is_empty() {
                let need = beside_both(&before, &found)?;
                found = found.across(tech.snap_up(need)?)?;
            }
            let need = beside_both(&[&image(&found)], &found)?;
            if need > 0 {
                found = found.across(tech.snap_up(devices::ceil(need, 2)?)?)?;
            }
            // The cell against the cells before it and its own image at
            // once, as the finished row stands: cuts that only all of them
            // together make an array of keep its reach, a whole move, as
            // the image moves away too.
            let reflected = image(&found);
            let mut all = before.clone();
            all.push(&reflected);
            let extra = beside_both(&all, &found)?;
            if extra == 0 {
                break;
            }
            found = found.across(extra)?;
        }
        let reflected = image(&found);
        rights.push(found);
        lefts.push(reflected);
    }
    lefts.reverse();
    lefts.extend(rights);
    Ok(lefts)
}

/// The row of cells `row` in its own coordinates, its cells left to right
/// (the module's opening): of `children`, on `tech`'s rules at the rows'
/// figures that `least` keeps at the least; refused, a `RowsError` after
/// the row's source and its code, where it names no instance of the
/// schematic, its cells aren't given or don't read, a lone cell's module
/// isn't given, whose pairs say whether it has an axis, or a mirrored
/// row's halves can't be mirror images, and where a cell or the row would
/// stand past [`crate::stacking::REACH`].
pub fn drawn(
    tech: &Tech,
    least: LeastRows,
    children: &Children<'_>,
    row: &Instances,
) -> Result<Drawn> {
    drawn_in(tech, least, children, row, &[])
}

/// [`drawn`], each cell of an instance of one of `fill_groups`, the
/// layout's `exclude_fill` groups (`Declarations.fill_groups`), of that
/// group by its index ([`Placed::fill`]), whose fill markers keep no space
/// from each other's ([`beside_cells`]).
pub fn drawn_in(
    tech: &Tech,
    least: LeastRows,
    children: &Children<'_>,
    row: &Instances,
    fill_groups: &[crate::native::FillGroup],
) -> Result<Drawn> {
    let code = located(&row.source, &instances_repr(row));
    let refused = |words: String| Error::Rows(format!("{code}: {words}"));
    let names = row.names();
    let unknown: Vec<&str> = names
        .iter()
        .filter(|n| !children.instances.contains_key(*n))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(refused(format!(
            "{} {} of the schematic",
            unknown.join(", "),
            if unknown.len() == 1 {
                "is no instance"
            } else {
                "are no instances"
            }
        )));
    }
    // A subcell with an axis of its own, or one that draws a member of a
    // pair of the schematic's, stands alone in its row ([`Subcell::alone`];
    // stick_format.md, "Subcells"), so that its own axis, or its place
    // against the block's, stands on the row's.
    if names.len() > 1
        && let Some(name) = names
            .iter()
            .find(|n| children.subcells.get(*n).is_some_and(Subcell::alone))
    {
        return Err(refused(format!("the subcell {name} {}", ALONE)));
    }
    let mut standing: Vec<Standing> = Vec::with_capacity(names.len());
    for name in &names {
        let own = own(tech, children, name).map_err(refused)?;
        for at in [own.bbox.x0, own.bbox.y0, own.bbox.x1, own.bbox.y1] {
            reached(i128::from(at), &format!("{name}'s cell's edge"))?;
        }
        let mirrored = row.mirrored.contains(name);
        let turn = row
            .turned
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, d)| *d);
        // A subcell that draws a pair, turned a quarter, would lay the axis
        // that it mirrors the pair about across the row's, so it is refused
        // for good (proposals/done/stick_hierarchy.md, "Symmetry across a
        // cut"); any other subcell turns a quarter as a child block's cell
        // does, its pins and its bound with it.
        if children.subcells.get(name).is_some_and(|s| s.paired) && turn % 180 != 0 {
            return Err(refused(format!(
                "the subcell {name} is turned {turn}, {PAIRED_TURN}"
            )));
        }
        // The space that other shapes keep from each of its shapes, and
        // shapes of its own net, which no turn changes ([`own_spaces`],
        // [`stacking::own_net_spaces`]).
        let spaces = own_spaces(tech, least, &own.shapes)?;
        let net_spaces = stacking::own_net_spaces(tech, &own.shapes)?;
        standing.push(Standing {
            name: name.clone(),
            own,
            objects: object_layers(tech),
            spaces,
            net_spaces,
            mirrored,
            turn,
            orientation: oriented(mirrored, turn),
            fill: fill_groups.iter().position(|g| g.instances.contains(name)),
        });
    }
    if row.right.is_some() {
        let (left, right) = standing.split_at(row.left.len());
        let cells = mirrored(tech, least, left, right, &code)?;
        return bounded(tech, least, cells);
    }
    let row = bounded(tech, least, side_by_side(tech, least, &standing)?)?;
    if let [only] = standing.as_slice() {
        let module = &children.instances[&only.name].module;
        let paired = match children.subcells.get(&only.name) {
            Some(subcell) => subcell.axis,
            None => {
                let Some(declared) = children.modules.get(module) else {
                    return Err(refused(format!(
                        "the request gives no module {module}, whose pairs say whether {}'s cell \
                         has an axis of its own",
                        only.name
                    )));
                };
                declares_pairs(declared)
            }
        };
        // Its own axis, its x = 0, stands on the row's where it isn't
        // turned a quarter, which lays the axis across.
        if paired && only.turn % 180 == 0 {
            let row = row.moved(-row.cells[0].transform.x, 0);
            return Ok(Drawn { axis: true, ..row });
        }
    }
    let bbox = row.bbox()?;
    let dx = -tech.snap_down(devices::floor(bbox.x0 + bbox.x1, 2)?)?;
    Ok(row.moved(dx, 0))
}

/// The layers that a parent's routing draws, bottom up: the PDK's metals
/// and the cut between each two of them, which a row of cells' bound keeps
/// its spaces on ([`bound_spaces`]) and a via may draw on a pin
/// ([`no_cuts`]).
fn route_layers(tech: &Tech) -> Result<Vec<&str>> {
    let layout = &tech.pdk().layout;
    let mut found = Vec::new();
    for (k, metal) in layout.metals.iter().enumerate() {
        if k > 0 {
            let cut = tech.cut_between(&layout.metals[k - 1], metal)?;
            found.push(layout.cuts[cut].name.as_str());
        }
        found.push(metal.as_str());
    }
    Ok(found)
}

/// The spaces that a row of cells' bound, `bbox`, keeps from the routing's
/// shapes, by the routing's layer, sorted (`bound_spaces`): on each cut of
/// the routing ([`route_layers`]) that the bound stands for (`stands`,
/// [`bound_stands`]), as a sky130A cell's top plate's cut, `capm_via`, on
/// via3's GDS layer, makes it stand for via3, the largest, over the layers
/// on which the row reads no cell's own shapes (`filled`, their shapes on
/// those), of the
/// seam's space between that layer and the routing's ([`seams::space`]),
/// the largest that any rule asks between them, whatever widths, nets or
/// merging, with `drawn` the layers that the row's cells draw, less how far
/// within the bound the cells' shapes on that layer come nearest an edge:
/// so that a route outside the bound keeps from each of the cells' shapes
/// what any rule may ask between their layers, as a cell beside the row
/// would, a MIM top plate's 0.4 um from via4 on gf180mcuD among them; and
/// none on a layer where that is no more than the least that an order keeps
/// a shape of the layer from a bound that stands for it, the layer's space
/// against itself (`spacing::layer_space`). The bound stands for no metal
/// of the routing ([`object_layers`]),
/// and its cells' shapes there are objects of their own, each with its
/// space ([`Open`]). A cut of the routing takes nothing of the cells' cuts
/// of its own layer here, which the proof holds by the cut's space and the
/// arrays' rule by the arrays', as both read the cells' shapes among those
/// drawn before the routing.
fn bound_spaces(
    tech: &Tech,
    least: LeastRows,
    filled: &[Shape],
    drawn: &BTreeSet<&str>,
    bbox: &Rect,
    stands: &[String],
) -> Result<Vec<(String, i64)>> {
    let mut nearest: BTreeMap<&str, i64> = BTreeMap::new();
    for s in filled {
        let r = &s.rect;
        let within = (r.x0 - bbox.x0)
            .min(bbox.x1 - r.x1)
            .min(r.y0 - bbox.y0)
            .min(bbox.y1 - r.y1)
            .max(0);
        let at = nearest.entry(s.layer.as_str()).or_insert(within);
        *at = (*at).min(within);
    }
    let mut found: BTreeMap<&str, i64> = BTreeMap::new();
    for route in route_layers(tech)? {
        if !stands.iter().any(|l| l == route) {
            continue;
        }
        let mut asked = 0;
        for (&layer, &within) in &nearest {
            if layer == route {
                continue;
            }
            let space = seams::space(tech, least, layer, route, drawn)?;
            asked = asked.max(space.saturating_sub(within));
        }
        if asked > spacing::layer_space(tech, route, route)? {
            found.insert(route, asked);
        }
    }
    Ok(found
        .into_iter()
        .map(|(layer, nm)| (layer.to_string(), nm))
        .collect())
}

/// What a via's cut of the routing asks of the cells' shapes beyond what
/// the proof holds (`cut_asks`): for each layer of `drawn`, those that the
/// row's cells draw, and each cut of the routing ([`route_layers`]) that is
/// another layer by name, the seam's space between the two
/// ([`seams::space`]), where it is more than the rules' space between them
/// (`spacing::layer_space`), by which the proof keeps the routing from the
/// shapes drawn before it, the cells' among them: sky130A's via2 0.14 um
/// from a MIM top plate (capm.8) and its via3 0.4 um (the capacitor's
/// space from its top plate to its plate's cuts, which share via3's GDS
/// layer), and gf180mcuD's via4 0.4 um from it and 0.5 um from its cuts,
/// on via4's GDS layer, which the seam's table holds for MIMTM.5 (0.4 um
/// between the top plate and a Via4 on the bottom plate's Metal4) and
/// MIMTM.9 (0.5 um among the Via4s on the top plate) whatever the via4,
/// conservatively.
fn cut_asks<'a>(
    tech: &'a Tech,
    least: LeastRows,
    drawn: &BTreeSet<&'a str>,
) -> Result<BTreeMap<(&'a str, &'a str), i64>> {
    let mut found = BTreeMap::new();
    for cut in route_layers(tech)? {
        if !tech.is_cut(cut) {
            continue;
        }
        for &layer in drawn {
            if layer == cut {
                continue;
            }
            let space = seams::space(tech, least, layer, cut, drawn)?;
            if space > spacing::layer_space(tech, layer, cut)? {
                found.insert((layer, cut), space);
            }
        }
    }
    Ok(found)
}

/// The spaces between a layer that a row's cells draw, of `drawn`, and a
/// layer of the routing ([`route_layers`]) that is another by name, the
/// seam's space between the two ([`seams::space`]), where it is more than
/// the rules' space between them (`spacing::layer_space`), by which the
/// separation proof measures a route against the shapes drawn before it,
/// `(layer, other, nm)` in the order of `drawn` and then of the routing's
/// layers (`crosses`, placed.proto's `Object.crosses`): a MIM top plate's
/// 0.5 um from m3, 0.4 from via3 and 0.14 from via2 on sky130A, its cut's
/// 0.2 from via3 on via3's GDS layer. The proof measures the routing's
/// shapes against the cells' shapes inside the row's bound at these, as
/// drawn, so that a landing on a pin, or a wire between two cells, keeps
/// what the decks ask of the cells' shapes and nothing more.
fn crosses(
    tech: &Tech,
    least: LeastRows,
    drawn: &BTreeSet<&str>,
) -> Result<Vec<(String, String, i64)>> {
    let mut found = Vec::new();
    for &layer in drawn {
        for route in route_layers(tech)? {
            if route == layer {
                continue;
            }
            let space = seams::space(tech, least, layer, route, drawn)?;
            if space > spacing::layer_space(tech, layer, route)? {
                found.push((layer.to_string(), route.to_string(), space));
            }
        }
    }
    Ok(found)
}

/// A length in nm in um, as the refusals write it.
fn um(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let (whole, part) = (nm.unsigned_abs() / 1000, nm.unsigned_abs() % 1000);
    if part == 0 {
        format!("{sign}{whole}")
    } else {
        let digits = format!("{part:03}");
        format!("{sign}{whole}.{}", digits.trim_end_matches('0'))
    }
}

/// The cuts that no via of the routing may draw on `pin`'s metal or on
/// metal of its layer joined to it, the lowering's refusal at the route's
/// source (placed.proto's `Contact.no_cuts`), each with why, in the order
/// of the routing's cuts bottom up: each cut that one of the row's
/// `shapes` asks more of than the rules hold (`asks`, [`cut_asks`]), where
/// the shape stands nearer the pin's metal than that space, both ways, as
/// a via there draws its cut within the metal; and each cut that the PDK's
/// decks refuse on a MIM capacitor's bottom plate metal
/// (`CapacitorLayout.forbidden_bottom_cuts`),
/// where the pin is on the plate's layer and its piece of the row's metal
/// there, the shapes that touch or overlap it, corner to corner too, and
/// those that touch them, touches or overlaps the capacitor's top plate, as
/// gf180mcuD's deck reads the bottom plate as the Metal4 that interacts
/// with FuseTop: a parent's via3 on that metal, or on a wire of its own
/// joined to it on m4, beside the cell too, is on the plate. `owners` names
/// the instance of each of `shapes`. A via on the pin's metal joined to a
/// wire of the routing stands within the metal but the wire may run on
/// along it, within it, and end at another via, so the refusal holds on
/// all the routing's metal of the pin's layer joined to it: a cell that a
/// parent lands on draws its pins clear of what a via there would break,
/// as it draws them a pad wide.
fn no_cuts(
    tech: &Tech,
    asks: &BTreeMap<(&str, &str), i64>,
    shapes: &[Shape],
    owners: &[&str],
    pin: &Shape,
) -> Result<Vec<(String, String)>> {
    let w = i128::from;
    let r = &pin.rect;
    let mut found: Vec<(String, String)> = Vec::new();
    for cut in route_layers(tech)? {
        if !tech.is_cut(cut) {
            continue;
        }
        for (s, owner) in shapes.iter().zip(owners) {
            let Some(&space) = asks.get(&(s.layer.as_str(), cut)) else {
                continue;
            };
            let o = &s.rect;
            let gap_x = (w(o.x0) - w(r.x1)).max(w(r.x0) - w(o.x1));
            let gap_y = (w(o.y0) - w(r.y1)).max(w(r.y0) - w(o.y1));
            if gap_x < w(space) && gap_y < w(space) {
                let apart = i64::try_from(gap_x.max(gap_y).max(0)).unwrap_or(i64::MAX);
                found.push((
                    cut.to_string(),
                    format!(
                        "{owner}'s {} stands {} um from its metal, where {} asks {} um of {} \
                         (rows/seams.rs)",
                        s.layer,
                        um(apart),
                        s.layer,
                        um(space),
                        cut
                    ),
                ));
                break;
            }
        }
    }
    for cap in &tech.pdk().layout.capacitors {
        if pin.layer != cap.bottom {
            continue;
        }
        for forbidden in &cap.forbidden_bottom_cuts {
            if found.iter().any(|(c, _)| c == &forbidden.cut) {
                continue;
            }
            let on: Vec<usize> = (0..shapes.len())
                .filter(|&k| shapes[k].layer == cap.bottom)
                .collect();
            let mut rects: Vec<Rect> = on.iter().map(|&k| shapes[k].rect).collect();
            rects.push(*r);
            let piece = stacking::pieces(&rects);
            let own = piece[rects.len() - 1];
            let touch =
                |a: &Rect, b: &Rect| a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1;
            let joined = shapes.iter().zip(owners).find(|(s, _)| {
                s.layer == cap.plate
                    && rects
                        .iter()
                        .enumerate()
                        .any(|(k, m)| piece[k] == own && touch(m, &s.rect))
            });
            if let Some((_, owner)) = joined {
                found.push((
                    forbidden.cut.clone(),
                    format!(
                        "its metal is of {owner}'s MIM capacitor's bottom plate, on {}, which {}'s \
                         decks reach from above alone: no {} on it ({})",
                        cap.bottom,
                        tech.name(),
                        forbidden.cut,
                        forbidden.rules.join(", ")
                    ),
                ));
            }
        }
    }
    let order = route_layers(tech)?;
    found.sort_by_key(|(cut, _)| order.iter().position(|l| l == cut));
    Ok(found)
}

/// The other layers of the routing ([`route_layers`]) that an object of a
/// cell's shape on `layer`, one of [`object_layers`], stands for,
/// each with its space of its own there (`Open::also`): each
/// on `layer`'s GDS layer ([`seams::aliases`]), which the decks can't tell
/// from it, as a sky130A top plate's cut, `capm_via`, is a via3 to them;
/// and each that the seam's space between `layer` and it
/// ([`seams::space`], with `drawn` the layers that the row's cells draw)
/// holds further than the rules' space between the two
/// (`spacing::layer_space`), which an order keeps from an object of
/// `layer` alone, as a top plate, capm, asks via3 0.4 um, via2 0.14 and m3
/// 0.5 on sky130A; each with the seam's space there, which the order
/// completion tests a route of that layer at (`order_candidates`), and an
/// order keeps where it is more than the layer's own space, which it keeps
/// from an object that stands for the layer anyway. So a parent's route on
/// such a layer doesn't pass over the shape, as over a cell that fills the
/// layer, and keeps the decks' space from it. Neither sky130A's nor
/// gf180mcuD's descriptor gives one for a layer of [`object_layers`] as it
/// is; its test varies sky130A so that capm shares m4's GDS layer.
fn open_also(
    tech: &Tech,
    least: LeastRows,
    layer: &str,
    drawn: &BTreeSet<&str>,
) -> Result<Vec<(String, i64)>> {
    let aliases = seams::aliases(tech, layer);
    let mut found = Vec::new();
    for route in route_layers(tech)? {
        if route == layer {
            continue;
        }
        let space = seams::space(tech, least, layer, route, drawn)?;
        if !aliases.contains(&route) && space <= spacing::layer_space(tech, layer, route)? {
            continue;
        }
        found.push((route.to_string(), space));
    }
    Ok(found)
}

/// `cells` as a row of cells, no lone cell on its own axis, with the
/// layers that its bound stands for ([`bound_stands`]) and the spaces that
/// it keeps from the routing's shapes ([`bound_spaces`]), of each cell's
/// shapes on the layers that it fills, from the box of the cells' boxes,
/// which no move of the row changes; and each pin with the cuts that no via
/// may draw on it ([`no_cuts`]), of every shape of the row's cells where
/// they stand, which a meet that moves a mirrored row's halves apart gives
/// again (`met`).
fn bounded(tech: &Tech, least: LeastRows, mut cells: Vec<Placed>) -> Result<Drawn> {
    let shapes: Vec<Shape> = cells.iter().flat_map(|c| c.shapes.clone()).collect();
    // Each shape on a layer that the row reads no cell's own shapes on, of
    // every shape of the row's cells.
    let objects = object_layers(tech);
    let filled: Vec<Shape> = shapes
        .iter()
        .filter(|s| !objects.contains(&s.layer))
        .cloned()
        .collect();
    let owners: Vec<String> = cells
        .iter()
        .flat_map(|c| std::iter::repeat_n(c.instance.clone(), c.shapes.len()))
        .collect();
    let owned: Vec<&str> = owners.iter().map(String::as_str).collect();
    let drawn: BTreeSet<&str> = shapes.iter().map(|s| s.layer.as_str()).collect();
    let bbox = devices::bounding(cells.iter().map(|c| c.bbox))?;
    let layers = bound_stands(tech, &filled);
    let bound_spaces = bound_spaces(tech, least, &filled, &drawn, &bbox, &layers)?;
    let asks = cut_asks(tech, least, &drawn)?;
    let crosses = crosses(tech, least, &drawn)?;
    for cell in &mut cells {
        for pin in &mut cell.pins {
            if let Some(region) = &pin.site_region {
                let mut merged: Vec<(String, String)> = Vec::new();
                for rect in region.rects() {
                    let slab_shape = Shape::new(&pin.shape.layer, rect, &pin.shape.net);
                    for entry in no_cuts(tech, &asks, &shapes, &owned, &slab_shape)? {
                        if !merged.iter().any(|(cut, _)| cut == &entry.0) {
                            merged.push(entry);
                        }
                    }
                }
                pin.no_cuts = merged;
            } else {
                pin.no_cuts = no_cuts(tech, &asks, &shapes, &owned, &pin.shape)?;
            }
        }
        for open in &mut cell.open {
            open.also = open_also(tech, least, &open.shape.layer, &drawn)?;
        }
    }
    Ok(Drawn {
        cells,
        axis: false,
        layers,
        bound_spaces,
        crosses,
    })
}

/// A row of cells of a frame, as [`met`] reads and moves it: its name, its
/// declaration and its cells as placed.
pub struct Named<'a> {
    pub name: String,
    pub declared: &'a Instances,
    pub drawn: Drawn,
}

/// The pins of a meet that touch: of its `a` row's and of its `b` row's,
/// each pair at one place across, left to right.
pub type Pairs = Vec<(PinAt, PinAt)>;

struct NamedRowScope<'a> {
    row: &'a Named<'a>,
    pins: &'a Pins,
}

impl<'a> NamedRowScope<'a> {
    fn in_half(&self, k: usize) -> bool {
        let split = self.row.declared.left.len();
        match self.pins.half {
            Half::Whole => true,
            Half::Left => k < split,
            Half::Right => k >= split,
        }
    }
}

impl FilterScope for NamedRowScope<'_> {
    fn scope_name(&self) -> String {
        what_moves(self.pins)
    }

    fn is_device_row(&self) -> bool {
        false
    }

    fn has_device(&self, device: &str) -> bool {
        self.row
            .drawn
            .cells
            .iter()
            .enumerate()
            .filter(|(k, _)| self.in_half(*k))
            .any(|(_, c)| c.instance == device)
    }

    fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
        let Some(cell) = self
            .row
            .drawn
            .cells
            .iter()
            .enumerate()
            .filter(|(k, _)| self.in_half(*k))
            .find(|(_, c)| c.instance == device)
            .map(|(_, c)| c)
        else {
            return Vec::new();
        };
        cell.pins
            .iter()
            .filter(|p| p.port == terminal)
            .map(|p| p.shape.net.as_str())
            .collect()
    }
}

fn collect_pin_candidates<'a>(
    row: &'a Named<'a>,
    pins: &Pins,
) -> (Vec<PinAt>, Vec<SiteCandidate<'a>>) {
    let split = row.declared.left.len();
    let mut locations = Vec::new();
    let mut candidates = Vec::new();
    for (k, cell) in row.drawn.cells.iter().enumerate() {
        let inside = match pins.half {
            Half::Whole => true,
            Half::Left => k < split,
            Half::Right => k >= split,
        };
        if !inside {
            continue;
        }
        for (j, pin) in cell.pins.iter().enumerate() {
            if pin.shape.net == pins.net {
                let idx = locations.len();
                locations.push(PinAt { cell: k, pin: j });
                candidates.push(SiteCandidate {
                    index: idx,
                    device: cell.instance.as_str(),
                    terminal: pin.port.as_str(),
                    site_key: pin.site_key.as_str(),
                    optional_site: pin.optional_site,
                    checked_site: pin.checked_site,
                });
            }
        }
    }
    (locations, candidates)
}

/// The pins of `row` selected by `pins` (its half, net, and optional
/// `only`/`without`/`only_sites`/`without_sites` filter), left to right by
/// their middles across, those of one middle by their layers, so that two sets'
/// pins at one place pair layer by layer, whatever order their cells hold them
/// in. Default sets exclude optional sites on checked child blocks.
fn pins_of(row: &Named<'_>, pins: &Pins) -> Vec<PinAt> {
    let (locations, candidates) = collect_pin_candidates(row, pins);
    let scope = NamedRowScope { row, pins };
    let Ok(selected) =
        resolve_pin_site_filter(&candidates, &pins.net, pins.filter.as_ref(), &scope, true)
    else {
        return Vec::new();
    };
    let mut found: Vec<PinAt> = selected.into_iter().map(|idx| locations[idx]).collect();
    let middle = |at: &PinAt| {
        let r = row.drawn.pin(*at).shape.rect;
        i128::from(r.x0) + i128::from(r.x1)
    };
    found.sort_by_key(|at| {
        let layer = row.drawn.pin(*at).shape.layer.clone();
        (middle(at), layer, *at)
    });
    found
}

/// Validates `pins.filter` (if any) against the cells, pins, and checked sites
/// of `row`.
fn check_filter(row: &Named<'_>, pins: &Pins) -> std::result::Result<(), String> {
    if pins.filter.is_none() {
        return Ok(());
    }
    let (_, candidates) = collect_pin_candidates(row, pins);
    let scope = NamedRowScope { row, pins };
    resolve_pin_site_filter(&candidates, &pins.net, pins.filter.as_ref(), &scope, true)?;
    Ok(())
}

/// A set of pins as a refusal names it: "pins of topp in the left half of
/// row arrays", or "pins of fb (only X3.y) in row cells".
fn pins_named(pins: &Pins) -> String {
    match &pins.filter {
        None => format!("pins of {} in {}", pins.net, what_moves(pins)),
        Some(filter) => {
            format!(
                "pins of {} ({} {}) in {}",
                pins.net,
                filter.keyword(),
                filter.display_items().join(", "),
                what_moves(pins)
            )
        }
    }
}

/// A statement that places a row of cells across by its pins, as [`met`]
/// reads it: a meet, whose pins are to touch, or a line-up, which joins
/// nothing.
#[derive(Clone, Copy)]
enum Across<'s> {
    Meet(&'s Meet),
    LineUp(&'s LineUp),
}

impl<'s> Across<'s> {
    /// The pins of the row that stands.
    fn a(self) -> &'s Pins {
        match self {
            Across::Meet(meet) => &meet.a,
            Across::LineUp(line_up) => &line_up.a,
        }
    }

    /// The pins of the row, or of the half, that it moves.
    fn b(self) -> &'s Pins {
        match self {
            Across::Meet(meet) => &meet.b,
            Across::LineUp(line_up) => &line_up.b,
        }
    }

    /// Whether it is a line-up.
    fn lines_up(self) -> bool {
        matches!(self, Across::LineUp(_))
    }

    /// Where it was written and as its layout writes it, which its
    /// refusals stand after.
    fn code(self) -> String {
        match self {
            Across::Meet(meet) => located(&meet.source, &meet_repr(meet)),
            Across::LineUp(line_up) => located(&line_up.source, &line_up_repr(line_up)),
        }
    }

    /// The `RowsError` of `words`, after its code.
    fn refused(self, words: String) -> Error {
        Error::Rows(format!("{}: {words}", self.code()))
    }
}

/// What a line-up whose move disagrees with another statement's is to
/// write instead.
const ONE_PLACE: &str =
    "a row of cells stands at one place across, so keep one of the two statements";

/// What a line-up whose move of a mirrored row's half disagrees with
/// another statement's move of the other half is to write instead.
const MIRRORED_HALVES: &str = "a mirrored row's halves move as mirror images, so keep one of \
                               the two statements, or line up pins that stand at mirror places";

fn edge_word(edge: port::Edge) -> &'static str {
    match edge {
        port::Edge::TOP => "top",
        port::Edge::BOTTOM => "bottom",
        port::Edge::LEFT => "left",
        port::Edge::RIGHT => "right",
        port::Edge::EDGE_UNSPECIFIED => "unspecified",
    }
}

fn site_occurrence_label(row: &Named<'_>, at: PinAt) -> String {
    let cell = &row.drawn.cells[at.cell];
    let pin = &cell.pins[at.pin];
    if pin.site_key.is_empty() {
        format!("{}.{}", cell.instance, pin.port)
    } else {
        format!("{}.{} (site {:?})", cell.instance, pin.port, pin.site_key)
    }
}

/// Resolves the pins of `row` selected by `pins` for a `meet` facing side
/// `facing` (`port::Edge::BOTTOM` on the upper row, `port::Edge::TOP` on the
/// lower row):
/// - Every selected checked site MUST offer `facing` in `site_mating_ends` and
///   aligns by its designated strip's centre x (`site_designated_rect`, NOT
///   its full bounding box). Never silently filters out sites lacking `facing`.
/// - A two-ended site contributes once via its facing end.
/// - Legacy/unchecked pins continue to align by `pin.shape.rect`.
/// - Sorts by `(end_centre_x * 2, layer, PinAt)` in exact units and rejects
///   tied centre x on the same layer when a checked site is involved.
fn meet_pins_of(
    row: &Named<'_>,
    pins: &Pins,
    facing: port::Edge,
    meet: &Meet,
) -> Result<Vec<(PinAt, Rect)>> {
    let refused = |words: String| Across::Meet(meet).refused(words);
    let (locations, candidates) = collect_pin_candidates(row, pins);
    let scope = NamedRowScope { row, pins };
    let selected =
        match resolve_pin_site_filter(&candidates, &pins.net, pins.filter.as_ref(), &scope, true) {
            Ok(selected) => selected,
            Err(_) => return Ok(Vec::new()),
        };
    let mut found: Vec<(PinAt, Rect)> = Vec::with_capacity(selected.len());
    for idx in selected {
        let at = locations[idx];
        let pin = row.drawn.pin(at);
        if pin.checked_site {
            let has_facing = pin
                .site_mating_ends
                .iter()
                .any(|e| e.side.as_known() == Some(facing));
            if !has_facing {
                let offered: Vec<&str> = pin
                    .site_mating_ends
                    .iter()
                    .filter_map(|e| e.side.as_known().map(edge_word))
                    .collect();
                let offered_desc = if offered.is_empty() {
                    "(has no mating offers)".to_string()
                } else {
                    format!("(offers only {:?})", offered)
                };
                return Err(refused(format!(
                    "selected site {} in {} has no mating offer on its facing {:?} side \
                     {offered_desc}: declare `reaches(...)` / `continuable(...)` on that side or \
                     narrow the selection with `only_sites`",
                    site_occurrence_label(row, at),
                    what_moves(pins),
                    edge_word(facing)
                )));
            }
            let Some(strip) = pin.site_designated_rect else {
                return Err(refused(format!(
                    "selected site {} in {} offers {:?} but has no designated strip rectangle",
                    site_occurrence_label(row, at),
                    what_moves(pins),
                    edge_word(facing)
                )));
            };
            found.push((at, strip));
        } else {
            found.push((at, pin.shape.rect));
        }
    }
    found.sort_by_key(|(at, rect)| {
        let mid2 = i128::from(rect.x0) + i128::from(rect.x1);
        let layer = row.drawn.pin(*at).shape.layer.clone();
        (mid2, layer, *at)
    });
    for pair in found.windows(2) {
        let ((at1, r1), (at2, r2)) = (pair[0], pair[1]);
        let (p1, p2) = (row.drawn.pin(at1), row.drawn.pin(at2));
        if !(p1.checked_site || p2.checked_site) {
            continue;
        }
        let mid1 = i128::from(r1.x0) + i128::from(r1.x1);
        let mid2 = i128::from(r2.x0) + i128::from(r2.x1);
        if mid1 == mid2 && p1.shape.layer == p2.shape.layer {
            let x_desc = if mid1 % 2 == 0 {
                format!("{} nm", mid1 / 2)
            } else {
                format!("{}.5 nm", mid1 / 2)
            };
            return Err(refused(format!(
                "ambiguous facing ends in {} on layer {:?}: {} and {} share the same offered-end \
                 centre x = {x_desc}",
                what_moves(pins),
                p1.shape.layer,
                site_occurrence_label(row, at1),
                site_occurrence_label(row, at2)
            )));
        }
    }
    Ok(found)
}

/// The move across, `dx`, that puts the middles of `meet`'s `b` pins, of
/// `rows[b]`, at the middles of its `a` pins, of `rows[a]`, each pair at
/// one place, refused where no one move does so on the grid.
fn meeting(tech: &Tech, rows: &[Named<'_>], a: usize, b: usize, meet: &Meet) -> Result<i64> {
    let refused = |words: String| Across::Meet(meet).refused(words);
    let (facing_a, facing_b) = if a < b {
        (port::Edge::BOTTOM, port::Edge::TOP)
    } else {
        (port::Edge::TOP, port::Edge::BOTTOM)
    };
    let theirs = meet_pins_of(&rows[a], &meet.a, facing_a, meet)?;
    let ours = meet_pins_of(&rows[b], &meet.b, facing_b, meet)?;
    if theirs.is_empty() || ours.is_empty() {
        let none = if theirs.is_empty() { &meet.a } else { &meet.b };
        return Err(refused(format!("there are no {}", pins_named(none))));
    }
    if theirs.len() != ours.len() {
        return Err(refused(format!(
            "the {} are {} and the {} {}: each pin of one stands at one of the other",
            pins_named(&meet.a),
            theirs.len(),
            pins_named(&meet.b),
            ours.len()
        )));
    }
    let mut twice: Option<i128> = None;
    for ((x, r), (y, t)) in theirs.iter().zip(&ours) {
        let (p, q) = (rows[a].drawn.pin(*x), rows[b].drawn.pin(*y));
        for (pin, inst, net) in [
            (p, &rows[a].drawn.cells[x.cell].instance, &meet.a.net),
            (q, &rows[b].drawn.cells[y.cell].instance, &meet.b.net),
        ] {
            if pin.site_designated_rect.is_none()
                && pin.site_region.as_ref().is_some_and(|r| !r.is_rectangle())
            {
                let site_desc = if pin.site_key.is_empty() {
                    String::new()
                } else {
                    format!(" site {}", quoted(&pin.site_key))
                };
                return Err(refused(format!(
                    "{inst}'s{site_desc} pin of {net} is nonrectangular: `meet` requires \
                     rectangular access sites",
                )));
            }
        }
        if p.shape.layer != q.shape.layer {
            return Err(refused(format!(
                "{}'s pin of {} is on {} and {}'s on {}: pins join by touching on one layer",
                rows[a].drawn.cells[x.cell].instance,
                meet.a.net,
                p.shape.layer,
                rows[b].drawn.cells[y.cell].instance,
                q.shape.layer
            )));
        }
        let apart = i128::from(r.x0) + i128::from(r.x1) - i128::from(t.x0) - i128::from(t.x1);
        match twice {
            Some(first) if first != apart => {
                return Err(refused(format!(
                    "the {} stand unlike the {}: no one move puts each at one place with one of \
                     the other",
                    pins_named(&meet.b),
                    pins_named(&meet.a)
                )));
            }
            _ => twice = Some(apart),
        }
    }
    let twice = twice.expect("a pair of pins");
    let step = 2 * i128::from(tech.grid());
    if twice.rem_euclid(step) != 0 {
        return Err(refused(format!(
            "the middles of the {} and the {} stand an odd number of {}'s {} nm grid steps \
             apart, so they can't stand at one place: make a pin a grid step wider or narrower",
            pins_named(&meet.a),
            pins_named(&meet.b),
            tech.name(),
            tech.grid()
        )));
    }
    reached(twice / 2, "a cell")
}

/// The move across, `dx`, that puts the middle of `line_up`'s `b` pins, of
/// `rows[b]`, at the middle of its `a` pins, of `rows[a]`, rounded towards
/// zero to the grid: a set's middle halfway between the middles of its
/// leftmost pin and of its rightmost, pins on every layer counted, which
/// may stand a fraction of a grid step from the other's. Refused where a
/// set has no pins.
fn lining_up(tech: &Tech, rows: &[Named<'_>], a: usize, b: usize, line_up: &LineUp) -> Result<i64> {
    let theirs = pins_of(&rows[a], &line_up.a);
    let ours = pins_of(&rows[b], &line_up.b);
    if theirs.is_empty() || ours.is_empty() {
        let none = if theirs.is_empty() {
            &line_up.a
        } else {
            &line_up.b
        };
        return Err(Across::LineUp(line_up).refused(format!(
            "there are no {}: a line_up places a row by its cells' pins on the net, so name a \
             net that the cells of {} have pins on",
            pins_named(none),
            what_moves(none)
        )));
    }
    // Four times a set's middle: twice its leftmost pin's middle and twice
    // its rightmost's, as `pins_of` sorts them by their middles.
    let four = |row: &Named<'_>, pins: &[PinAt]| -> i128 {
        let twice = |at: &PinAt| {
            let r = row.drawn.pin(*at).shape.rect;
            i128::from(r.x0) + i128::from(r.x1)
        };
        twice(pins.first().expect("a pin")) + twice(pins.last().expect("a pin"))
    };
    let grid = i128::from(tech.grid());
    // Division rounds towards zero, and so the move.
    let apart = four(&rows[a], &theirs) - four(&rows[b], &ours);
    reached(apart / (4 * grid) * grid, "a cell")
}

/// The row of cells, or the half of one, whose pins `pins` are, as a
/// refusal names it: "row arrays", "the left half of row arrays".
fn what_moves(pins: &Pins) -> String {
    match pins.half {
        Half::Whole => format!("row {}", pins.row),
        Half::Left => format!("the left half of row {}", pins.row),
        Half::Right => format!("the right half of row {}", pins.row),
    }
}

/// The rows of cells `rows` placed across by `meets` and `line_ups`: of
/// each, the row that its `b` names moved across, a row without an axis
/// whole and a mirrored row's half that it names with that half's image
/// the other way; a meet's so that the middles across of `b`'s pins on its
/// net stand at those of `a`'s, the two sets as many, left to right
/// ([`meeting`]), and a line-up's so that the middle of `b`'s set stands
/// at the middle of `a`'s, rounded towards zero to the grid
/// ([`lining_up`]); a row once the rows that the meets and line-ups that
/// move it read stand, in one order of both. Each meet's pairs of pins,
/// `a`'s and `b`'s, which are to touch, in `meets`' order; a line-up's
/// pins pair with none, as it joins nothing.
///
/// Refused, a `RowsError` after the statement's source and its code,
/// where it can't be placed: a row that is no row of cells of `rows`, a
/// statement of a row with itself, two nets, a half of a row without an
/// axis, `b` the whole of a mirrored row (a half moves with its image),
/// statements that place rows each by the other, through either word, sets
/// of no pins; of a meet, sets of unlike numbers, pins on two layers,
/// which touching doesn't join, pins spaced unlike, and middles that the
/// grid keeps apart; two statements that move one row or half by
/// different amounts, of either word, a mirrored row's halves moved other
/// than each the other's image, a lone cell on its own axis moved off it,
/// and halves moved nearer than their boxes or the rules between their
/// shapes allow. A meet's refusals are in its own words, and a line-up's
/// say what to write instead.
pub fn met(
    tech: &Tech,
    least: LeastRows,
    rows: &mut [Named<'_>],
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Result<Vec<Pairs>> {
    let statements: Vec<Across<'_>> = (meets.iter().map(Across::Meet))
        .chain(line_ups.iter().map(Across::LineUp))
        .collect();
    let at: BTreeMap<String, usize> = rows
        .iter()
        .enumerate()
        .map(|(k, r)| (r.name.clone(), k))
        .collect();
    let index = |name: &str| at.get(name).copied();
    for &statement in &statements {
        let (a, b) = (statement.a(), statement.b());
        for pins in [a, b] {
            let Some(k) = index(&pins.row) else {
                return Err(statement.refused(match statement {
                    Across::Meet(_) => format!(
                        "{} is no row of cells of the frame: a meet joins cells' pins",
                        quoted(&pins.row)
                    ),
                    Across::LineUp(_) => format!(
                        "{} is no row of cells of the frame: a line_up places a row of cells by \
                         its cells' pins, so name one of the frame's rows of cells",
                        quoted(&pins.row)
                    ),
                }));
            };
            if pins.half != Half::Whole && rows[k].declared.right.is_none() {
                let words = format!("row {} has no axis, and so no halves", pins.row);
                return Err(statement.refused(match statement {
                    Across::Meet(_) => words,
                    Across::LineUp(_) => format!(
                        "{words}: name it whole, {}",
                        pins_repr(&Pins {
                            half: Half::Whole,
                            ..pins.clone()
                        })
                    ),
                }));
            }
            if let Err(words) = check_filter(&rows[k], pins) {
                return Err(statement.refused(words));
            }
        }
        if a.row == b.row {
            return Err(statement.refused(match statement {
                Across::Meet(_) => format!("it joins row {} to itself", a.row),
                Across::LineUp(_) => format!(
                    "it lines up row {} with itself: a line_up moves its row b to its row a, so \
                     name two rows",
                    a.row
                ),
            }));
        }
        if a.net != b.net {
            return Err(statement.refused(match statement {
                Across::Meet(_) => format!(
                    "it joins pins of {} to pins of {}, which touching would short: a meet joins \
                     one net's pins",
                    a.net, b.net
                ),
                Across::LineUp(_) => format!(
                    "it lines up pins of {} with pins of {}: a line_up lines up the pins of one \
                     net, which a wire of the net joins, so name one net in both sets",
                    a.net, b.net
                ),
            }));
        }
        let k = index(&b.row).expect("a row of cells");
        if b.half == Half::Whole && rows[k].declared.right.is_some() {
            return Err(statement.refused(format!(
                "it would move mirrored row {} whole, off the axis: name the half that it moves, \
                 with its image, left({}) or right({})",
                b.row, b.row, b.row
            )));
        }
    }
    // Verify facing offers and uniqueness of placed site participation across
    // all `meet` statements (including whole-row vs half-row overlap and
    // same-seam / site-filtered meets).
    let uses_sites = |filter: &Option<crate::declarations::PinFilter>| {
        matches!(
            filter,
            Some(
                crate::declarations::PinFilter::OnlySites(_)
                    | crate::declarations::PinFilter::WithoutSites(_)
            )
        ) || matches!(
            filter,
            Some(
                crate::declarations::PinFilter::Only(list)
                    | crate::declarations::PinFilter::Without(list)
            ) if list.iter().any(|p| p.site.is_some())
        )
    };
    let mut seen_meet_sites: BTreeMap<(usize, PinAt), (usize, usize, String, bool)> =
        BTreeMap::new();
    for meet in meets {
        let (a_idx, b_idx) = (
            index(&meet.a.row).expect("a row of cells"),
            index(&meet.b.row).expect("a row of cells"),
        );
        let seam = (a_idx.min(b_idx), a_idx.max(b_idx));
        let meet_uses_sites = uses_sites(&meet.a.filter) || uses_sites(&meet.b.filter);
        let (facing_a, facing_b) = if a_idx < b_idx {
            (port::Edge::BOTTOM, port::Edge::TOP)
        } else {
            (port::Edge::TOP, port::Edge::BOTTOM)
        };
        let theirs = meet_pins_of(&rows[a_idx], &meet.a, facing_a, meet)?;
        let ours = meet_pins_of(&rows[b_idx], &meet.b, facing_b, meet)?;
        let code = Across::Meet(meet).code();
        for (row_idx, list) in [(a_idx, &theirs), (b_idx, &ours)] {
            for &(pin_at, _) in list {
                let pin = rows[row_idx].drawn.pin(pin_at);
                let is_checked =
                    pin.checked_site || pin.site_region.is_some() || !pin.site_key.is_empty();
                if let Some((prev_lo, prev_hi, prev_code, prev_uses_sites)) =
                    seen_meet_sites.get(&(row_idx, pin_at))
                    && ((*prev_lo, *prev_hi) == seam
                        || meet_uses_sites
                        || *prev_uses_sites
                        || is_checked)
                {
                    return Err(Across::Meet(meet).refused(format!(
                        "placed site {} in row {} already participates in {prev_code} and cannot \
                         participate in more than one `meet`: a placed site may participate in at \
                         most one meet",
                        site_occurrence_label(&rows[row_idx], pin_at),
                        rows[row_idx].name
                    )));
                }
                seen_meet_sites.insert(
                    (row_idx, pin_at),
                    (seam.0, seam.1, code.clone(), meet_uses_sites),
                );
            }
        }
    }
    // The rows that the meets and line-ups move, each once all that the
    // statements that move it read stand.
    let mut moved: BTreeSet<String> = statements.iter().map(|s| s.b().row.clone()).collect();
    while !moved.is_empty() {
        let next = moved.iter().find(|row| {
            statements
                .iter()
                .filter(|s| s.b().row == **row)
                .all(|s| !moved.contains(&s.a().row))
        });
        let Some(next) = next.cloned() else {
            // Every row left waits for another row left: walk from one to
            // a row that a statement moving it reads, until a row repeats,
            // so that the refusal names a cycle and none of the rows that
            // only wait for it.
            let waits_for = |row: &str| -> &str {
                (statements.iter())
                    .find(|s| s.b().row == row && moved.contains(&s.a().row))
                    .map(|s| s.a().row.as_str())
                    .expect("a row left waits for another row left")
            };
            let mut path: Vec<&str> = Vec::new();
            let mut row = moved.iter().next().expect("a row left").as_str();
            while !path.contains(&row) {
                path.push(row);
                row = waits_for(row);
            }
            let start = path.iter().position(|r| *r == row).expect("a repeated row");
            let cycle: BTreeSet<&str> = path[start..].iter().copied().collect();
            // The statements between two rows of the cycle, meets first, as
            // `statements` holds them.
            let stuck: Vec<Across<'_>> = (statements.iter().copied())
                .filter(|s| {
                    cycle.contains(s.b().row.as_str()) && cycle.contains(s.a().row.as_str())
                })
                .collect();
            let first = *stuck.first().expect("a statement of the cycle");
            let rows = cycle.iter().copied().collect::<Vec<_>>().join(", ");
            let words = if stuck.iter().any(|s| s.lines_up()) {
                let by = if stuck.iter().all(|s| s.lines_up()) {
                    "line_ups"
                } else {
                    "meets and line_ups"
                };
                format!(
                    "the {by} place rows {rows} each by another: each moves its row b to its row \
                     a, which stands first, so leave one of these rows unmoved, the b of none of \
                     them"
                )
            } else {
                format!(
                    "the meets place rows {rows} each by another: a meet's row b moves to its \
                     row a, which stands first"
                )
            };
            return Err(first.refused(words));
        };
        moved.remove(&next);
        let b = index(&next).expect("a row of cells");
        // Each statement's move of the row or of its half, meets first.
        let mut whole: Option<(Across<'_>, i64)> = None;
        let mut halves: [Option<(Across<'_>, i64)>; 2] = [None, None];
        for &statement in statements.iter().filter(|s| s.b().row == next) {
            let a = index(&statement.a().row).expect("a row of cells");
            let dx = match statement {
                Across::Meet(meet) => meeting(tech, rows, a, b, meet)?,
                Across::LineUp(line_up) => lining_up(tech, rows, a, b, line_up)?,
            };
            let slot = match statement.b().half {
                Half::Whole => &mut whole,
                Half::Left => &mut halves[0],
                Half::Right => &mut halves[1],
            };
            match *slot {
                Some((other, before)) if before != dx => {
                    let words = format!(
                        "it moves the {} by {dx} nm, where {} moves them by {before} nm",
                        pins_named(statement.b()),
                        other.code()
                    );
                    return Err(
                        statement.refused(if statement.lines_up() || other.lines_up() {
                            format!("{words}: {ONE_PLACE}")
                        } else {
                            words
                        }),
                    );
                }
                _ => *slot = Some((statement, dx)),
            }
        }
        let split = rows[b].declared.left.len();
        let drawn = &rows[b].drawn;
        let cells: Vec<Placed> = match (whole, halves) {
            (Some((m, dx)), _) if dx != 0 && drawn.axis => {
                let off = format!(
                    "it would move {}, which stands with its own axis on the frame's, {dx} nm off \
                     it",
                    drawn.cells[0].instance
                );
                return Err(m.refused(match m {
                    Across::Meet(_) => format!(
                        "{off}: a meet moves the row that it meets the cell's pins with, as its b"
                    ),
                    Across::LineUp(_) => format!(
                        "{off}: line up the other row with the cell's pins instead, the cell's \
                         as a and the other row's as b"
                    ),
                }));
            }
            (Some((_, dx)), _) => drawn
                .cells
                .iter()
                .map(|c| c.across(dx))
                .collect::<Result<_>>()?,
            (None, [Some((l, left)), Some((r, right))]) if left != -right => {
                let words = format!(
                    "it moves the right half of mirrored row {next} by {right} nm, where {} moves \
                     its left half by {left} nm, of which the right's mirror image is {} nm",
                    l.code(),
                    -left
                );
                return Err(r.refused(if l.lines_up() || r.lines_up() {
                    format!("{words}: {MIRRORED_HALVES}")
                } else {
                    words
                }));
            }
            (None, [left, right]) => {
                let (m, dx) = left
                    .or(right.map(|(m, dx)| (m, -dx)))
                    .expect("a statement of a half");
                let cells: Vec<Placed> = drawn
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(k, c)| c.across(if k < split { dx } else { -dx }))
                    .collect::<Result<_>>()?;
                let (lefts, rights) = cells.split_at(split);
                let inner = |c: &[Placed], right: bool| -> Result<i64> {
                    let edges = c.iter().map(|p| if right { p.bbox.x0 } else { p.bbox.x1 });
                    if right {
                        crate::least(edges)
                    } else {
                        crate::most(edges)
                    }
                };
                let (inside, outside) = (inner(lefts, false)?, inner(rights, true)?);
                // As the halves stand once moved: edge to edge at the axis
                // where their innermost cells abut there, else by the rules.
                let need = if inside > outside {
                    None
                } else if halves_clear(tech, least, lefts, rights)? {
                    Some(0)
                } else {
                    // What the rules ask of every two cells, which asks more
                    // wherever `halves_clear` finds a pair that doesn't hold.
                    Some(beside_cells(tech, least, &refs(lefts), &refs(rights))?)
                };
                if need != Some(0) {
                    let how = match need {
                        None => format!("their boxes {} nm across each other", inside - outside),
                        Some(need) => format!(
                            "{need} nm nearer each other than the rules between their shapes \
                             allow"
                        ),
                    };
                    let words = format!(
                        "it moves the halves of mirrored row {next} {dx} nm towards the axis \
                         each, {how}"
                    );
                    return Err(m.refused(match m {
                        Across::Meet(_) => words,
                        Across::LineUp(_) => format!(
                            "{words}: they stand no nearer the axis than the rules place them, so \
                             line up the other row with this half instead, the half's pins as a"
                        ),
                    }));
                }
                cells
            }
        };
        // The halves moved apart move their cells' metal within the row's
        // box: the bound's spaces again.
        rows[b].drawn = Drawn {
            axis: rows[b].drawn.axis,
            ..bounded(tech, least, cells)?
        };
    }
    let mut pairs = Vec::with_capacity(meets.len());
    for meet in meets {
        let (a, b) = (
            index(&meet.a.row).expect("a row of cells"),
            index(&meet.b.row).expect("a row of cells"),
        );
        let (facing_a, facing_b) = if a < b {
            (port::Edge::BOTTOM, port::Edge::TOP)
        } else {
            (port::Edge::TOP, port::Edge::BOTTOM)
        };
        let theirs = meet_pins_of(&rows[a], &meet.a, facing_a, meet)?;
        let ours = meet_pins_of(&rows[b], &meet.b, facing_b, meet)?;
        pairs.push(
            theirs
                .into_iter()
                .map(|(at, _)| at)
                .zip(ours.into_iter().map(|(at, _)| at))
                .collect(),
        );
    }
    Ok(pairs)
}

/// A pin of rows of cells by its row, its cell and its pin.
type MetPin = (usize, usize, usize);

/// Each pin that a meet joins, with the cuts that the pins it joins refuse
/// (`Pin::no_cuts`), the meets' pins of `pairs` taken in turn, by meet, as
/// [`met`] gives them, so that a pin refuses what every pin of metal that
/// the meets join to its own refuses: the pins of a meet touch on one
/// layer, and the decks merge their metal, so that an m4 pin met to a
/// gf180mcuD MIM capacitor's bottom plate's is the plate (MIMTM.10). Each
/// cut that a pin takes from another says so in its why, and each pin's
/// cuts stay in the order of the routing's, bottom up.
pub fn met_no_cuts(
    tech: &Tech,
    rows: &mut [Named<'_>],
    meets: &[Meet],
    pairs: &[Pairs],
) -> Result<()> {
    let index = |name: &str| rows.iter().position(|r| r.name == name);
    // Each met pin by its row, cell and pin, and the pins that it meets.
    let mut joined: BTreeMap<MetPin, BTreeSet<MetPin>> = BTreeMap::new();
    for (meet, met) in meets.iter().zip(pairs) {
        let (Some(a), Some(b)) = (index(&meet.a.row), index(&meet.b.row)) else {
            continue;
        };
        for (p, q) in met {
            let (p, q) = ((a, p.cell, p.pin), (b, q.cell, q.pin));
            joined.entry(p).or_default().insert(q);
            joined.entry(q).or_default().insert(p);
        }
    }
    let name = |rows: &[Named<'_>], (r, c, p): MetPin| {
        let cell = &rows[r].drawn.cells[c];
        format!("{}.{}.{}", rows[r].name, cell.instance, cell.pins[p].port)
    };
    let order = route_layers(tech)?;
    let mut gained: Vec<(MetPin, Vec<(String, String)>)> = Vec::new();
    for &start in joined.keys() {
        // The pins of `start`'s metal, across every meet.
        let mut seen: BTreeSet<MetPin> = [start].into();
        let mut next = vec![start];
        while let Some(at) = next.pop() {
            for &other in &joined[&at] {
                if seen.insert(other) {
                    next.push(other);
                }
            }
        }
        let (r, c, p) = start;
        let own = &rows[r].drawn.cells[c].pins[p].no_cuts;
        let mut found = own.clone();
        for &other in seen.iter().filter(|&&o| o != start) {
            let (r, c, p) = other;
            for (cut, why) in &rows[r].drawn.cells[c].pins[p].no_cuts {
                if !found.iter().any(|(c, _)| c == cut) {
                    found.push((
                        cut.clone(),
                        format!("it meets {}, which refuses {cut}: {why}", name(rows, other)),
                    ));
                }
            }
        }
        found.sort_by_key(|(cut, _)| order.iter().position(|l| l == cut));
        gained.push((start, found));
    }
    for ((r, c, p), found) in gained {
        rows[r].drawn.cells[c].pins[p].no_cuts = found;
    }
    Ok(())
}

/// The layers that a row of cells' bound stands for (`row.<name>`), sorted:
/// each conductor and each cut of the PDK but those on which the row reads
/// its cells' own shapes ([`object_layers`]), so that a layout's wire
/// passes over the row on the routing's metals and the cuts between them,
/// where the cells' own shapes are objects of their own, and nowhere else.
/// [`Drawn::layers`] adds the layers that the decks can't tell from what
/// the cells draw there.
pub fn bound_layers(tech: &Tech) -> Vec<String> {
    let cuts = tech.pdk().layout.cuts.iter().map(|c| c.name.as_str());
    let objects = object_layers(tech);
    let found: BTreeSet<&str> = tech
        .conducting()
        .chain(cuts)
        .filter(|layer| !objects.contains(*layer))
        .collect();
    found.into_iter().map(str::to_string).collect()
}

/// The layers that a row of cells' bound stands for, sorted
/// ([`Drawn::layers`]): those of [`bound_layers`], and each conductor and
/// cut on the GDS layer of a layer that the cells draw and fill
/// ([`seams::aliases`], `filled` their shapes on those), which the decks
/// can't tell from it, as a parent's via3 over a sky130A cell that draws
/// its MIM top plate's cuts, `capm_via`, would be one of them, though the
/// row reads its cells' own via3.
fn bound_stands(tech: &Tech, filled: &[Shape]) -> Vec<String> {
    let mut found: BTreeSet<String> = bound_layers(tech).into_iter().collect();
    let drawn: BTreeSet<&str> = filled.iter().map(|s| s.layer.as_str()).collect();
    for layer in drawn {
        for alias in seams::aliases(tech, layer) {
            if tech.is_conductor(alias) || tech.is_cut(alias) {
                found.insert(alias.to_string());
            }
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
#[path = "instances_tests.rs"]
mod tests;
