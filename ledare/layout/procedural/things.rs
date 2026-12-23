// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's things as the host records them, and the graph that they
//! write (proposals/done/procedural_layouts.md, "Names, handles and records"):
//! each thing that a word makes, its parts made before it, so that a part's
//! index is below its whole's; the names that they take, each once; and the
//! IR that they write, each thing at the call that makes it, a composite's
//! parts as `Design` made them and an image's copies in the order in which
//! its things hold their parts, as `Design`'s `contents` traverses a group,
//! each name with its provenance.
//!
//! A traversal walks the things with a stack of its own, never Rust's, and
//! so does a thing's drop: how deep the things nest is the script's to
//! choose, as a via may stand at a via that stands at a via.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::{Caller, Origin};
use graph_rust_proto::ledare::routing::{
    self as graph, CopperGroup, Correspondence, CoverEdge, CoverRect, Graph, HeadPairs, Junction,
    Landing, NativeAccess, Node, Pair, Pin, Segment as SegmentMessage, Via as ViaMessage,
    correspondence, cover_edge, native_access, node, pin, segment,
};
use placed_rust_proto::ledare::rows::object::Role;
use procedural_host::Place;

/// How a route point's metal meets its source's native metal (graph.proto's
/// `Pin.NativeArea`): `Design.pin`'s `native_area`, False, True or "auto".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Area {
    Off,
    Required,
    Auto,
}

/// A way along an axis: a segment's direction, an escape's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Right,
    Left,
    Up,
    Down,
}

impl Way {
    /// The way that `word` names, "right", "left", "up" or "down".
    pub fn named(word: &str) -> Option<Way> {
        Some(match word {
            "right" => Way::Right,
            "left" => Way::Left,
            "up" => Way::Up,
            "down" => Way::Down,
            _ => return None,
        })
    }

    /// Its word.
    pub fn word(self) -> &'static str {
        match self {
            Way::Right => "right",
            Way::Left => "left",
            Way::Up => "up",
            Way::Down => "down",
        }
    }

    /// Its image under `kind` (as transforms.py's `transformed` was): a mirror
    /// across x turns right and left about, one across y up and down, and a
    /// half turn both.
    pub fn under(self, kind: Transform) -> Way {
        let across = matches!(kind, Transform::MirrorX | Transform::HalfTurn);
        let along = matches!(kind, Transform::MirrorY | Transform::HalfTurn);
        match self {
            Way::Right if across => Way::Left,
            Way::Left if across => Way::Right,
            Way::Up if along => Way::Down,
            Way::Down if along => Way::Up,
            way => way,
        }
    }

    /// The way opposite it.
    pub fn opposite(self) -> Way {
        match self {
            Way::Right => Way::Left,
            Way::Left => Way::Right,
            Way::Up => Way::Down,
            Way::Down => Way::Up,
        }
    }

    /// The side of a shape that faces it, as a copper group's cover names
    /// an edge (graph.proto's `CoverEdge.Side`).
    fn side(self) -> cover_edge::Side {
        match self {
            Way::Right => cover_edge::Side::RIGHT,
            Way::Left => cover_edge::Side::LEFT,
            Way::Up => cover_edge::Side::TOP,
            Way::Down => cover_edge::Side::BOTTOM,
        }
    }

    /// Its direction as a segment's.
    fn direction(self) -> segment::Direction {
        match self {
            Way::Right => segment::Direction::RIGHT,
            Way::Left => segment::Direction::LEFT,
            Way::Up => segment::Direction::UP,
            Way::Down => segment::Direction::DOWN,
        }
    }
}

/// An edge of the cell, which a boundary stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    /// The edge that `word` names, "top", "bottom", "left" or "right".
    pub fn named(word: &str) -> Option<Edge> {
        Some(match word {
            "top" => Edge::Top,
            "bottom" => Edge::Bottom,
            "left" => Edge::Left,
            "right" => Edge::Right,
            _ => return None,
        })
    }

    /// Its word.
    pub fn word(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    /// The edge that it becomes under `kind` (as transforms.py's
    /// `transformed_side` did).
    pub fn under(self, kind: Transform) -> Edge {
        let way = match self {
            Edge::Top => Way::Up,
            Edge::Bottom => Way::Down,
            Edge::Left => Way::Left,
            Edge::Right => Way::Right,
        };
        match way.under(kind) {
            Way::Up => Edge::Top,
            Way::Down => Edge::Bottom,
            Way::Left => Edge::Left,
            Way::Right => Edge::Right,
        }
    }

    /// Its side as a boundary's.
    fn side(self) -> graph::boundary::Side {
        match self {
            Edge::Top => graph::boundary::Side::TOP,
            Edge::Bottom => graph::boundary::Side::BOTTOM,
            Edge::Left => graph::boundary::Side::LEFT,
            Edge::Right => graph::boundary::Side::RIGHT,
        }
    }
}

/// An image's transform, Stick's three words for symmetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transform {
    MirrorX,
    MirrorY,
    HalfTurn,
}

impl Transform {
    /// The transform that `word` names.
    pub fn named(word: &str) -> Option<Transform> {
        Some(match word {
            "mirror_x" => Transform::MirrorX,
            "mirror_y" => Transform::MirrorY,
            "half_turn" => Transform::HalfTurn,
            _ => return None,
        })
    }

    /// Its word.
    pub fn word(self) -> &'static str {
        match self {
            Transform::MirrorX => "mirror_x",
            Transform::MirrorY => "mirror_y",
            Transform::HalfTurn => "half_turn",
        }
    }

    /// Whether it reflects the axis `axis`: a mirror across x reflects x, one
    /// across y y, and a half turn both.
    pub fn reflects(self, axis: Axis) -> bool {
        match self {
            Transform::MirrorX => axis == Axis::X,
            Transform::MirrorY => axis == Axis::Y,
            Transform::HalfTurn => true,
        }
    }
}

/// An axis of the plane: of an image's free centre, of a via's two cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Axis {
    X,
    Y,
}

impl Axis {
    /// Its word, "x" or "y".
    pub fn word(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
        }
    }
}

/// A node at a placed source.
#[derive(Clone, Debug)]
pub(crate) struct Terminal {
    /// The rows' pin that it stands at.
    pub source: String,
    pub area: Area,
    /// The source's net, layer and window, as the rows place it.
    pub net: String,
    pub layer: String,
    pub rect: Rect,
    /// Whether its source is a pin of a row of cells' cell, which the graph
    /// holds only once something of it meets the route point, as Stick's
    /// expansion writes a cell's pin at the join that takes it, and which
    /// `interface(...)` forwards as a block port site.
    pub cell: bool,
    /// Named site key on a checked child port (empty when unnamed or legacy).
    pub site_key: String,
    /// Whether this contact comes from an `optional_sites` entry on a checked child.
    pub optional_site: bool,
    /// Exact canonical site region in parent coordinates when this route point
    /// comes from a checked child access site.
    pub site_region: Option<physical_interface::Region>,
    /// True when this route point explicitly requests a continuation (`continues = True`).
    pub continues: bool,
}

/// A via between two metals.
#[derive(Clone, Debug)]
pub(crate) struct Via {
    pub bottom: String,
    pub top: String,
    /// The node that it stands at.
    pub at: Option<Arc<Thing>>,
    /// The track that it lands on (graph.proto's `Via.on`).
    pub on: Option<On>,
    /// The axis of its two cuts, where a word states them (`cuts`).
    pub cuts: Option<Axis>,
}

/// The track that a landing stands on, between two of its vias
/// (graph.proto's `Landing`).
#[derive(Clone, Debug)]
pub(crate) enum On {
    /// A collector's, between its first tap and its last (`land`).
    Track(Arc<Thing>),
    /// The track between two vias that a script names, one via twice for
    /// a track of one (`via(..., on = (first, second))`), as Stick's
    /// expansion lands a column among the sets in its brackets.
    Between(Arc<Thing>, Arc<Thing>),
}

impl On {
    /// The things that it names: the collector, or the two vias.
    pub fn things(&self) -> Vec<&Arc<Thing>> {
        match self {
            On::Track(collector) => vec![collector],
            On::Between(first, second) => vec![first, second],
        }
    }

    /// Its message: the collector's first tap and its last, or the two
    /// vias, as named.
    fn landing(&self) -> Landing {
        let (first, second) = match self {
            On::Track(on) => match &on.kind {
                Kind::Collector(c) => (
                    c.taps.first().map(|t| t.name.clone()).unwrap_or_default(),
                    c.taps.last().map(|t| t.name.clone()).unwrap_or_default(),
                ),
                _ => (String::new(), String::new()),
            },
            On::Between(first, second) => (first.name.clone(), second.name.clone()),
        };
        Landing {
            first,
            second,
            ..Default::default()
        }
    }
}

/// A straight segment between two points.
#[derive(Clone, Debug)]
pub(crate) struct Segment {
    pub layer: String,
    pub start: Arc<Thing>,
    pub end: Arc<Thing>,
    pub way: Way,
    /// Across, in nm; 0 for its layer's least.
    pub width: i64,
    pub continues: bool,
}

/// A straight escape from a route point to the via that lands it.
#[derive(Clone, Debug)]
pub(crate) struct Access {
    pub terminal: Arc<Thing>,
    pub landing: Arc<Thing>,
    pub escape: Arc<Thing>,
    pub side: Way,
    /// The vias whose landings share its lane: a collector's, every via of
    /// its track.
    pub envelope: Vec<Arc<Thing>>,
}

/// A route point's join that reaches another's via along the track on its
/// metal (`reach`): its escape on its route point's metal, leaving it on
/// `side`, to its turn, a junction, and the piece from the turn to
/// `landing`, the via that the other route point's access, `kept`, lands on.
/// The graph holds it as its parts and a copper group of its own
/// ([`copper_group`]).
#[derive(Clone, Debug)]
pub(crate) struct Reach {
    pub terminal: Arc<Thing>,
    pub landing: Arc<Thing>,
    pub turn: Arc<Thing>,
    pub escape: Arc<Thing>,
    pub piece: Arc<Thing>,
    pub side: Way,
    /// The access that lands on `landing`, whose escape the copper group
    /// holds; no part of the reach's, as an image copies it with the reach
    /// rather than for it (images.rs, `reaches_whole`).
    pub kept: Arc<Thing>,
}

/// The name of the copper group of the reach named `reach`.
pub(crate) fn group_name(reach: &str) -> String {
    format!("{reach}.group")
}

/// The copper group (graph.proto's `CopperGroup`) of the reach `r`, named
/// `name`, as the construction catalogue's reaches state theirs
/// (routing/constructions.txtpb, `reach_upper_right` and the others): on
/// its route point's net and metal, its members the kept access's escape, the
/// reach's escape, its piece and the via, the piece's least length waived
/// for the group's other metal, and one cover owned by the turn, between
/// the reaching escape's outer edge and the via's pad's far edge along the
/// track and between the pad's edge on the escape's side and the escape's
/// end across it, each edge the member's as the solve places it. None
/// where its things aren't what a reach makes, which `reach` never gives.
pub(crate) fn copper_group(name: &str, r: &Reach) -> Option<CopperGroup> {
    let (Kind::Terminal(terminal), Kind::Segment(piece), Kind::Access(kept)) =
        (&r.terminal.kind, &r.piece.kind, &r.kept.kind)
    else {
        return None;
    };
    let edge = |member: &Arc<Thing>, way: Way| {
        MessageField::some(CoverEdge {
            member: member.name.clone(),
            side: EnumValue::from(way.side()),
            ..Default::default()
        })
    };
    // Along the track the piece runs `piece.way` from the escape to the
    // via; across it the escape runs `r.side` from its route point to the
    // track, where the via's pad stands beyond the escape's end.
    let along = (
        edge(&r.escape, piece.way.opposite()),
        edge(&r.landing, piece.way),
    );
    let across = (edge(&r.landing, r.side.opposite()), edge(&r.escape, r.side));
    let (left, right) = if piece.way == Way::Right {
        along
    } else {
        (along.1, along.0)
    };
    let (bottom, top) = if r.side == Way::Up {
        across
    } else {
        (across.1, across.0)
    };
    Some(CopperGroup {
        name: name.to_string(),
        net: terminal.net.clone(),
        layer: terminal.layer.clone(),
        members: [&kept.escape, &r.escape, &r.piece, &r.landing]
            .iter()
            .map(|t| t.name.clone())
            .collect(),
        covers: vec![CoverRect {
            owner: r.turn.name.clone(),
            left,
            bottom,
            right,
            top,
            ..Default::default()
        }],
        area_waived: vec![r.piece.name.clone()],
        ..Default::default()
    })
}

/// Terminals gathered, in their order, on one track.
#[derive(Clone, Debug)]
pub(crate) struct Collector {
    pub contacts: Vec<Arc<Thing>>,
    /// The track's metal.
    pub layer: String,
    /// Its parts as `Design.collect` holds them: each contact's access, the
    /// spine's via between two contacts among them, then the buses.
    pub members: Vec<Arc<Thing>>,
    /// The via that a column joins: the spine's, or the last tap.
    pub spine: Arc<Thing>,
    /// Each contact's via.
    pub taps: Vec<Arc<Thing>>,
    pub accesses: Vec<Arc<Thing>>,
    pub buses: Vec<Arc<Thing>>,
}

/// The image of things under a transform.
#[derive(Clone, Debug)]
pub(crate) struct Image {
    pub transform: Transform,
    pub about: (Arc<Thing>, Arc<Thing>),
    pub free: Vec<Axis>,
    /// Each thing of what it copies, in the order in which they hold their
    /// parts, with its image: a route point's the one that it is attached to.
    pub pairs: Vec<(Arc<Thing>, Arc<Thing>)>,
    /// The heads that it pairs, by their pins, where a statement names a
    /// head (correspondences.rs, `recorded_heads`; graph.proto's
    /// `HeadPairs`).
    pub heads: Vec<(String, String)>,
}

/// What a thing is.
#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Terminal(Terminal),
    Junction {
        layer: String,
        reaching: bool,
    },
    Via(Via),
    Boundary {
        layer: String,
        edge: Edge,
    },
    Segment(Segment),
    Access(Access),
    Reach(Reach),
    Collector(Collector),
    /// A rows' object of row `row`, which orders and withins name, of its
    /// role (placed.proto's `Object.Role`): the row's bound (`bound`), a
    /// tap row's rail as placed (`rail_bound`) or a pin's support
    /// (`support`).
    Bound {
        row: String,
        role: Role,
    },
    Image(Image),
}

/// A thing that a word made: its index among the things, its name, the
/// place of the call that made it and what it is in the script's words,
/// which its provenance says.
pub(crate) struct Thing {
    pub index: usize,
    pub name: String,
    pub place: Place,
    pub what: String,
    pub kind: Kind,
}

impl fmt::Debug for Thing {
    /// The thing by its kind and name alone, not its parts, which may nest
    /// as deep as a script makes them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} {} #{}>", self.word(), self.name, self.index)
    }
}

/// The things that `kind` holds, moved out of it.
fn moved_parts(kind: Kind) -> Vec<Arc<Thing>> {
    match kind {
        Kind::Segment(s) => vec![s.start, s.end],
        Kind::Via(v) => {
            v.at.into_iter()
                .chain(v.on.into_iter().flat_map(|on| match on {
                    On::Track(collector) => vec![collector],
                    On::Between(first, second) => vec![first, second],
                }))
                .collect()
        }
        Kind::Access(a) => [a.terminal, a.landing, a.escape]
            .into_iter()
            .chain(a.envelope)
            .collect(),
        Kind::Reach(r) => vec![r.terminal, r.landing, r.turn, r.escape, r.piece, r.kept],
        Kind::Collector(c) => c
            .contacts
            .into_iter()
            .chain(c.members)
            .chain([c.spine])
            .chain(c.taps)
            .chain(c.accesses)
            .chain(c.buses)
            .collect(),
        Kind::Image(i) => [i.about.0, i.about.1]
            .into_iter()
            .chain(i.pairs.into_iter().flat_map(|(a, b)| [a, b]))
            .collect(),
        Kind::Terminal(_) | Kind::Junction { .. } | Kind::Boundary { .. } | Kind::Bound { .. } => {
            Vec::new()
        }
    }
}

impl Drop for Thing {
    /// Drops the thing's parts with a stack of its own, each that no other
    /// thing holds after it, never by Rust's: a via may stand at a via that
    /// stands at a via, as deep as a script makes them.
    fn drop(&mut self) {
        let bare = || Kind::Bound {
            row: String::new(),
            role: Role::BOUND,
        };
        let mut stack = moved_parts(std::mem::replace(&mut self.kind, bare()));
        while let Some(part) = stack.pop() {
            if let Some(mut thing) = Arc::into_inner(part) {
                stack.extend(moved_parts(std::mem::replace(&mut thing.kind, bare())));
            }
        }
    }
}

impl Thing {
    /// Its kind's word, as an error names it: "route point", "via", ...
    pub fn word(&self) -> &'static str {
        match &self.kind {
            Kind::Terminal(_) => "route point",
            Kind::Junction { .. } => "junction",
            Kind::Via(_) => "via",
            Kind::Boundary { .. } => "boundary",
            Kind::Segment(_) => "segment",
            Kind::Access(_) => "access",
            Kind::Reach(_) => "reach",
            Kind::Collector(_) => "collector",
            Kind::Bound { role, .. } => match role {
                Role::RAIL => "rail_bound",
                Role::SUPPORT => "support",
                _ => "bound",
            },
            Kind::Image(_) => "image",
        }
    }

    /// Whether it is a node of the graph: a point that a segment ends at.
    pub fn is_point(&self) -> bool {
        matches!(
            self.kind,
            Kind::Terminal(_) | Kind::Junction { .. } | Kind::Via(_) | Kind::Boundary { .. }
        )
    }

    /// The metal that its own shapes are on, where it is a point of one
    /// metal or a segment: a route point's source's, a junction's, a
    /// boundary's, a segment's.
    pub fn layer(&self) -> Option<&str> {
        match &self.kind {
            Kind::Terminal(t) => Some(&t.layer),
            Kind::Junction { layer, .. } | Kind::Boundary { layer, .. } => Some(layer),
            Kind::Segment(s) => Some(&s.layer),
            _ => None,
        }
    }

    /// The things that it holds, in the order in which `Design`'s
    /// `contents` visits them: a segment's ends, a via's `at`, an access's
    /// envelope and then its landing and its escape, a reach's turn, its
    /// escape and its piece, a collector's contacts and then its members.
    pub fn parts(&self) -> Vec<&Arc<Thing>> {
        match &self.kind {
            Kind::Segment(s) => vec![&s.start, &s.end],
            Kind::Via(v) => v.at.iter().collect(),
            Kind::Access(a) => a.envelope.iter().chain([&a.landing, &a.escape]).collect(),
            Kind::Reach(r) => vec![&r.turn, &r.escape, &r.piece],
            Kind::Collector(c) => c.contacts.iter().chain(&c.members).collect(),
            _ => Vec::new(),
        }
    }
}

/// `things` and every thing that they hold, each once, in the order in
/// which `Design`'s `contents` visits a group of them: each before its
/// parts, in their order, and a part that an earlier thing holds where it
/// first is.
pub(crate) fn contents(things: &[Arc<Thing>]) -> Vec<Arc<Thing>> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack: Vec<&Arc<Thing>> = things.iter().rev().collect();
    while let Some(thing) = stack.pop() {
        if !seen.insert(thing.index) {
            continue;
        }
        found.push(thing.clone());
        stack.extend(thing.parts().into_iter().rev());
    }
    found
}

/// What the routing's words recorded: the things, the names that they
/// took, and the graph that they wrote with each name's provenance.
#[derive(Debug, Default)]
pub(crate) struct Routing {
    /// Every thing, by its index.
    pub things: Vec<Arc<Thing>>,
    /// Each name that a thing or a rows' object took, and the place of the
    /// call that took it.
    pub names: BTreeMap<String, Place>,
    /// Each contact's route point, by its source, which `contacts` and `gate`
    /// name again.
    pub contacts: BTreeMap<String, Arc<Thing>>,
    /// Each thing's index, by its name.
    by_name: BTreeMap<String, usize>,
    /// Each row's bound, by the row's name.
    pub bounds: BTreeMap<String, Arc<Thing>>,
    /// The things that the graph holds, by index.
    written: BTreeSet<usize>,
    /// The graph.
    pub graph: Graph,
    /// The provenance of the graph's names, by its list.
    pub nodes: Vec<Origin>,
    pub segments: Vec<Origin>,
    pub accesses: Vec<Origin>,
    pub orders: Vec<Origin>,
    pub correspondences: Vec<Origin>,
    pub spacings: Vec<Origin>,
    pub widths: Vec<Origin>,
    pub same_metals: Vec<Origin>,
    pub withins: Vec<Origin>,
    pub distances: Vec<Origin>,
    pub copper_groups: Vec<Origin>,
}

/// The provenance of `name`, made at `place`, which is `what`.
pub(crate) fn origin(name: &str, place: &Place, what: &str) -> Origin {
    let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    Origin {
        name: name.to_string(),
        start: bound(place.call.start),
        end: bound(place.call.end),
        what: what.to_string(),
        callers: place
            .callers
            .iter()
            .map(|caller| Caller {
                start: bound(caller.start),
                end: bound(caller.end),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

impl Routing {
    /// The place of the call that took `name`, if one did.
    pub fn named(&self, name: &str) -> Option<&Place> {
        self.names.get(name)
    }

    /// Records a thing of `kind` named `name`, which `what` says, made at
    /// `place`, after its parts, and gives it. Its name must be free: the
    /// caller checks it first ([`Routing::named`]).
    pub fn make(&mut self, name: String, place: &Place, what: String, kind: Kind) -> Arc<Thing> {
        if matches!(kind, Kind::Reach(_)) {
            self.names.insert(group_name(&name), place.clone());
        }
        let thing = Arc::new(Thing {
            index: self.things.len(),
            name: name.clone(),
            place: place.clone(),
            what,
            kind,
        });
        self.names.insert(name.clone(), place.clone());
        self.by_name.insert(name, thing.index);
        self.things.push(thing.clone());
        thing
    }

    /// The thing named `name`, if one is.
    pub fn thing(&self, name: &str) -> Option<&Arc<Thing>> {
        self.by_name.get(name).and_then(|&i| self.things.get(i))
    }

    /// Writes `things` into the graph, and every thing that they hold that
    /// it doesn't hold yet, in `Design`'s order ([`contents`]): so a
    /// route point at a cell's pin, which its word doesn't write, enters it
    /// with the first thing written that holds it.
    pub fn write(&mut self, things: &[Arc<Thing>]) {
        let mut stack: Vec<Arc<Thing>> = things.iter().rev().cloned().collect();
        while let Some(thing) = stack.pop() {
            if !self.written.insert(thing.index) {
                continue;
            }
            self.emit(&thing);
            stack.extend(thing.parts().into_iter().rev().cloned());
        }
    }

    /// The graph's item of `thing`, with its provenance: a node, a segment,
    /// an access, a correspondence, or a reach's copper group; nothing of a
    /// collector or a bound, whose parts are the graph's.
    fn emit(&mut self, thing: &Thing) {
        let name = thing.name.clone();
        let origin = origin(&name, &thing.place, &thing.what);
        let node = |kind: node::Kind| Node {
            kind: Some(kind),
            ..Default::default()
        };
        match &thing.kind {
            Kind::Terminal(t) => {
                let area = match t.area {
                    Area::Off => pin::NativeArea::OFF,
                    Area::Required => pin::NativeArea::REQUIRED,
                    Area::Auto => pin::NativeArea::AUTO,
                };
                self.graph.nodes.push(node(node::Kind::Pin(Box::new(Pin {
                    name,
                    source: t.source.clone(),
                    native_area: EnumValue::from(area),
                    continues: t.continues,
                    ..Default::default()
                }))));
                let mut origin = origin;
                origin.site_key = t.site_key.clone();
                origin.optional_site = t.optional_site;
                self.nodes.push(origin);
            }
            Kind::Junction { layer, reaching } => {
                self.graph
                    .nodes
                    .push(node(node::Kind::Junction(Box::new(Junction {
                        name,
                        layer: layer.clone(),
                        reaching: *reaching,
                        ..Default::default()
                    }))));
                self.nodes.push(origin);
            }
            Kind::Via(v) => {
                let on = v.on.as_ref().map(On::landing);
                self.graph
                    .nodes
                    .push(node(node::Kind::Via(Box::new(ViaMessage {
                        name,
                        bottom: v.bottom.clone(),
                        top: v.top.clone(),
                        at: v.at.as_ref().map(|at| at.name.clone()),
                        on: on.map_or_else(MessageField::none, MessageField::some),
                        ..Default::default()
                    }))));
                self.nodes.push(origin);
            }
            Kind::Boundary { layer, edge } => {
                self.graph
                    .nodes
                    .push(node(node::Kind::Boundary(Box::new(graph::Boundary {
                        name,
                        layer: layer.clone(),
                        side: EnumValue::from(edge.side()),
                        ..Default::default()
                    }))));
                self.nodes.push(origin);
            }
            Kind::Segment(s) => {
                self.graph.segments.push(SegmentMessage {
                    name,
                    layer: s.layer.clone(),
                    start: s.start.name.clone(),
                    end: s.end.name.clone(),
                    direction: EnumValue::from(s.way.direction()),
                    width: s.width,
                    continues: s.continues,
                    ..Default::default()
                });
                self.segments.push(origin);
            }
            Kind::Access(a) => {
                self.graph.accesses.push(NativeAccess {
                    name,
                    pin: a.terminal.name.clone(),
                    landing: a.landing.name.clone(),
                    side: EnumValue::from(if a.side == Way::Up {
                        native_access::Side::UP
                    } else {
                        native_access::Side::DOWN
                    }),
                    envelope: a.envelope.iter().map(|v| v.name.clone()).collect(),
                    ..Default::default()
                });
                self.accesses.push(origin);
            }
            Kind::Image(image) => {
                let transform = match image.transform {
                    Transform::MirrorX => correspondence::Transform::MIRROR_X,
                    Transform::MirrorY => correspondence::Transform::MIRROR_Y,
                    Transform::HalfTurn => correspondence::Transform::HALF_TURN,
                };
                let pair = |a: &Thing, b: &Thing| Pair {
                    first: a.name.clone(),
                    second: b.name.clone(),
                    ..Default::default()
                };
                self.graph.correspondences.push(Correspondence {
                    name,
                    pairs: image
                        .pairs
                        .iter()
                        .filter(|(a, _)| a.is_point())
                        .map(|(a, b)| pair(a, b))
                        .collect(),
                    about: MessageField::some(pair(&image.about.0, &image.about.1)),
                    transform: EnumValue::from(transform),
                    free: image
                        .free
                        .iter()
                        .map(|axis| {
                            EnumValue::from(match axis {
                                Axis::X => correspondence::Axis::X,
                                Axis::Y => correspondence::Axis::Y,
                            })
                        })
                        .collect(),
                    ..Default::default()
                });
                if !image.heads.is_empty() {
                    self.graph.head_pairs.push(HeadPairs {
                        name: origin.name.clone(),
                        heads: image
                            .heads
                            .iter()
                            .map(|(first, second)| Pair {
                                first: first.clone(),
                                second: second.clone(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    });
                }
                self.correspondences.push(origin);
            }
            Kind::Reach(r) => {
                let group = group_name(&name);
                let Some(found) = copper_group(&group, r) else {
                    return;
                };
                let what = format!(
                    "the copper group `{group}` of the reach `{name}` on {}, {} as one conductor \
                     with the cover of its turn",
                    found.layer,
                    found
                        .members
                        .iter()
                        .map(|m| format!("`{m}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                self.graph.copper_groups.push(found);
                self.copper_groups
                    .push(crate::things::origin(&group, &thing.place, &what));
            }
            Kind::Collector(_) | Kind::Bound { .. } => {}
        }
    }

    /// Whether the graph holds `thing`.
    pub fn holds(&self, thing: &Thing) -> bool {
        self.written.contains(&thing.index)
    }

    /// The provenance of every name of the graph, in the graph's order:
    /// nodes, segments, accesses, orders, correspondences, spacings, widths,
    /// same metals, withins, distances and copper groups; the rows'
    /// objects, which the recorder traces from the placed rows
    /// (`recorder::row_objects`), after them.
    pub fn provenance(&self) -> Vec<Origin> {
        [
            &self.nodes,
            &self.segments,
            &self.accesses,
            &self.orders,
            &self.correspondences,
            &self.spacings,
            &self.widths,
            &self.same_metals,
            &self.withins,
            &self.distances,
            &self.copper_groups,
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect()
    }
}

#[cfg(test)]
#[path = "things_tests.rs"]
mod tests;
