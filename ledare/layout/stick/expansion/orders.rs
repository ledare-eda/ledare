// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders that a diagram's text binds, as the graph's orders
//! (graph.proto's `SpatialOrder`) between what the expansion made and the
//! rows' objects (stick_format.md, "What the order binds"; proposals/
//! stick_blocks.md, 2d). The lowering completes every other order by the
//! IR's rule (proposals/done/lowering.md, "The orders' completion"), so the graph
//! states only these, each bound pair whole:
//!
//! - **Two columns** whose metal overlaps in height on a layer, which the
//!   `Variant` carries as `resolve` judges them ([`Bound::Columns`]): on each
//!   such layer, a piece of each where both run on it, or where one has the
//!   layer only at a join, that join against the other's piece where its
//!   run reaches the join's height, or against its join at that height; the
//!   first written left of the other. Two columns whose runs meet at one
//!   line alone, where a path of a run's pieces leads from the first's join
//!   there to the second's, through any stops between, as a trunk and its
//!   landing, take none: the pieces order them. Two that land there among
//!   the sets in a wire's brackets, which no path of pieces orders, take
//!   theirs.
//! - **A column against a band's end** whose height it reaches
//!   ([`Bound::End`]), written before its `left_end` or after its
//!   `right_end`: a piece of the column, or its join at the band, left of
//!   the band's bound or right of it. A column within the band's ends has no
//!   order, as no order holds a thing within another's bound: the graph
//!   holds it there by a within (graph.proto's `Within`), its run's points,
//!   its centre line, or its join's point at the band, within the object
//!   that an order would name ([`Expander::within`]; stick_format.md, "Row
//!   ends"; decisions/routing.md, "A column
//!   written within a band's ends is held there by the IR's own relation,
//!   ..."). Nor has a column that the band's rail is taken on to beyond its
//!   end, against that band, as the rail's own metal joins it there. A
//!   column unordered against a band takes neither an order nor a within
//!   against it, as the `Variant` binds no such pair (stick_format.md, "Row
//!   ends").
//! - **An outer column across neighbouring frames** ([`Expander::interframe_orders`]):
//!   a column written after its frame's last `right_end` left of every band of
//!   the next frame, a band left of every column written before the next
//!   frame's first `left_end` (each skipping columns anchored into another
//!   frame's band on that side by `over` or mixed-frame brackets — or coupled
//!   to such a column, or across frames, by symmetry — and skipping a rail or
//!   passive body rail taken on to the column beyond its end), and each such
//!   right-outer column left of each such left-outer column of the next frame
//!   that shares its own run metal layer, on that layer (skipping pairs
//!   already joined on it).
//! - **A track** against the nearest band above it and below it, whose
//!   order the rows' placement keeps, so that these imply the others: a
//!   track in `rows` against its neighbours there, and a track of a row's
//!   `above` or `below`, or a row of cells', which may lie over its own
//!   row, against the nearest band beyond that row on each side; of each
//!   straight run of each of its wires, its first piece, or its one stop
//!   where it has no piece, as a continued rail pin parts a wire into runs
//!   that each stand where their rail does. And against each strap between
//!   things side by side on that band's line, a rail that it lands on or a
//!   row whose terminals it takes, which stands at the band's height
//!   (stick_format.md, "Straps"), in the same order: of each straight run
//!   of the strap, its first piece, or its one stop. A strap that joins two
//!   rails end to end is on both rails' lines. A straight run of a row of
//!   cells' own track that lands on the pins of the row of cells beyond it
//!   on its own layer takes none against that row's bound, as the pin holds
//!   it within the row, as on its own row (below), though it keeps its
//!   orders against the straps on that row's line; a row of transistors'
//!   own track and a track in `rows`, which reach a row's contacts by
//!   escapes outside its bound, keep theirs.
//! - **A track of a row of cells** takes no order against the row's own
//!   bound: it may complete over the row, whose cells' shapes on the
//!   routing's metals are objects of their own, as a parent routes over a
//!   block on `m1` to `m5` (decisions/routing.md, "A row of cells places
//!   the schematic's instances ...").
//! - **Two tracks** of a frame, a row's own among them, on each layer
//!   where both have wires ([`Bound::Tracks`]), every two whether or not
//!   their wires pass each other: of each two wires on the layer, the first
//!   piece of each straight run of each, or its one stop, the upper's above
//!   the lower's, on that layer. Every pair is stated, whether or not a
//!   track stands between them on the layer: the clearance that a pair
//!   needs, as a `spacing` asks it, can exceed what the orders through a
//!   track between them keep, which only the lowering judges.
//! - **A row of capacitor units' foot's via**, which a wire of a track in
//!   its channel lands its foot's stub on, against the row's bound, next to
//!   it, beside the track's order against the row (feet.rs,
//!   [`Expander::feet_orders`]).
//!
//! These keep the two things' own runs apart (`own`), as the orders that
//! the lowering completes do: a run is straight, its pieces of one place
//! across it, so that one piece of each orders the whole; a join, which may
//! stand wider than its run, is named where its layer alone is bound. A
//! band is its row's bound (`Object.role` `BOUND`), which stands for the
//! row's own layers; against a tap row's, what has metal on m1 is ordered
//! against its rail instead, as a picture's `_obstacle_for` orders it. Each
//! is labelled by the statement that would state it, `left_of(a, b)` or
//! `above(a, b)` of the things' labels.
//! A foot's via's order alone holds its items with their pads, as the
//! plate's space keeps the via's pad from its own plate.
//!
//! A wire's or a strap's columns against the contacts and gate vias written
//! before and after them need no order here: the run's pieces, each of
//! positive length in its direction, already stand its stops in the order
//! written, and an order between two stops of one run, or of one rail's
//! metal, would keep their pads, which its metal joins, a space apart.
//!
//! **`left_of(a, b)` and `above(a, b)`** order, on each of the statement's
//! layers, or else each layer that both things have metal on, every join of
//! `a` with metal on the layer and its piece on the layer nearest `b`,
//! against every one of `b`'s, with their pads: so every shape of each on
//! the layer, an interior join's too. An `above` between two joins of one
//! column that the column's pieces already stand in that order, as one
//! between its joins in two frames does, which orders the column
//! ([`Expander::column_order`]), states nothing more. Where a statement's
//! order and one that the text binds name the same items, the statement's
//! keeps, with its label and its provenance, as it holds their pads too.
//! **`left_of` between a column and contacts**, a set or a part of one,
//! orders what stands for the column at the set's row against each
//! contact's support, on no layer, without its pads
//! ([`Expander::contacts_order`]).
//!
//! The expansion refuses, besides, a column written between two bands' ends
//! that the rows place the other way: `left_end(a), c, left_end(b)` where
//! `b`'s left end stands at or left of `a`'s, as their widths order them
//! (proposals/done/stick.md, "Open questions"). It reads the bound pairs,
//! so the ends of a band that the column is unordered against take no part.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{
    Distance, SpatialOrder, Within, boundary::Side as BoundarySide, correspondence::Transform,
    node, segment::Direction as SegmentDir, spatial_order::Direction, within,
};
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::Span;
use stick_frontend::variant::{
    Against, Bound, ColumnsEntry, ContactSet, Def, Edge, Id, Item, Join, Place, Statement,
    StatementKind, StrapJoin,
};

use super::stations::line_of_via;
use super::{Expander, origin, run};

/// A piece or a join of a thing, which an order may name: its name and the
/// layers that it has metal on.
#[derive(Clone)]
struct Metal {
    name: String,
    layers: BTreeSet<String>,
}

/// One straight vertical run of a column in a frame's lines: the piece that
/// stands for it, its line span `(top, bottom)` in that frame (or `(-1,
/// isize::MAX / 2)` for a column whose landings are all in other frames), and
/// its actual upper and lower endpoint nodes in `made.chain` (with their frame
/// line places, `None` when the endpoint lies in another frame or the run uses
/// the foreign-only full-frame span).
#[derive(Clone)]
struct ColumnRun {
    piece: String,
    top: isize,
    bottom: isize,
    upper: (String, Option<isize>),
    lower: (String, Option<isize>),
}

/// A column's metal in a frame's lines: its frame and layer; its runs, top to
/// bottom, each a [`ColumnRun`], from the highest place that the run reaches to
/// the lowest, an edge above or below every line, as the lowering finds the
/// column's straight runs: one, but where the column continues a cell's rail
/// pin that stands upright, which parts it into runs that each stand where
/// their rail does; each join and each pin of the graph that it stands on
/// there, with its height span (a single line `(at, at)` in the frame, or
/// `(-1, isize::MAX / 2)` for a column whose landings are all in other frames).
struct ColumnMetal {
    frame: usize,
    layer: String,
    runs: Vec<ColumnRun>,
    joins: Vec<(Metal, isize, isize)>,
    pins: Vec<(String, isize, isize)>,
}

/// What of two columns faces the other on a layer ([`Expander::facing_on`]):
/// the pairs of items to order, the first's left of the second's; and the
/// pairs of pins that the two stand on alone, whose terminals the cell
/// places, against which the written order is held.
#[derive(Default)]
struct Facing {
    pairs: Vec<(String, String)>,
    terminals: Vec<(String, String)>,
}

/// A band's end as placed: the band, whether it is its left end, and its x.
type End = (Id, bool, i64);

/// Two items that an order names, and the layers on which it does.
type Pairs = Vec<((String, String), Vec<String>)>;

/// A side of a thing that an order faces.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Adds `pair` to `pairs` on `layer`.
fn add(pairs: &mut Pairs, pair: (String, String), layer: &str) {
    match pairs.iter_mut().find(|(p, _)| *p == pair) {
        Some((_, on)) => on.push(layer.to_string()),
        None => pairs.push((pair, vec![layer.to_string()])),
    }
}

/// Whether two vertical y-intervals `(min_y, max_y)` (with `None` unbounded in
/// that direction) are strictly disjoint. Touching intervals (`a1 == b0` or
/// `b1 == a0`) count as overlapping.
fn y_ranges_apart(
    (a0, a1): (Option<i64>, Option<i64>),
    (b0, b1): (Option<i64>, Option<i64>),
) -> bool {
    matches!((a1, b0), (Some(a1), Some(b0)) if a1 < b0)
        || matches!((b1, a0), (Some(b1), Some(a0)) if b1 < a0)
}

impl<'a> Expander<'a> {
    /// States the orders that the text binds and its `left_of` and `above`
    /// statements, and refuses a column between two bands' ends that the
    /// rows place the other way.
    pub(super) fn orders(&mut self) {
        let variant = self.variant;
        self.ends_as_placed();
        for bound in &variant.bound {
            match bound {
                Bound::Columns {
                    left,
                    right,
                    layers,
                } => self.columns_order(*left, *right, layers),
                Bound::End {
                    column,
                    band,
                    against,
                } => self.end_order(*column, *band, *against),
                Bound::Tracks {
                    upper,
                    lower,
                    wires,
                } => {
                    // A search's freed pair: the lowering chooses its order.
                    if self.free.frees(&self.label(*upper)) && self.free.frees(&self.label(*lower))
                    {
                        continue;
                    }
                    let label = format!("above({}, {})", self.label(*upper), self.label(*lower));
                    let range = variant.thing(*lower).range;
                    for (high, low, layer) in wires {
                        // Each straight run of each, as a continued rail
                        // pin parts a wire into runs that each stand
                        // where their rail does.
                        let lows = self.wire_items(*low);
                        for (a, _) in self.wire_items(*high) {
                            for (b, _) in &lows {
                                let what = format!(
                                    "the order of {} above {}, as the frame's lines write them \
                                     and both have wires on {layer}",
                                    variant.name(*upper),
                                    variant.name(*lower)
                                );
                                self.order(
                                    Direction::TOP_TO_BOTTOM,
                                    &label,
                                    [a.name.clone(), b.name.clone()],
                                    std::slice::from_ref(layer),
                                    true,
                                    range,
                                    what,
                                );
                            }
                        }
                    }
                }
            }
        }
        self.interframe_orders();
        self.tracks_in_rows();
        let bound_l2r: Vec<(String, String, String)> = self
            .graph
            .orders
            .iter()
            .filter(|o| {
                o.direction.as_known() == Some(Direction::LEFT_TO_RIGHT) && o.items.len() == 2
            })
            .map(|o| {
                let label = if o.label.is_empty() {
                    o.name.clone()
                } else {
                    o.label.clone()
                };
                (o.items[0].clone(), o.items[1].clone(), label)
            })
            .collect();
        let mut explicit_l2r: Vec<(String, String, Span, String)> = Vec::new();
        for statement in &variant.statements {
            if let StatementKind::LeftOfContacts {
                column,
                contacts,
                column_first,
            } = &statement.kind
            {
                self.contacts_order(*column, contacts, *column_first, statement);
                continue;
            }
            let (a, b, layers, across) = match &statement.kind {
                StatementKind::LeftOf { a, b, layers } => (*a, *b, layers, true),
                StatementKind::Above { a, b, layers } => (*a, *b, layers, false),
                _ => continue,
            };
            if !across && self.column_stands(a, b) {
                continue;
            }
            let (from, to, direction) = if across {
                (Side::Right, Side::Left, Direction::LEFT_TO_RIGHT)
            } else {
                (Side::Bottom, Side::Top, Direction::TOP_TO_BOTTOM)
            };
            let include_stepped_low = across || layers.is_some();
            let on: Vec<String> = match layers {
                Some(named) => named.clone(),
                None => {
                    let both = self
                        .thing_layers(a, include_stepped_low)
                        .intersection(&self.thing_layers(b, include_stepped_low))
                        .cloned()
                        .collect();
                    self.bottom_up(both)
                }
            };
            let mut pairs: Pairs = Vec::new();
            for layer in &on {
                for x in self.facing(a, from, layer, include_stepped_low) {
                    for y in self.facing(b, to, layer, include_stepped_low) {
                        add(&mut pairs, (x.name.clone(), y.name.clone()), layer);
                    }
                }
            }
            for ((x, y), layers) in pairs {
                if across {
                    explicit_l2r.push((
                        x.clone(),
                        y.clone(),
                        statement.range,
                        statement.text.clone(),
                    ));
                }
                let what = format!("the order that the statement {} states", statement.text);
                self.order(
                    direction,
                    &statement.text,
                    [x, y],
                    &layers,
                    false,
                    statement.range,
                    what,
                );
            }
            // For unlayered `above(a, b)`, excluding `low_via` lets a stepped
            // stack lift its lower via over a crossing wire, but if the other
            // unit only has metal on that bottom layer (e.g. an edge-to-edge
            // m1 wire with no column landing) the plain layer intersection is
            // empty. Preserve the track order against the track-bound
            // `high_via` unlayered so the crossing stays above/below the track
            // while `low_via` stays free to lift.
            if !across && layers.is_none() {
                let mut track_pairs: Vec<(String, String)> = Vec::new();
                for ua in self.order_units(a) {
                    let plain_a = self.thing_layers(ua, false);
                    for ub in self.order_units(b) {
                        let plain_b = self.thing_layers(ub, false);
                        if !plain_a.is_disjoint(&plain_b) {
                            continue;
                        }
                        let stepped_both: BTreeSet<String> = self
                            .thing_layers(ua, true)
                            .intersection(&self.thing_layers(ub, true))
                            .cloned()
                            .collect();
                        for layer in self.bottom_up(stepped_both) {
                            let side_items = |u: Id, side: Side| -> Vec<String> {
                                let plain: Vec<String> = self
                                    .facing(u, side, &layer, false)
                                    .into_iter()
                                    .map(|m| m.name)
                                    .collect();
                                if !plain.is_empty() {
                                    return plain;
                                }
                                self.stepped_vias(u)
                                    .into_iter()
                                    .filter(|slots| slots.bottom == layer)
                                    .map(|slots| slots.high)
                                    .collect()
                            };
                            let xs = side_items(ua, from);
                            let ys = side_items(ub, to);
                            for x in &xs {
                                for y in &ys {
                                    if !track_pairs.iter().any(|p| p.0 == *x && p.1 == *y) {
                                        track_pairs.push((x.clone(), y.clone()));
                                    }
                                }
                            }
                        }
                    }
                }
                for (x, y) in track_pairs {
                    let what = format!("the order that the statement {} states", statement.text);
                    self.order(
                        direction,
                        &statement.text,
                        [x, y],
                        &[],
                        false,
                        statement.range,
                        what,
                    );
                }
            }
        }
        self.check_explicit_left_of_conflicts(&bound_l2r, &explicit_l2r);
    }

    /// Catches any explicit `left_of` statement that emits a `LEFT_TO_RIGHT`
    /// order contradicting the bound `LEFT_TO_RIGHT` orders (or horizontal
    /// wire/strap segments) on the same vertical runs, reporting the conflict
    /// at the authored statement. Complements the front end for columns whose
    /// run membership or cell-pin layers are only settled during expansion.
    fn check_explicit_left_of_conflicts(
        &mut self,
        bound_l2r: &[(String, String, String)],
        explicit_l2r: &[(String, String, Span, String)],
    ) {
        if explicit_l2r.is_empty() {
            return;
        }
        let mut single_x: BTreeSet<String> = BTreeSet::new();
        let mut pin_source: BTreeMap<String, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    single_x.insert(v.name.clone());
                }
                Some(node::Kind::Junction(j)) => {
                    single_x.insert(j.name.clone());
                }
                Some(node::Kind::Pin(p)) => {
                    single_x.insert(p.name.clone());
                    pin_source.insert(p.name.clone(), p.source.clone());
                }
                Some(node::Kind::Boundary(b))
                    if matches!(
                        b.side.as_known(),
                        Some(BoundarySide::TOP | BoundarySide::BOTTOM)
                    ) =>
                {
                    single_x.insert(b.name.clone());
                }
                _ => {}
            }
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::UP | SegmentDir::DOWN)
            ) {
                single_x.insert(seg.name.clone());
            }
        }
        let mut parent: BTreeMap<String, String> =
            single_x.iter().map(|s| (s.clone(), s.clone())).collect();
        let find = |parent: &mut BTreeMap<String, String>, start: &str| -> String {
            let mut cur = start.to_string();
            let mut trail = Vec::new();
            while let Some(p) = parent.get(&cur) {
                if *p == cur {
                    break;
                }
                trail.push(cur.clone());
                cur = p.clone();
            }
            for node in trail {
                parent.insert(node, cur.clone());
            }
            cur
        };
        let unite = |parent: &mut BTreeMap<String, String>, a: &str, b: &str| {
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra != rb {
                let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
                parent.insert(merged, root);
            }
        };
        let pin_continues: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.continues => Some(p.name.clone()),
                _ => None,
            })
            .collect();
        let mut vertical_rail_pins: BTreeMap<String, String> = BTreeMap::new();
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::UP | SegmentDir::DOWN)
            ) {
                if single_x.contains(&seg.start) {
                    unite(&mut parent, &seg.name, &seg.start);
                }
                if single_x.contains(&seg.end) {
                    unite(&mut parent, &seg.name, &seg.end);
                }
                for endpoint in [&seg.start, &seg.end] {
                    let is_cont = (seg.continues && endpoint == &seg.start)
                        || pin_continues.contains(endpoint);
                    if is_cont
                        && single_x.contains(endpoint)
                        && let Some(source) = pin_source.get(endpoint)
                    {
                        match vertical_rail_pins.entry(source.clone()) {
                            std::collections::btree_map::Entry::Occupied(e) => {
                                unite(&mut parent, e.get(), endpoint);
                            }
                            std::collections::btree_map::Entry::Vacant(e) => {
                                e.insert(endpoint.clone());
                            }
                        }
                    }
                }
            }
        }
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(at) = &v.at
                && single_x.contains(at)
            {
                unite(&mut parent, &v.name, at);
            }
        }
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
        enum XNode {
            Run(String),
            ObjLeft(String),
            ObjRight(String),
        }
        #[derive(Clone)]
        enum EdgeKind {
            Bound(String),
            ObjSpan,
            Explicit { range: Span, text: String },
        }
        let mut adj: BTreeMap<XNode, Vec<(XNode, EdgeKind)>> = BTreeMap::new();
        let mut objs: BTreeSet<String> = BTreeSet::new();
        for (u, v, label) in bound_l2r {
            match (single_x.contains(u), single_x.contains(v)) {
                (true, true) => {
                    let ru = XNode::Run(find(&mut parent, u));
                    let rv = XNode::Run(find(&mut parent, v));
                    adj.entry(ru)
                        .or_default()
                        .push((rv, EdgeKind::Bound(label.clone())));
                }
                (true, false) => {
                    let ru = XNode::Run(find(&mut parent, u));
                    objs.insert(v.clone());
                    adj.entry(ru)
                        .or_default()
                        .push((XNode::ObjLeft(v.clone()), EdgeKind::Bound(label.clone())));
                }
                (false, true) => {
                    let rv = XNode::Run(find(&mut parent, v));
                    objs.insert(u.clone());
                    adj.entry(XNode::ObjRight(u.clone()))
                        .or_default()
                        .push((rv, EdgeKind::Bound(label.clone())));
                }
                (false, false) => {}
            }
        }
        for w in &self.graph.withins {
            if single_x.contains(&w.item) {
                let rc = XNode::Run(find(&mut parent, &w.item));
                let label = if w.label.is_empty() {
                    w.name.clone()
                } else {
                    w.label.clone()
                };
                objs.insert(w.object.clone());
                adj.entry(XNode::ObjLeft(w.object.clone()))
                    .or_default()
                    .push((rc.clone(), EdgeKind::Bound(label.clone())));
                adj.entry(rc)
                    .or_default()
                    .push((XNode::ObjRight(w.object.clone()), EdgeKind::Bound(label)));
            }
        }
        for obj in objs {
            adj.entry(XNode::ObjLeft(obj.clone()))
                .or_default()
                .push((XNode::ObjRight(obj), EdgeKind::ObjSpan));
        }
        for seg in &self.graph.segments {
            let (left, right) = match seg.direction.as_known() {
                Some(SegmentDir::RIGHT) => (&seg.start, &seg.end),
                Some(SegmentDir::LEFT) => (&seg.end, &seg.start),
                _ => continue,
            };
            if single_x.contains(left) && single_x.contains(right) {
                let rl = XNode::Run(find(&mut parent, left));
                let rr = XNode::Run(find(&mut parent, right));
                adj.entry(rl)
                    .or_default()
                    .push((rr, EdgeKind::Bound(seg.name.clone())));
            }
        }
        let mut reported: BTreeSet<Span> = BTreeSet::new();
        let mut failures: Vec<(Span, String)> = Vec::new();
        let mut explicit_edges: Vec<(XNode, XNode, Span, String)> = Vec::new();
        for (u, v, range, text) in explicit_l2r {
            if !single_x.contains(u) || !single_x.contains(v) {
                continue;
            }
            let ru = XNode::Run(find(&mut parent, u));
            let rv = XNode::Run(find(&mut parent, v));
            if ru == rv {
                if reported.insert(*range) {
                    failures.push((
                        *range,
                        format!(
                            "`{text}` orders two items on the same vertical run (`{u}` and `{v}`): \
                             this statement contradicts its vertical run"
                        ),
                    ));
                }
                continue;
            }
            adj.entry(ru.clone()).or_default().push((
                rv.clone(),
                EdgeKind::Explicit {
                    range: *range,
                    text: text.clone(),
                },
            ));
            explicit_edges.push((ru, rv, *range, text.clone()));
        }
        // Find cycles in the combined graph of bound and explicit left-to-right
        // orders, reporting every authored statement on each cycle.
        for (ru, rv, range, text) in &explicit_edges {
            if reported.contains(range) {
                continue;
            }
            let mut prev: BTreeMap<XNode, (XNode, EdgeKind)> = BTreeMap::new();
            let mut seen: BTreeSet<XNode> = [rv.clone()].into();
            let mut queue: VecDeque<XNode> = VecDeque::new();
            queue.push_back(rv.clone());
            let mut found = false;
            while let Some(cur) = queue.pop_front() {
                for (nxt, kind) in adj.get(&cur).into_iter().flatten() {
                    if *nxt == *ru {
                        prev.insert(nxt.clone(), (cur.clone(), kind.clone()));
                        found = true;
                        break;
                    }
                    if seen.insert(nxt.clone()) {
                        prev.insert(nxt.clone(), (cur.clone(), kind.clone()));
                        queue.push_back(nxt.clone());
                    }
                }
                if found {
                    break;
                }
            }
            if !found {
                continue;
            }
            let mut stmts: BTreeMap<(u32, u32), (Span, String)> = BTreeMap::new();
            stmts.insert((range.start, range.end), (*range, text.clone()));
            let mut bounds: Vec<String> = Vec::new();
            let mut cur = ru.clone();
            while cur != *rv {
                let (p, kind) = prev.get(&cur).expect("BFS parent").clone();
                match kind {
                    EdgeKind::Explicit {
                        range: er,
                        text: et,
                    } => {
                        stmts.entry((er.start, er.end)).or_insert((er, et));
                    }
                    EdgeKind::Bound(label) => {
                        if !bounds.contains(&label) {
                            bounds.push(label);
                        }
                    }
                    EdgeKind::ObjSpan => {}
                }
                cur = p;
            }
            let stmt_list: Vec<(Span, String)> = stmts.into_values().collect();
            for (s, _) in &stmt_list {
                reported.insert(*s);
            }
            if stmt_list.len() == 1 && !bounds.is_empty() {
                let (s, t) = &stmt_list[0];
                failures.push((
                    *s,
                    format!(
                        "`{t}` contradicts the bound left-to-right order `{}` on the same \
                         vertical runs: this statement is against the written order",
                        bounds[0]
                    ),
                ));
            } else {
                for (i, (s, t)) in stmt_list.iter().enumerate() {
                    let others: Vec<String> = stmt_list
                        .iter()
                        .enumerate()
                        .filter(|&(j, _)| j != i)
                        .map(|(_, (_, ot))| format!("`{ot}`"))
                        .collect();
                    let message = if bounds.is_empty() {
                        format!(
                            "`{t}` together with {} forms a contradictory left-to-right cycle on \
                             the same vertical runs",
                            others.join(", ")
                        )
                    } else {
                        let bound_words: Vec<String> =
                            bounds.iter().map(|b| format!("`{b}`")).collect();
                        let noun = if bounds.len() == 1 { "order" } else { "orders" };
                        format!(
                            "`{t}` together with {} forms a left-to-right cycle against the bound \
                             {noun} {} on the same vertical runs",
                            others.join(", "),
                            bound_words.join(", ")
                        )
                    };
                    failures.push((*s, message));
                }
            }
        }
        for (range, message) in failures {
            self.fail(range, message);
        }
    }

    /// Adds an order of `items` in `direction` on `layers`, every layer
    /// where empty, named after its label and its items; once, as a row of
    /// resistors and its body, two bands, are one row's bound. Of two that
    /// name the same items in the same direction, one that covers every layer
    /// of the other and is at least as strong (`!own` covers `own`) keeps,
    /// with its label and its provenance.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn order(
        &mut self,
        direction: Direction,
        label: &str,
        items: [String; 2],
        layers: &[String],
        own: bool,
        range: Span,
        what: String,
    ) {
        let covers = |wide: &[String], narrow: &[String]| {
            wide.is_empty() || (!narrow.is_empty() && narrow.iter().all(|l| wide.contains(l)))
        };
        let direction = EnumValue::from(direction);
        if self.graph.orders.iter().any(|o| {
            o.direction == direction
                && o.items[..] == items[..]
                && covers(&o.layers, layers)
                && (own || !o.own)
        }) {
            return;
        }
        // Any weaker order subsumed by this one goes, freeing its name.
        let mut removed = Vec::new();
        self.graph.orders.retain(|o| {
            let weaker = o.direction == direction
                && o.items[..] == items[..]
                && covers(layers, &o.layers)
                && (!own || o.own);
            if weaker {
                removed.push(o.name.clone());
            }
            !weaker
        });
        for name in removed {
            self.orders.retain(|o| o.name != name);
            self.names.remove(&name);
        }
        let name = format!("{label}/{}/{}", items[0], items[1]);
        if !self.claim(&name, range) {
            return;
        }
        self.graph.orders.push(SpatialOrder {
            direction,
            items: items.to_vec(),
            name: name.clone(),
            layers: layers.to_vec(),
            own,
            label: label.to_string(),
            ..Default::default()
        });
        self.orders.push(origin(&name, range, what));
    }

    /// `layers` bottom up, as the PDK's metals stand.
    fn bottom_up(&self, layers: BTreeSet<String>) -> Vec<String> {
        let mut found: Vec<String> = layers.into_iter().collect();
        found.sort_by_key(|l| self.metal(l).unwrap_or(usize::MAX));
        found
    }

    /// The layers that node `name` of the graph has metal on: a via's from
    /// its bottom to its top (including an `ON_TRACK` pair's via slot, whose
    /// via spans its escapes' layer to its wire's), a junction's and a
    /// boundary's own; none for a pin, whose metal is the rows'.
    fn node_layers(&self, name: &str) -> BTreeSet<String> {
        let span = |bottom: &str, top: &str| match (self.metal(bottom), self.metal(top)) {
            (Some(x), Some(y)) => self.metals[x.min(y)..=x.max(y)].iter().cloned().collect(),
            _ => [bottom.to_string(), top.to_string()].into(),
        };
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) if v.name == name => return span(&v.bottom, &v.top),
                Some(node::Kind::Junction(j)) if j.name == name => return [j.layer.clone()].into(),
                Some(node::Kind::Boundary(b)) if b.name == name => return [b.layer.clone()].into(),
                _ => {}
            }
        }
        if let Some((bottom, top)) = self.slot_stack(name) {
            return span(&bottom, &top);
        }
        BTreeSet::new()
    }

    /// Whether the graph holds a node named `name`.
    pub(super) fn has_node(&self, name: &str) -> bool {
        self.graph.nodes.iter().any(|n| match &n.kind {
            Some(node::Kind::Via(v)) => v.name == name,
            Some(node::Kind::Junction(j)) => j.name == name,
            Some(node::Kind::Boundary(b)) => b.name == name,
            Some(node::Kind::Pin(p)) => p.name == name,
            None => false,
        })
    }

    /// The node `name` as an item, with its layers.
    fn node_metal(&self, name: &str) -> Metal {
        Metal {
            name: name.to_string(),
            layers: self.node_layers(name),
        }
    }

    /// The place of `line` among the lines of frame `frame`, top to bottom,
    /// or `None` for a line of another frame.
    fn place_in(&self, frame: usize, line: Id) -> Option<isize> {
        let (f, at) = self.lines.at.get(&line).copied()?;
        (f == frame).then_some(at as isize)
    }

    /// Where `column` has no landings in its own frame and at least one
    /// landing in another frame: `Some(Some(lf))` if all of its landings lie
    /// in the single foreign frame `lf`, or `Some(None)` if they span two or
    /// more foreign frames; `None` when it has an own-frame landing or no
    /// landings at all.
    fn foreign_only_frame(&self, column: Id) -> Option<Option<usize>> {
        let &(frame, _) = self.lines.column.get(&column)?;
        let made = self.columns_made.get(&column)?;
        let mut foreign: Option<Option<usize>> = None;
        for (_, lines) in &made.chain {
            for line in lines {
                let Some(&(lf, _)) = self.lines.at.get(line) else {
                    continue;
                };
                if lf == frame {
                    return None;
                }
                foreign = match foreign {
                    None => Some(Some(lf)),
                    Some(Some(prev)) if prev == lf => Some(Some(lf)),
                    _ => Some(None),
                };
            }
        }
        foreign
    }

    /// The metal of `column` in its frame's lines, as the front end reads a
    /// column's ([`ColumnMetal`]).
    fn column_metal(&self, column: Id) -> Option<ColumnMetal> {
        let &(frame, _) = self.lines.column.get(&column)?;
        self.column_metal_in(column, frame)
    }

    /// The metal of `column` in `frame`'s lines ([`ColumnMetal`]): each of
    /// its runs from its highest join or edge in `frame` to its lowest,
    /// whatever joins of another frame stand between, as a run is straight;
    /// and its joins and pins in `frame`. Where `column` has no landings in
    /// `frame` and at least one landing in another frame, its runs, joins
    /// and pins span all of `frame` (`(-1, isize::MAX / 2)`), matching the
    /// front end's full-frame span.
    fn column_metal_in(&self, column: Id, frame: usize) -> Option<ColumnMetal> {
        let made = self.columns_made.get(&column)?;
        let c = self.variant.column(column);
        let has_own = made
            .chain
            .iter()
            .any(|(_, lines)| lines.iter().any(|&l| self.place_in(frame, l).is_some()));
        let has_foreign = made
            .chain
            .iter()
            .any(|(_, lines)| lines.iter().any(|&l| self.place_in(frame, l).is_none()));
        let foreign_only = !has_own && has_foreign;
        let full = (-1, isize::MAX / 2);
        let mut joins = Vec::new();
        let mut pins = Vec::new();
        for (node, lines) in &made.chain {
            if lines.is_empty() {
                continue;
            }
            let Some((top, bottom)) = lines
                .iter()
                .find_map(|&line| self.place_in(frame, line).map(|at| (at, at)))
                .or_else(|| foreign_only.then_some(full))
            else {
                continue;
            };
            if self.has_node(node) {
                joins.push((self.node_metal(node), top, bottom));
            }
            if self.is_pin(node) {
                pins.push((node.clone(), top, bottom));
            }
        }
        // A node's place: its line's in `frame`, or of a boundary, the
        // edge above every line or below it; `None` in another frame.
        let place = |i: usize| {
            let lines = &made.chain[i].1;
            if lines.is_empty() {
                if i == 0 && c.to.contains(&Edge::Top) {
                    Some(-1)
                } else {
                    Some(isize::MAX / 2)
                }
            } else {
                lines.iter().find_map(|&line| self.place_in(frame, line))
            }
        };
        let runs = made
            .runs
            .iter()
            .filter_map(|run| {
                let (&first, &last) = (run.first()?, run.last()?);
                let (piece, upper) = &made.pieces[first];
                let lower = made.pieces[last].1 + 1;
                // Because `made.chain` is strictly ordered top to bottom across
                // frames, each run end anchored in `frame` bounds that end in
                // `frame`'s lines (preserving `Def::Cells` pin direction),
                // while a foreign-frame run end falls back to `full`'s bound.
                let upper_at = place(*upper);
                let lower_at = place(lower);
                Some(ColumnRun {
                    piece: piece.clone(),
                    top: upper_at.unwrap_or(full.0),
                    bottom: lower_at.unwrap_or(full.1),
                    upper: (made.chain[*upper].0.clone(), upper_at),
                    lower: (made.chain[lower].0.clone(), lower_at),
                })
            })
            .collect();
        Some(ColumnMetal {
            frame,
            layer: c.layer.clone(),
            runs,
            joins,
            pins,
        })
    }

    /// What stands for the pin node `node` in an order: its terminal as the
    /// rows place it, the support named after the pin that it stands on
    /// (`native.{pin}`, [`crate::contacts::Placed::support_named`]), the
    /// whole of which the order keeps the other's metal from; the node
    /// itself where the rows place none.
    fn pin_terminal(&self, node: &str) -> String {
        self.graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.name == node => Some(p.source.clone()),
                _ => None,
            })
            .and_then(|source| self.placed.support_named(&format!("native.{source}")))
            .map_or_else(|| node.to_string(), |o| o.name.clone())
    }

    /// Whether the graph holds a pin named `name`.
    fn is_pin(&self, name: &str) -> bool {
        self.graph
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Pin(p)) if p.name == name))
    }

    /// Whether nodes `a` and `b` stand on the metal of one run or rail on
    /// `layer`: two columns' joins there, which its pieces already stand in
    /// order and whose pads its metal joins, so that an order on its layer
    /// would keep them a space apart (decisions/routing.md, "An
    /// order may name the layers it separates, ...").
    fn joined_on(&self, a: &str, b: &str, layer: &str) -> bool {
        self.on_metal
            .iter()
            .any(|(l, nodes)| l == layer && nodes.contains(a) && nodes.contains(b))
    }

    /// Whether a path of a run's pieces leads from node `left` to node
    /// `right` left to right, through any stops between, so that the run,
    /// each piece of positive length in its direction, stands them in that
    /// order: each piece right from the stop before, or left from the stop
    /// after. A run's pieces stand on one line, so that a path of them never
    /// leaves the line; a reversed path, or two joins on a rail's metal that
    /// no piece joins, don't qualify.
    fn piece_orders(&self, left: &str, right: &str) -> bool {
        use graph_rust_proto::ledare::routing::segment::Direction as D;
        let mut reached: BTreeSet<&str> = [left].into();
        let mut frontier: Vec<&str> = vec![left];
        while let Some(at) = frontier.pop() {
            for s in &self.graph.segments {
                let next = match s.direction.as_known() {
                    Some(D::RIGHT) if s.start == at => s.end.as_str(),
                    Some(D::LEFT) if s.end == at => s.start.as_str(),
                    _ => continue,
                };
                if next == right {
                    return true;
                }
                if reached.insert(next) {
                    frontier.push(next);
                }
            }
        }
        false
    }

    /// Whether two columns' runs, `a`'s over the places `x` and `b`'s over
    /// `y`, meet at one line alone and are joined there, so that they face
    /// nowhere else: where a path of one run's pieces leads from the first's
    /// join there to the second's, in the order written, the pieces, each of
    /// positive length in its direction, stand them in order. So too two
    /// that stand there on one cell's pin on their own metal, each its
    /// station a pin of the graph's on it, which the pin's metal joins and
    /// holds both within it. Two joins that are only both on a run's metal,
    /// as two landings among the sets in its brackets, no path of pieces
    /// orders, so their order is stated.
    fn runs_meet_joined(
        &self,
        a: &ColumnMetal,
        b: &ColumnMetal,
        x: (isize, isize),
        y: (isize, isize),
    ) -> bool {
        let (top, bottom) = (x.0.max(y.0), x.1.min(y.1));
        if top != bottom {
            return false;
        }
        let at = |c: &ColumnMetal| -> Vec<String> {
            c.joins
                .iter()
                .filter(|(_, jt, jb)| *jt == top && *jb == top)
                .map(|(m, ..)| m.name.clone())
                .collect()
        };
        let (ja, jb) = (at(a), at(b));
        let pin = |node: &String| self.flush_stations.get(node);
        ja.iter().any(|x| {
            jb.iter()
                .any(|y| self.piece_orders(x, y) || (pin(x).is_some() && pin(x) == pin(y)))
        })
    }

    /// The label of the `Def::Cells` row at line index `at` in `frame`, or
    /// `None` if `at` is an edge or not a row of cells.
    fn cells_row_at(&self, frame: usize, at: isize) -> Option<&str> {
        let index = usize::try_from(at).ok()?;
        let &line = self.lines.frames.get(frame)?.get(index)?;
        matches!(self.variant.thing(line).def, Def::Cells(_))
            .then(|| self.variant.thing(line).label.as_deref())
            .flatten()
    }

    /// The placed y-range `(y0, y1)` of a pin of `Def::Cells` row `row` that
    /// `name` stands on: directly where `name` is a `Pin` node (flush landing),
    /// where `name` is a `Via` anchored `at` a `Pin` node (bracketed via
    /// landing), where `name` is a `Via` landing `on` a strap between two such
    /// nodes of `row`, or where `name` is a `Via` joined left and right on its
    /// bottom layer directly to two such nodes of `row` (a gap landing between
    /// pins on the strap's own layer); `None` otherwise. Checking
    /// `support.row == row` ensures both pin y-ranges belong to the same rigid
    /// placed row and keep their relative vertical separation as lowering
    /// widens row gaps.
    fn node_pin_y(&self, name: &str, row: &str) -> Option<(i64, i64)> {
        use graph_rust_proto::ledare::routing::segment::Direction as D;
        let pin_y = |pin_name: &str| -> Option<(i64, i64)> {
            let source = self.graph.nodes.iter().find_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.name == pin_name => Some(p.source.as_str()),
                _ => None,
            })?;
            let support = self.placed.support_named(&format!("native.{source}"))?;
            if support.row != row {
                return None;
            }
            let rect = support.rect.as_option()?;
            Some((rect.y0, rect.y1))
        };
        let direct_y = |node_name: &str| -> Option<(i64, i64)> {
            for n in &self.graph.nodes {
                match &n.kind {
                    Some(node::Kind::Pin(p)) if p.name == node_name => return pin_y(&p.name),
                    Some(node::Kind::Via(v)) if v.name == node_name => {
                        return v.at.as_deref().and_then(pin_y);
                    }
                    _ => {}
                }
            }
            None
        };
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Pin(p)) if p.name == name => return pin_y(&p.name),
                Some(node::Kind::Via(v)) if v.name == name => {
                    if let Some(at) = v.at.as_deref() {
                        return pin_y(at);
                    }
                    if let Some(on) = v.on.as_option() {
                        let (a0, a1) = direct_y(&on.first)?;
                        let (b0, b1) = direct_y(&on.second)?;
                        return Some((a0.min(b0), a1.max(b1)));
                    }
                    let mut left = None;
                    let mut right = None;
                    for s in &self.graph.segments {
                        if s.layer != v.bottom {
                            continue;
                        }
                        match s.direction.as_known() {
                            Some(D::RIGHT) if s.end == v.name => left = Some(s.start.as_str()),
                            Some(D::LEFT) if s.start == v.name => left = Some(s.end.as_str()),
                            Some(D::RIGHT) if s.start == v.name => right = Some(s.end.as_str()),
                            Some(D::LEFT) if s.end == v.name => right = Some(s.start.as_str()),
                            _ => {}
                        }
                    }
                    let (Some(l), Some(r)) = (left, right) else {
                        return None;
                    };
                    let (a0, a1) = direct_y(l)?;
                    let (b0, b1) = direct_y(r)?;
                    return Some((a0.min(b0), a1.max(b1)));
                }
                _ => {}
            }
        }
        None
    }

    /// The vertical y-interval `(min_y, max_y)` of `run` relative to the
    /// `Def::Cells` row `row` at line index `at` in its frame. Because
    /// `made.chain` is ordered strictly top to bottom even across frames, if
    /// `run.lower` stands on a pin of `row` at `at` the run extends upward
    /// (`[y0, +inf)`), and if `run.upper` stands on a pin of `row` at `at` it
    /// extends downward (`(-inf, y1]`); otherwise it is unbounded in that
    /// direction.
    fn run_y_at_cells(&self, run: &ColumnRun, at: isize, row: &str) -> (Option<i64>, Option<i64>) {
        let min_y = (run.lower.1 == Some(at))
            .then(|| self.node_pin_y(&run.lower.0, row).map(|(y0, _)| y0))
            .flatten();
        let max_y = (run.upper.1 == Some(at))
            .then(|| self.node_pin_y(&run.upper.0, row).map(|(_, y1)| y1))
            .flatten();
        (min_y, max_y)
    }

    /// Whether two column runs `r1` and `r2` meet only at a single `Def::Cells`
    /// row in `frame` and their placed vertical extents on that row are
    /// strictly disjoint.
    fn runs_apart_at_cells(&self, frame: usize, r1: &ColumnRun, r2: &ColumnRun) -> bool {
        let (top, bottom) = (r1.top.max(r2.top), r1.bottom.min(r2.bottom));
        if top != bottom {
            return false;
        }
        let Some(row) = self.cells_row_at(frame, top) else {
            return false;
        };
        let y1 = self.run_y_at_cells(r1, top, row);
        let y2 = self.run_y_at_cells(r2, top, row);
        y_ranges_apart(y1, y2)
    }

    /// Whether column run `run` and station node `node` at line index `at` in
    /// `frame` (a `Def::Cells` row) are strictly disjoint in y by their placed
    /// pin extents on that row.
    fn run_and_node_apart_at_cells(
        &self,
        frame: usize,
        run: &ColumnRun,
        node: &str,
        at: isize,
    ) -> bool {
        let Some(row) = self.cells_row_at(frame, at) else {
            return false;
        };
        let Some((n0, n1)) = self.node_pin_y(node, row) else {
            return false;
        };
        let r_y = self.run_y_at_cells(run, at, row);
        y_ranges_apart(r_y, (Some(n0), Some(n1)))
    }

    /// Whether two station nodes `a` and `b` at line index `at` in `frame` (a
    /// `Def::Cells` row) stand on pins of that row whose placed y-ranges are
    /// strictly disjoint.
    fn nodes_apart_at_cells(&self, frame: usize, a: &str, b: &str, at: isize) -> bool {
        let Some(row) = self.cells_row_at(frame, at) else {
            return false;
        };
        let (Some((a0, a1)), Some((b0, b1))) = (self.node_pin_y(a, row), self.node_pin_y(b, row))
        else {
            return false;
        };
        y_ranges_apart((Some(a0), Some(a1)), (Some(b0), Some(b1)))
    }

    /// The items of two columns' metal that face each other on `layer` at
    /// overlapping heights: their runs where both run on the layer, each run
    /// of a column that a continued rail parts into runs against those of
    /// the other's that overlap it in height, but two that meet at one line
    /// alone, where a path of a run's pieces leads from
    /// the first's join to the second's, which orders them, or where both
    /// stand on one cell's pin on their own metal, or where both stand on pins
    /// of one row of cells whose placed y-ranges keep them disjoint in height;
    /// else a join on it of one against the other's run, where the run reaches
    /// the join's height, or against its join at that height (again skipping
    /// pairs that stand on pins of one row of cells at disjoint heights). Two
    /// joins on one run's or rail's metal of the layer are left out, which its
    /// pieces order. Where neither has a join that faces the other there, a pin
    /// that a column stands on on its own metal, the layer, stands for it:
    /// its support, the pin's terminal as the rows place it, which an order
    /// keeps the other's metal from whole, rather than the pin's point and
    /// its landing, which may stand anywhere within a long terminal
    /// ([`Expander::pin_terminal`]). Two columns that stand on one pin take
    /// no order, its metal joining them, whether one runs from it or
    /// neither does; two that stand on two pins alone are given back as such
    /// (`Facing::terminals`), whose terminals the cell places, for
    /// [`Expander::columns_order`] to hold the written order against, which
    /// it refuses where the terminals stand the other way across x and
    /// otherwise orders nothing. A
    /// strap's stops that its pieces order take none either, judged by the
    /// pin nodes before the terminal stands for them. `None` where nothing of
    /// either faces the other there.
    fn facing_on(&self, a: &ColumnMetal, b: &ColumnMetal, layer: &str) -> Option<Facing> {
        let frame = a.frame;
        let runs = |c: &ColumnMetal| -> Vec<ColumnRun> {
            if c.layer == layer {
                c.runs.clone()
            } else {
                Vec::new()
            }
        };
        let joins = |c: &ColumnMetal| -> Vec<(String, isize, isize)> {
            c.joins
                .iter()
                .filter(|(m, ..)| m.layers.contains(layer))
                .map(|(m, top, bottom)| (m.name.clone(), *top, *bottom))
                .collect()
        };
        let (ra, rb) = (runs(a), runs(b));
        // Of a column that a continued rail parts into runs, each run faces
        // those of the other's that overlap it in height alone, as each
        // stands where its rail does.
        let parted = ra.len() > 1 || rb.len() > 1;
        if !ra.is_empty() && !rb.is_empty() {
            let mut pairs = Vec::new();
            let mut overlapped = false;
            for r1 in &ra {
                for r2 in &rb {
                    if parted && r1.top.max(r2.top) > r1.bottom.min(r2.bottom) {
                        continue;
                    }
                    overlapped = true;
                    if !self.runs_meet_joined(a, b, (r1.top, r1.bottom), (r2.top, r2.bottom))
                        && !self.runs_apart_at_cells(frame, r1, r2)
                    {
                        pairs.push((r1.piece.clone(), r2.piece.clone()));
                    }
                }
            }
            if !overlapped {
                return None;
            }
            return Some(Facing {
                pairs,
                terminals: Vec::new(),
            });
        }
        let mut candidates: Vec<(String, String)> = Vec::new();
        let mut apart_in_y = false;
        for r1 in &ra {
            for (y, t2, b2) in joins(b) {
                if r1.top <= b2 && t2 <= r1.bottom {
                    if t2 == b2 && self.run_and_node_apart_at_cells(frame, r1, &y, t2) {
                        apart_in_y = true;
                    } else {
                        candidates.push((r1.piece.clone(), y));
                    }
                }
            }
        }
        for r2 in &rb {
            for (x, t2, b2) in joins(a) {
                if r2.top <= b2 && t2 <= r2.bottom {
                    if t2 == b2 && self.run_and_node_apart_at_cells(frame, r2, &x, t2) {
                        apart_in_y = true;
                    } else {
                        candidates.push((x, r2.piece.clone()));
                    }
                }
            }
        }
        if ra.is_empty() && rb.is_empty() {
            let theirs = joins(b);
            for (x, t1, b1) in joins(a) {
                for (y, t2, b2) in &theirs {
                    if t1 <= *b2 && *t2 <= b1 {
                        if t1 == b1
                            && *t2 == *b2
                            && t1 == *t2
                            && self.nodes_apart_at_cells(frame, &x, y, t1)
                        {
                            apart_in_y = true;
                        } else {
                            candidates.push((x.clone(), y.clone()));
                        }
                    }
                }
            }
        }
        if candidates.is_empty() {
            let pins = |c: &ColumnMetal| -> Vec<(String, isize, isize)> {
                if c.layer == layer {
                    c.pins.clone()
                } else {
                    Vec::new()
                }
            };
            let station = |node: &String| self.flush_stations.get(node);
            let shares = |c: &ColumnMetal, pin: &String| {
                pins(c)
                    .iter()
                    .any(|(own, ..)| station(own).is_some() && station(own) == station(pin))
            };
            let mut paired = false;
            let mut terminals: Vec<(String, String)> = Vec::new();
            for r1 in &ra {
                for (y, t2, b2) in pins(b) {
                    if r1.top <= b2 && t2 <= r1.bottom {
                        if shares(a, &y) {
                            return Some(Facing::default());
                        }
                        if t2 == b2 && self.run_and_node_apart_at_cells(frame, r1, &y, t2) {
                            apart_in_y = true;
                            continue;
                        }
                        if !self.joined_on(&r1.piece, &y, layer) {
                            candidates.push((r1.piece.clone(), self.pin_terminal(&y)));
                        }
                        paired = true;
                    }
                }
            }
            for r2 in &rb {
                for (x, t2, b2) in pins(a) {
                    if r2.top <= b2 && t2 <= r2.bottom {
                        if shares(b, &x) {
                            return Some(Facing::default());
                        }
                        if t2 == b2 && self.run_and_node_apart_at_cells(frame, r2, &x, t2) {
                            apart_in_y = true;
                            continue;
                        }
                        if !self.joined_on(&x, &r2.piece, layer) {
                            candidates.push((self.pin_terminal(&x), r2.piece.clone()));
                        }
                        paired = true;
                    }
                }
            }
            if ra.is_empty() && rb.is_empty() {
                let ours: Vec<(String, isize, isize, bool)> = joins(a)
                    .into_iter()
                    .map(|(n, t, b)| (n, t, b, false))
                    .chain(pins(a).into_iter().map(|(n, t, b)| (n, t, b, true)))
                    .collect();
                let theirs: Vec<(String, isize, isize, bool)> = joins(b)
                    .into_iter()
                    .map(|(n, t, b)| (n, t, b, false))
                    .chain(pins(b).into_iter().map(|(n, t, b)| (n, t, b, true)))
                    .collect();
                for (x, t1, b1, x_pin) in &ours {
                    for (y, t2, b2, y_pin) in &theirs {
                        if *t1 > *b2 || *t2 > *b1 {
                            continue;
                        }
                        if *t1 == *b1
                            && *t2 == *b2
                            && *t1 == *t2
                            && self.nodes_apart_at_cells(frame, x, y, *t1)
                        {
                            apart_in_y = true;
                            continue;
                        }
                        paired = true;
                        if *x_pin && *y_pin {
                            if station(x).is_some() && station(x) == station(y) {
                                return Some(Facing::default());
                            }
                            terminals.push((x.clone(), y.clone()));
                            continue;
                        }
                        // Joined on the layer's metal by the original
                        // nodes, a strap's stops, which its pieces order;
                        // the terminal stands for the pin only after.
                        if self.joined_on(x, y, layer) {
                            continue;
                        }
                        let x = if *x_pin {
                            self.pin_terminal(x)
                        } else {
                            x.clone()
                        };
                        let y = if *y_pin {
                            self.pin_terminal(y)
                        } else {
                            y.clone()
                        };
                        candidates.push((x, y));
                    }
                }
            }
            if candidates.is_empty() && paired {
                return Some(Facing {
                    pairs: Vec::new(),
                    terminals,
                });
            }
        }
        if candidates.is_empty() {
            return apart_in_y.then(Facing::default);
        }
        Some(Facing {
            pairs: candidates
                .into_iter()
                .filter(|(x, y)| !self.joined_on(x, y, layer))
                .collect(),
            terminals: Vec::new(),
        })
    }

    /// Two columns that the text binds: on each of `layers`, what of each
    /// faces the other there ([`Expander::facing_on`]), `left` left of
    /// `right`; or a diagnostic where nothing faces on a layer that
    /// `resolve` binds them on, which would leave the pair unordered.
    fn columns_order(&mut self, left: Id, right: Id, layers: &[String]) {
        let variant = self.variant;
        let (a, b) = match (
            self.foreign_only_frame(left),
            self.foreign_only_frame(right),
        ) {
            (Some(Some(fa)), Some(Some(fb))) if fa == fb => (
                self.column_metal_in(left, fa),
                self.column_metal_in(right, fb),
            ),
            _ => (self.column_metal(left), self.column_metal(right)),
        };
        let (Some(a), Some(b)) = (a, b) else {
            return;
        };
        let mut pairs: Pairs = Vec::new();
        for layer in layers {
            let Some(found) = self.facing_on(&a, &b, layer) else {
                let message = format!(
                    "the expansion finds nothing of {} and {} on {layer} that faces the other, \
                     where their metal overlaps in height: a fault of the expansion's, which \
                     would leave their order unstated",
                    variant.name(left),
                    variant.name(right)
                );
                self.fail(variant.thing(right).range, message);
                continue;
            };
            for (x, y) in &found.terminals {
                let rect = |pin: &String| {
                    self.placed
                        .support_named(&self.pin_terminal(pin))
                        .and_then(|o| o.rect.as_option())
                        .map(|r| (r.x0, r.x1))
                };
                let (Some(rx), Some(ry)) = (rect(x), rect(y)) else {
                    add(&mut pairs, (x.clone(), y.clone()), layer);
                    continue;
                };
                if rx.0 >= ry.1 {
                    let message = format!(
                        "{} is written left of {} in `columns`, but each stands on a pin of a \
                         cell alone, whose terminals the cell places the other way: {}'s right \
                         of {}'s, across x; write the two in the order that the cell places them",
                        variant.name(left),
                        variant.name(right),
                        variant.name(left),
                        variant.name(right)
                    );
                    self.fail(variant.thing(right).range, message);
                }
                // Terminals in the written order, or overlapping across x,
                // take no order: two pins on one layer that overlap across x
                // stand one above the other in the cell, where their straps
                // have room, or are one piece of metal, which joins them. An
                // order of their points would ask a space between landings
                // that the cell keeps apart in y already.
            }
            for pair in found.pairs {
                add(&mut pairs, pair, layer);
            }
        }
        let label = format!("left_of({}, {})", self.label(left), self.label(right));
        let range = variant.thing(right).range;
        for ((x, y), on) in pairs {
            let what = format!(
                "the order of {} left of {}, as `columns` writes them and their metal on {} \
                 overlaps in height",
                variant.name(left),
                variant.name(right),
                on.join(", ")
            );
            self.order(
                Direction::LEFT_TO_RIGHT,
                &label,
                [x, y],
                &on,
                true,
                range,
                what,
            );
        }
    }

    /// The object that `band`'s order or within of `item` names: a tap
    /// row's rail where `item` has metal on m1, else the row's bound; or a
    /// diagnostic at `range` where the rows place none, which `by` names.
    fn obstacle(&mut self, band: Id, item: &Metal, range: Span, by: &str) -> Option<String> {
        let row = self.lines.band(band);
        let tap = matches!(self.variant.thing(row).def, Def::Rail(_));
        let role = if tap && item.layers.contains("m1") {
            Role::RAIL
        } else {
            Role::BOUND
        };
        self.row_object(band, role, range, by)
    }

    /// Whether `band`'s rail is taken on to `column` beyond its end, which
    /// joins it there.
    fn taken_on(&self, column: Id, band: Id) -> bool {
        self.stations
            .get(&(column, band))
            .is_some_and(|s| s.rail.is_some_and(|(_, beyond)| beyond.is_some()))
    }

    /// Whether `band`'s passive body rail (if any) is taken on to `column`
    /// beyond its end.
    fn body_taken_on(&self, column: Id, band: Id) -> bool {
        let body = match &self.variant.thing(band).def {
            Def::Resistors(r) => Some(r.body),
            Def::Diodes(d) => Some(d.body),
            _ => None,
        };
        body.is_some_and(|b| self.taken_on(column, b))
    }

    /// What of `column` stands for it against `band`, whose height it
    /// reaches: its run, whose place across stands for all of it, or of a
    /// column that a continued rail parts into runs, each run that reaches
    /// the band's height, as each stands where its rail does; or where it
    /// has none, its join at the band.
    fn end_items(&self, column: Id, band: Id) -> Vec<Metal> {
        let Some(metal) = self.column_metal(column) else {
            return Vec::new();
        };
        let Some(&(frame, _)) = self.lines.column.get(&column) else {
            return Vec::new();
        };
        let at = self.place_in(frame, band);
        let reaching: Vec<&ColumnRun> = metal
            .runs
            .iter()
            .filter(|r| metal.runs.len() == 1 || at.is_some_and(|p| r.top <= p && p <= r.bottom))
            .collect();
        if !reaching.is_empty() {
            return reaching
                .into_iter()
                .map(|r| Metal {
                    name: r.piece.clone(),
                    layers: [metal.layer.clone()].into(),
                })
                .collect();
        }
        if let Some(r) = metal.runs.first() {
            return vec![Metal {
                name: r.piece.clone(),
                layers: [metal.layer.clone()].into(),
            }];
        }
        metal
            .joins
            .iter()
            .find(|(_, top, bottom)| at.is_some_and(|p| *top <= p && p <= *bottom))
            .map(|(join, ..)| join.clone())
            .into_iter()
            .collect()
    }

    /// A column against the end of a band whose height it reaches, or
    /// within its ends ([`Expander::within`]): its run or its join at the
    /// band ([`Expander::end_items`]) left of the band's bound or right of
    /// it. A column that the band's rail is taken on to beyond its end
    /// takes no order, as the rail's own metal joins it there.
    /// Of its run's piece alone (`own`), so it holds no via's pad of the
    /// column's across from the band's bound, which a row of capacitor
    /// units' feet's wire's via on the plates' metal takes an order for
    /// up and down instead (feet.rs, [`Expander::feet_orders`]).
    fn end_order(&mut self, column: Id, band: Id, against: Against) {
        if against == Against::Within {
            self.within(column, band);
            return;
        }
        if self.taken_on(column, band) {
            return;
        }
        for item in self.end_items(column, band) {
            self.end_order_item(column, band, against, &item);
        }
    }

    /// One order of [`Expander::end_order`], of `item`, a run or a join of
    /// `column`.
    fn end_order_item(&mut self, column: Id, band: Id, against: Against, item: &Metal) {
        let variant = self.variant;
        let range = variant.thing(column).range;
        let Some(object) = self.obstacle(band, item, range, "an order") else {
            return;
        };
        let (items, label, side) = match against {
            Against::Left => (
                [item.name.clone(), object],
                format!("left_of({}, {})", self.label(column), self.label(band)),
                "left of the left end",
            ),
            _ => (
                [object, item.name.clone()],
                format!("left_of({}, {})", self.label(band), self.label(column)),
                "right of the right end",
            ),
        };
        let what = format!(
            "the order of {} {side} of {}, as `columns` writes them",
            variant.name(column),
            variant.name(band)
        );
        self.order(
            Direction::LEFT_TO_RIGHT,
            &label,
            items,
            &[],
            true,
            range,
            what,
        );
    }

    /// Whether `left`'s item `a` and `right`'s item `b` are already joined on
    /// `layer` by one run or rail's metal: directly when both are nodes, or
    /// when one is a column run and the other is a single-station node joined
    /// to a node on that run. Two vertical runs (both segments) keep their
    /// order so parallel runs across a frame gap stay spaced.
    fn interframe_joined_on(&self, left: Id, a: &str, right: Id, b: &str, layer: &str) -> bool {
        if self.joined_on(a, b, layer) {
            return true;
        }
        let run_nodes = |col: Id, item: &str| -> Option<Vec<&str>> {
            let made = self.columns_made.get(&col)?;
            let run = made
                .runs
                .iter()
                .find(|r| r.first().is_some_and(|&k| made.pieces[k].0 == item))?;
            let mut nodes = Vec::with_capacity(run.len() + 1);
            for &k in run {
                let i = made.pieces[k].1;
                nodes.push(made.chain[i].0.as_str());
                nodes.push(made.chain[i + 1].0.as_str());
            }
            Some(nodes)
        };
        match (run_nodes(left, a), run_nodes(right, b)) {
            (Some(nodes), None) => nodes.into_iter().any(|n| self.joined_on(n, b, layer)),
            (None, Some(nodes)) => nodes.into_iter().any(|n| self.joined_on(a, n, layer)),
            _ => false,
        }
    }

    /// Inter-frame orders for outer columns standing in the gap between two
    /// neighbouring frames (`f` and `f + 1`), enforcing that everything in
    /// frame `f`'s `columns` stands left of everything in frame `f + 1`'s
    /// (stick_format.md, "The layout and its frames"):
    ///
    /// - Each column of frame `f` written after its last `right_end` stands
    ///   left of every band of frame `f + 1` (except a rail or passive body
    ///   rail taken on to it beyond its end, whose own metal joins it there).
    /// - Each band of frame `f` stands left of every column of frame `f + 1`
    ///   written before its first `left_end` (again except a rail or passive
    ///   body rail taken on to it).
    /// - Each such right-outer column of frame `f` and left-outer column of
    ///   frame `f + 1` that share their own run metal layer are ordered left
    ///   to right on that layer (skipping pairs already joined on that layer).
    ///
    /// Same-frame column pairs stay with [`Bound::Columns`], which respects
    /// height disjointness and `mirror_y`.
    fn interframe_orders(&mut self) {
        let variant = self.variant;
        let n = variant.frames.len();
        if n < 2 {
            return;
        }
        let mut outer_l: Vec<Vec<Id>> = Vec::with_capacity(n);
        let mut outer_r: Vec<Vec<Id>> = Vec::with_capacity(n);
        let mut bands: Vec<Vec<Id>> = Vec::with_capacity(n);
        // Columns anchored into another frame's band by `over` or by
        // mixed-frame brackets may stand within that band's ends rather than
        // in the gap between frames; exclude them on that side.
        let mut bracket_left: BTreeSet<Id> = BTreeSet::new();
        let mut bracket_right: BTreeSet<Id> = BTreeSet::new();
        let record_cross_frame =
            |col: Id, band: Id, left: &mut BTreeSet<Id>, right: &mut BTreeSet<Id>| {
                let (Some(&(col_f, _)), Some(&(band_f, _))) =
                    (self.lines.column.get(&col), self.lines.at.get(&band))
                else {
                    return;
                };
                if band_f > col_f {
                    right.insert(col);
                } else if band_f < col_f {
                    left.insert(col);
                }
            };
        for &frame_id in &variant.frames {
            for entry in &variant.frame(frame_id).columns {
                if let ColumnsEntry::Column(col) = entry
                    && let Some(over) = &variant.column(*col).over
                {
                    record_cross_frame(*col, over.of.band, &mut bracket_left, &mut bracket_right);
                }
            }
        }
        for thing in &variant.things {
            let Def::Wire(wire) = &thing.def else {
                continue;
            };
            for item in &wire.joins {
                let Item::Group(group) = item else {
                    continue;
                };
                let mut cols = Vec::new();
                let mut group_bands = Vec::new();
                for join in group {
                    match join {
                        Join::Via(via) => cols.push(variant.via(*via).column),
                        Join::Contacts(c) => group_bands.push(c.of.band),
                        Join::Gate(g) => group_bands.push(g.of.band),
                        Join::End(_) => {}
                    }
                }
                for &col in &cols {
                    for &band in &group_bands {
                        record_cross_frame(col, band, &mut bracket_left, &mut bracket_right);
                    }
                }
            }
        }
        let all_straps = variant.straps.iter().chain(
            variant
                .frames
                .iter()
                .flat_map(|&fid| variant.frame(fid).straps.iter()),
        );
        for strap in all_straps {
            for item in &strap.joins {
                let Item::Group(group) = item else {
                    continue;
                };
                let mut cols = Vec::new();
                let mut group_bands = Vec::new();
                for join in group {
                    match join {
                        StrapJoin::Via(via) => cols.push(variant.via(*via).column),
                        StrapJoin::Contacts(c) => group_bands.push(c.of.band),
                        StrapJoin::Gate(g) => group_bands.push(g.of.band),
                        StrapJoin::Rail(l) => group_bands.push(l.rail),
                    }
                }
                for &col in &cols {
                    for &band in &group_bands {
                        record_cross_frame(col, band, &mut bracket_left, &mut bracket_right);
                    }
                }
            }
        }
        // Propagate cross-frame anchors through effective symmetry pairings:
        // `mirror_y` holds paired columns at equal x (preserving left/right
        // side, and excluding cross-frame `mirror_y` pairs on the facing
        // sides), while `mirror_x` and `half_turn` reflect x across a centre
        // that may sit in another frame (via `about` / `centres`) or reflect
        // an anchored column across either boundary, so cross-frame centres,
        // cross-frame pairs, and reflected partners of anchored columns are
        // excluded on both sides.
        let mut same_x_adj: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        let mut flip_x_adj: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        for &frame_id in &variant.frames {
            for sym in &variant.frame(frame_id).symmetry {
                let swaps_x = sym.kind.swaps_x();
                let mut centre_bands: Vec<Id> = Vec::new();
                if swaps_x {
                    if let Some((a, b)) = &sym.about {
                        centre_bands.push(a.of.band);
                        centre_bands.push(b.of.band);
                    }
                    for centre in &sym.judged.centres {
                        centre_bands.push(centre.a.of.band);
                        centre_bands.push(centre.b.of.band);
                    }
                }
                for (p, q) in &sym.judged.images {
                    let (Place::Column(c1), Place::Column(c2)) = (&p.place, &q.place) else {
                        continue;
                    };
                    if swaps_x {
                        for &col in [c1, c2] {
                            for &band in &centre_bands {
                                record_cross_frame(
                                    col,
                                    band,
                                    &mut bracket_left,
                                    &mut bracket_right,
                                );
                            }
                        }
                    }
                    if c1 == c2 {
                        continue;
                    }
                    if !swaps_x {
                        same_x_adj.entry(*c1).or_default().push(*c2);
                        same_x_adj.entry(*c2).or_default().push(*c1);
                        if let (Some(&(f1, _)), Some(&(f2, _))) =
                            (self.lines.column.get(c1), self.lines.column.get(c2))
                        {
                            if f1 < f2 {
                                bracket_right.insert(*c1);
                                bracket_left.insert(*c2);
                            } else if f2 < f1 {
                                bracket_right.insert(*c2);
                                bracket_left.insert(*c1);
                            }
                        }
                    } else {
                        flip_x_adj.entry(*c1).or_default().push(*c2);
                        flip_x_adj.entry(*c2).or_default().push(*c1);
                        if let (Some(&(f1, _)), Some(&(f2, _))) =
                            (self.lines.column.get(c1), self.lines.column.get(c2))
                            && f1 != f2
                        {
                            bracket_left.insert(*c1);
                            bracket_right.insert(*c1);
                            bracket_left.insert(*c2);
                            bracket_right.insert(*c2);
                        }
                    }
                }
            }
        }
        let mut work: VecDeque<(Id, bool)> = bracket_left
            .iter()
            .map(|&c| (c, false))
            .chain(bracket_right.iter().map(|&c| (c, true)))
            .collect();
        while let Some((col, right)) = work.pop_front() {
            for &nbr in same_x_adj.get(&col).into_iter().flatten() {
                let target = if right {
                    &mut bracket_right
                } else {
                    &mut bracket_left
                };
                if target.insert(nbr) {
                    work.push_back((nbr, right));
                }
            }
            for &nbr in flip_x_adj.get(&col).into_iter().flatten() {
                if bracket_left.insert(nbr) {
                    work.push_back((nbr, false));
                }
                if bracket_right.insert(nbr) {
                    work.push_back((nbr, true));
                }
            }
        }
        for &frame_id in &variant.frames {
            let frame = variant.frame(frame_id);
            let cols = &frame.columns;
            let first_left = cols
                .iter()
                .position(|e| matches!(e, ColumnsEntry::LeftEnd(_)))
                .unwrap_or(cols.len());
            let after_right = cols
                .iter()
                .rposition(|e| matches!(e, ColumnsEntry::RightEnd(_)))
                .map_or(0, |i| i + 1);
            outer_l.push(
                cols[..first_left]
                    .iter()
                    .filter_map(|e| match e {
                        ColumnsEntry::Column(id) if !bracket_left.contains(id) => Some(*id),
                        _ => None,
                    })
                    .collect(),
            );
            outer_r.push(
                cols[after_right..]
                    .iter()
                    .filter_map(|e| match e {
                        ColumnsEntry::Column(id) if !bracket_right.contains(id) => Some(*id),
                        _ => None,
                    })
                    .collect(),
            );
            bands.push(
                frame
                    .rows
                    .iter()
                    .copied()
                    .filter(|&id| {
                        !matches!(variant.thing(id).def, Def::Track(_))
                            && !self.lines.body.contains_key(&id)
                    })
                    .collect(),
            );
        }
        for f in 0..n - 1 {
            for &col in &outer_r[f] {
                let items: Vec<Metal> = self
                    .column_items(col)
                    .into_iter()
                    .filter(|m| !self.is_pin(&m.name))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                for &band in &bands[f + 1] {
                    if self.taken_on(col, band) || self.body_taken_on(col, band) {
                        continue;
                    }
                    for item in &items {
                        self.interframe_end_order(col, band, true, item);
                    }
                }
            }
            for &col in &outer_l[f + 1] {
                let items: Vec<Metal> = self
                    .column_items(col)
                    .into_iter()
                    .filter(|m| !self.is_pin(&m.name))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                for &band in &bands[f] {
                    if self.taken_on(col, band) || self.body_taken_on(col, band) {
                        continue;
                    }
                    for item in &items {
                        self.interframe_end_order(col, band, false, item);
                    }
                }
            }
            for &left in &outer_r[f] {
                let layer = &variant.column(left).layer;
                let left_items: Vec<Metal> = self
                    .column_items(left)
                    .into_iter()
                    .filter(|m| !self.is_pin(&m.name) && m.layers.contains(layer))
                    .collect();
                if left_items.is_empty() {
                    continue;
                }
                for &right in &outer_l[f + 1] {
                    if variant.column(right).layer != *layer {
                        continue;
                    }
                    let right_items: Vec<Metal> = self
                        .column_items(right)
                        .into_iter()
                        .filter(|m| !self.is_pin(&m.name) && m.layers.contains(layer))
                        .collect();
                    if right_items.is_empty() {
                        continue;
                    }
                    let label = format!("left_of({}, {})", self.label(left), self.label(right));
                    let range = variant.thing(right).range;
                    for a in &left_items {
                        for b in &right_items {
                            if self.interframe_joined_on(left, &a.name, right, &b.name, layer) {
                                continue;
                            }
                            let what = format!(
                                "the order of {} left of {}, as `frames` places {}'s frame left \
                                 of {}'s and both run on {layer}",
                                variant.name(left),
                                variant.name(right),
                                variant.name(left),
                                variant.name(right),
                            );
                            self.order(
                                Direction::LEFT_TO_RIGHT,
                                &label,
                                [a.name.clone(), b.name.clone()],
                                std::slice::from_ref(layer),
                                true,
                                range,
                                what,
                            );
                        }
                    }
                }
            }
        }
    }

    /// One inter-frame order of an outer column's `item` against a band of a
    /// neighbouring frame (`col_left`: column in frame `f` left of band in
    /// frame `f + 1`, else band in frame `f` left of column in frame `f + 1`).
    fn interframe_end_order(&mut self, column: Id, band: Id, col_left: bool, item: &Metal) {
        let variant = self.variant;
        let range = variant.thing(column).range;
        let Some(object) = self.obstacle(band, item, range, "an order") else {
            return;
        };
        let (items, label, side) = if col_left {
            (
                [item.name.clone(), object],
                format!("left_of({}, {})", self.label(column), self.label(band)),
                "left",
            )
        } else {
            (
                [object, item.name.clone()],
                format!("left_of({}, {})", self.label(band), self.label(column)),
                "right",
            )
        };
        let what = format!(
            "the order of {} {side} of {}, as `frames` places its frame {side} of {}'s",
            variant.name(column),
            variant.name(band),
            variant.name(band),
        );
        self.order(
            Direction::LEFT_TO_RIGHT,
            &label,
            items,
            &[],
            true,
            range,
            what,
        );
    }

    /// `left_of` between `column` and the contacts of `set`, a set or a
    /// part of one, the column first where `column_first`: of each contact,
    /// one order of the column against its support (`Role::SUPPORT`), which
    /// stands for what holds the contact up on every layer, so with no
    /// layers, as the column's metal and the contact's share none. What
    /// stands for the column is what stands for it against the set's row
    /// ([`Expander::end_items`]), its runs' pieces, whose places across stand
    /// for all of it, or its join at the row, without their pads (`own`);
    /// where it has neither, what stands for it in any frame
    /// ([`Expander::column_items`]). Labelled by the statement.
    fn contacts_order(
        &mut self,
        column: Id,
        set: &ContactSet,
        column_first: bool,
        statement: &Statement,
    ) {
        let variant = self.variant;
        let by = format!("the statement {}", statement.text);
        let Some(contacts) = self.contact_set(set, &by) else {
            return;
        };
        let mut items: Vec<Metal> = self.end_items(column, set.of.band);
        if items.is_empty() {
            items = self.column_items(column);
        }
        if items.is_empty() {
            let message = format!(
                "the expansion makes nothing of {} that the statement {} could order: a fault \
                 of the expansion's",
                variant.name(column),
                statement.text
            );
            self.fail(statement.range, message);
            return;
        }
        let band = self.lines.band(set.of.band);
        let row = variant.thing(band).label.clone().unwrap_or_default();
        let side = if column_first { "left" } else { "right" };
        for contact in contacts {
            let Some(support) = self.placed.support(&row, contact) else {
                let message = format!(
                    "{} is placed with no support of its contact {}, which the statement {} \
                     orders {} against",
                    variant.name(band),
                    contact.name,
                    statement.text,
                    variant.name(column)
                );
                self.fail(set.range, message);
                continue;
            };
            let object = support.name.clone();
            for item in &items {
                let pair = if column_first {
                    [item.name.clone(), object.clone()]
                } else {
                    [object.clone(), item.name.clone()]
                };
                let what = format!(
                    "the order of {} {side} of {}'s contact {}, which the statement {} states",
                    variant.name(column),
                    variant.name(band),
                    contact.name,
                    statement.text
                );
                self.order(
                    Direction::LEFT_TO_RIGHT,
                    &statement.text,
                    pair,
                    &[],
                    true,
                    statement.range,
                    what,
                );
            }
        }
    }

    /// What stands for `column` across x wherever it stands: its first
    /// piece, whose place across stands for all of it, as the column is
    /// straight, or of a column that a continued rail parts into runs, each
    /// run's first piece; where it has none, each of its joins, of every
    /// frame. A
    /// column between two frames may have its only joins in the frame
    /// beside its own, or a variant's `when` leave it none in its own, which
    /// its metal in its frame's lines ([`Expander::column_metal`]) leaves
    /// out.
    fn column_items(&self, column: Id) -> Vec<Metal> {
        let Some(made) = self.columns_made.get(&column) else {
            return Vec::new();
        };
        if !made.runs.is_empty() {
            return made
                .runs
                .iter()
                .filter_map(|run| run.first())
                .map(|&k| Metal {
                    name: made.pieces[k].0.clone(),
                    layers: [self.variant.column(column).layer.clone()].into(),
                })
                .collect();
        }
        made.chain
            .iter()
            .filter(|(node, lines)| !lines.is_empty() && self.has_node(node))
            .map(|(node, _)| self.node_metal(node))
            .collect()
    }

    /// A column written within the ends of a band whose height it reaches,
    /// held across x within the band's bound, or its tap's rail for metal
    /// on m1, as [`Expander::obstacle`] picks the object that an order
    /// would name (graph.proto's `Within`, at neither end): its run, a
    /// segment, or where it has none, its join at the band, a via or a
    /// junction, as [`column_within`] holds them (stick_format.md, "Row ends";
    /// decisions/routing.md, "A column written within a band's
    /// ends is held there by the IR's own relation, ..."). Named as a
    /// strap's landing at its rail's end is, its label and its item. A
    /// rail is never taken on to a column within its ends, which lands at
    /// a pin of it (stick_format.md, "Rails"), so no within meets
    /// [`Expander::taken_on`]. Once for each item and object, as a row of
    /// resistors and its body, two bands, are one row's bound. A column
    /// that stands on a row of cells' pin alone takes none: the pin's point
    /// stands within its terminal, a cell's, which the row holds within its
    /// ends, and a within holds no pin.
    fn within(&mut self, column: Id, band: Id) {
        for item in self.end_items(column, band) {
            self.within_item(column, band, item);
        }
    }

    /// One within of [`Expander::within`], of `item`, a run or a join of
    /// `column`.
    fn within_item(&mut self, column: Id, band: Id, item: Metal) {
        let variant = self.variant;
        if self.is_pin(&item.name) {
            return;
        }
        let range = variant.thing(column).range;
        let Some(object) = self.obstacle(band, &item, range, "a within") else {
            return;
        };
        if self
            .graph
            .withins
            .iter()
            .any(|w| w.item == item.name && w.object == object)
        {
            return;
        }
        let band_label = self.label(band);
        let label = format!(
            "left_end({band_label}), {}, right_end({band_label})",
            self.label(column)
        );
        let name = format!("{label}/{}", item.name);
        if !self.claim(&name, range) {
            return;
        }
        self.graph
            .withins
            .push(column_within(&name, item.name, object, label));
        let what = format!(
            "the hold of {} within the width of {}, as `columns` writes it between the band's \
             ends",
            variant.name(column),
            variant.name(band)
        );
        self.withins.push(origin(&name, range, what));
    }

    /// What stands for wire `wire` in an order: of each of its straight
    /// runs, its first piece, of one place across the run, with the run's
    /// pieces ([`run_items`]).
    fn wire_items(&self, wire: Id) -> Vec<(Metal, Vec<usize>)> {
        match self.wires_made.get(&wire) {
            Some(made) => self.run_items(made, &self.variant.wire(wire).layer),
            None => Vec::new(),
        }
    }

    /// What stands for a run on `layer`, `made`, in an order: of each of
    /// its straight runs, its first piece, of one place across the run,
    /// with the run's pieces' indices, as the lowering finds its runs, which
    /// a continued rail pin parts into runs that each stand where their rail
    /// does (`Made.runs`); or its one stop where it has no piece, with none.
    fn run_items(&self, made: &run::Made, layer: &str) -> Vec<(Metal, Vec<usize>)> {
        if made.pieces.is_empty() {
            return match made.stops.as_slice() {
                [stop] => vec![(self.node_metal(stop), Vec::new())],
                _ => Vec::new(),
            };
        }
        made.runs
            .iter()
            .cloned()
            .map(|run| {
                let item = Metal {
                    name: made.pieces[run[0]].0.clone(),
                    layers: [layer.to_string()].into(),
                };
                (item, run)
            })
            .collect()
    }

    /// Each track of a frame against the nearest band above it and below
    /// it, and the straps on their lines: a track in `rows` against its
    /// neighbours there, and a track of a row's `above` or `below`, or a row
    /// of cells', which may lie over its own row, against the nearest band
    /// beyond that row on each side. Of each of its wires, its first piece,
    /// or its one stop.
    fn tracks_in_rows(&mut self) {
        let variant = self.variant;
        for &frame in &variant.frames {
            let rows = &variant.frame(frame).rows;
            let band = |id: &&Id| !matches!(variant.thing(**id).def, Def::Track(_));
            for (i, &line) in rows.iter().enumerate() {
                let above = rows[..i].iter().rev().find(band).copied();
                let below = rows[i + 1..].iter().find(band).copied();
                match &variant.thing(line).def {
                    Def::Track(_) => self.track_against(line, above, below, None),
                    Def::Row(row) => {
                        for &track in row.above.iter().chain(&row.below) {
                            self.track_against(track, above, below, Some(line));
                        }
                    }
                    Def::Cells(row) => {
                        for &track in row.above.iter().chain(&row.below) {
                            self.track_against(track, above, below, Some(line));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Track `track` below band `above` and above band `below`, and the
    /// straps on their lines, each straight run of each of its wires
    /// ([`Expander::beyond_row`]); `row` is the row whose `above` or `below`
    /// holds it, beyond which the bands stand. A row of cells' own track
    /// takes no order against the row itself: it may stand over the row.
    fn track_against(&mut self, track: Id, above: Option<Id>, below: Option<Id>, row: Option<Id>) {
        let variant = self.variant;
        let range = variant.thing(track).range;
        let Def::Track(t) = &variant.thing(track).def else {
            return;
        };
        for &wire in &t.wires {
            for (item, run) in self.wire_items(wire) {
                // A run of a row of cells' own track that lands on the pins
                // of the row of cells beyond it, on its own layer, is held
                // there by the pin, as on its own row's: no order against
                // that row's bound, though against the straps on its line.
                // A row of transistors' own track and a track in `rows`
                // escape to a row's contacts outside its bound, and keep it.
                let cells = |band: Id| matches!(variant.thing(band).def, Def::Cells(_));
                let held = |band: Id| {
                    row.is_some_and(cells)
                        && cells(band)
                        && self
                            .wires_made
                            .get(&wire)
                            .is_some_and(|made| made.lands_on(&run, band))
                };
                let spared: Vec<Id> = above
                    .into_iter()
                    .chain(below)
                    .filter(|&b| held(b))
                    .collect();
                self.beyond_row(track, &item, above, below, row, range, &spared);
            }
        }
    }

    /// Track `track`'s item `item` below band `above` and above band
    /// `below`, and the straps on their lines; `row` is the row whose
    /// `above` or `below` holds it, beyond which the bands stand. Of a band
    /// of `spared`, whose pins the item's run lands on, its caller judges,
    /// the straps alone, not its bound.
    #[allow(clippy::too_many_arguments)]
    fn beyond_row(
        &mut self,
        track: Id,
        item: &Metal,
        above: Option<Id>,
        below: Option<Id>,
        row: Option<Id>,
        range: Span,
        spared: &[Id],
    ) {
        let variant = self.variant;
        for (band, upper) in [(above, true), (below, false)] {
            let Some(band) = band else { continue };
            let side = if upper { "above" } else { "below" };
            let nearest = match row {
                Some(row) => format!("the nearest band {side} its row {}", variant.name(row)),
                None => format!("the nearest band {side} it in `rows`"),
            };
            self.strap_orders(track, item, band, upper, &nearest);
            if spared.contains(&band) {
                continue;
            }
            let Some(object) = self.obstacle(band, item, range, "an order") else {
                continue;
            };
            let (items, label, how) = if upper {
                (
                    [object, item.name.clone()],
                    format!("above({}, {})", self.label(band), self.label(track)),
                    "below",
                )
            } else {
                (
                    [item.name.clone(), object],
                    format!("above({}, {})", self.label(track), self.label(band)),
                    "above",
                )
            };
            let what = format!(
                "the order of {} {how} {}, {nearest}",
                variant.name(track),
                variant.name(band),
            );
            self.order(
                Direction::TOP_TO_BOTTOM,
                &label,
                items,
                &[],
                true,
                range,
                what,
            );
        }
    }

    /// Track `track`'s item `item` against each strap between things side
    /// by side on `band`'s line, which stands at the band's height, in the
    /// order that the track keeps against the band: below it where `upper`,
    /// the band above the track. Of each straight run of the strap, its
    /// first piece, or its one stop, as a run is straight; `nearest` says
    /// which band it is to the track. A strap on a row of resistors' body is on
    /// its row's band, which `rows` names, and its order names the body.
    fn strap_orders(&mut self, track: Id, item: &Metal, band: Id, upper: bool, nearest: &str) {
        let variant = self.variant;
        let band = self.lines.band(band);
        let range = variant.thing(track).range;
        // Each straight run of each strap, as a continued rail pin parts
        // one into runs that each stand where their rail does.
        let straps: Vec<(String, Id, String)> = self
            .straps_made
            .iter()
            .filter_map(|s| {
                let on = *s.bands.iter().find(|&&b| self.lines.band(b) == band)?;
                let items = match s.made.stops.as_slice() {
                    _ if !s.made.pieces.is_empty() => s
                        .made
                        .runs
                        .iter()
                        .map(|run| s.made.pieces[run[0]].0.clone())
                        .collect(),
                    [stop] => vec![stop.clone()],
                    _ => return None,
                };
                Some(items.into_iter().map(move |at| (s.name.clone(), on, at)))
            })
            .flatten()
            .collect();
        for (strap, on, at) in straps {
            let (items, label, how) = if upper {
                (
                    [at, item.name.clone()],
                    format!("above({}, {})", self.label(on), self.label(track)),
                    "below",
                )
            } else {
                (
                    [item.name.clone(), at],
                    format!("above({}, {})", self.label(track), self.label(on)),
                    "above",
                )
            };
            let height = if on == band {
                variant.name(band)
            } else {
                format!("{}, of {}", variant.name(on), variant.name(band))
            };
            let what = format!(
                "the order of {} {how} the strap {strap}, which stands at the height of \
                 {height}, {nearest}",
                variant.name(track),
            );
            self.order(
                Direction::TOP_TO_BOTTOM,
                &label,
                items,
                &[],
                true,
                range,
                what,
            );
        }
    }

    /// Whether `a` and `b` are two joins of one column whose pieces already
    /// stand `a` above `b`.
    fn column_stands(&self, a: Id, b: Id) -> bool {
        let variant = self.variant;
        let (Def::Via(x), Def::Via(y)) = (&variant.thing(a).def, &variant.thing(b).def) else {
            return false;
        };
        if x.column != y.column {
            return false;
        }
        let Some(made) = self.columns_made.get(&x.column) else {
            return false;
        };
        let at = |via: Id| {
            let line = line_of_via(variant, via)?;
            made.chain
                .iter()
                .position(|(_, lines)| lines.contains(&line))
        };
        matches!((at(a), at(b)), (Some(i), Some(j)) if i < j)
    }

    /// The nodes of thing `id`'s metal and its pieces, as they stand: a
    /// via's join; a column's joins and edges and its pieces, top to bottom;
    /// a wire's stops and landings and its pieces, left to right; a track's
    /// wires'.
    fn parts(&self, id: Id) -> (Vec<String>, Vec<String>) {
        let variant = self.variant;
        match &variant.thing(id).def {
            Def::Via(via) => {
                let station = line_of_via(variant, id)
                    .and_then(|line| self.stations.get(&(via.column, line)))
                    .map(|s| s.name.clone())
                    .filter(|name| self.has_node(name));
                (station.into_iter().collect(), Vec::new())
            }
            Def::Column(_) => match self.columns_made.get(&id) {
                Some(made) => (
                    made.chain
                        .iter()
                        .map(|(n, _)| n.clone())
                        .filter(|n| self.has_node(n))
                        .collect(),
                    made.pieces.iter().map(|(p, _)| p.clone()).collect(),
                ),
                None => (Vec::new(), Vec::new()),
            },
            Def::Wire(_) => match self.wires_made.get(&id) {
                Some(made) => (
                    made.metal.iter().cloned().collect(),
                    made.pieces.iter().map(|(p, ..)| p.clone()).collect(),
                ),
                None => (Vec::new(), Vec::new()),
            },
            Def::Track(track) => {
                let mut nodes = Vec::new();
                let mut pieces = Vec::new();
                for &w in &track.wires {
                    let (n, p) = self.parts(w);
                    nodes.extend(n);
                    pieces.extend(p);
                }
                (nodes, pieces)
            }
            _ => (Vec::new(), Vec::new()),
        }
    }

    /// The individual units of `id` for authored orders: each wire of a track,
    /// or `id` itself.
    fn order_units(&self, id: Id) -> Vec<Id> {
        match &self.variant.thing(id).def {
            Def::Track(track) => track.wires.clone(),
            _ => vec![id],
        }
    }

    /// The via slots of stepped via stacks on `id` (a wire or track), each
    /// with its lower via's bottom and middle metals (`run::SteppedSlots`).
    fn stepped_vias(&self, id: Id) -> Vec<run::SteppedSlots> {
        match &self.variant.thing(id).def {
            Def::Wire(_) => self
                .wires_made
                .get(&id)
                .map(|made| made.stepped_vias.clone())
                .unwrap_or_default(),
            Def::Track(track) => track
                .wires
                .iter()
                .flat_map(|&w| self.stepped_vias(w))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The layers that thing `id` has metal on: its joins' and its pieces',
    /// plus the bottom metal of any stepped via stack's `low_via` when
    /// `include_stepped_low` holds (its middle metal is `high_via`'s too).
    fn thing_layers(&self, id: Id, include_stepped_low: bool) -> BTreeSet<String> {
        let (nodes, pieces) = self.parts(id);
        let mut layers: BTreeSet<String> = nodes.iter().flat_map(|n| self.node_layers(n)).collect();
        if include_stepped_low {
            for slots in self.stepped_vias(id) {
                layers.insert(slots.bottom);
            }
        }
        for p in &pieces {
            if let Some(s) = self.graph.segments.iter().find(|s| s.name == *p) {
                layers.insert(s.layer.clone());
            }
        }
        layers
    }

    /// What of thing `id` has metal on `layer` that a statement orders on
    /// `side`: of its pieces on the layer, which stand in one line, the one
    /// nearest that side, with its ends' pads, or of a column that a
    /// continued rail parts into runs, ordered left or right, the first
    /// piece on the layer of each run, as each stands where its rail does;
    /// and every other join of it with metal on the layer, an interior
    /// one's too; of a track, each wire's. When `include_stepped_low` holds,
    /// stepped via stacks' `low_via` slots are also included on both their
    /// metals, the bottom and the middle one.
    fn facing(&self, id: Id, side: Side, layer: &str, include_stepped_low: bool) -> Vec<Metal> {
        if let Def::Track(track) = &self.variant.thing(id).def {
            return track
                .wires
                .iter()
                .flat_map(|&w| self.facing(w, side, layer, include_stepped_low))
                .collect();
        }
        let (nodes, pieces) = self.parts(id);
        let mut found: Vec<Metal> = nodes
            .iter()
            .map(|n| self.node_metal(n))
            .filter(|m| m.layers.contains(layer))
            .collect();
        if include_stepped_low {
            for slots in self.stepped_vias(id) {
                let on_low = slots.bottom == layer || slots.mid == layer;
                if on_low && !found.iter().any(|m| m.name == slots.low) {
                    found.push(Metal {
                        name: slots.low,
                        layers: [layer.to_string()].into(),
                    });
                }
            }
        }
        let on: Vec<&String> = pieces
            .iter()
            .filter(|p| {
                self.graph
                    .segments
                    .iter()
                    .any(|s| s.name == **p && s.layer == layer)
            })
            .collect();
        // A column's pieces stand top to bottom, a wire's left to right.
        let column = matches!(self.variant.thing(id).def, Def::Column(_));
        let piece = match side {
            Side::Bottom if column => on.last(),
            Side::Right if !column => on.last(),
            _ => on.first(),
        };
        let parted = self
            .columns_made
            .get(&id)
            .filter(|made| column && made.runs.len() > 1)
            .filter(|_| matches!(side, Side::Left | Side::Right));
        let chosen: Vec<&String> = match parted {
            Some(made) => made
                .runs
                .iter()
                .filter_map(|run| {
                    run.iter()
                        .map(|&k| &made.pieces[k].0)
                        .find(|p| on.iter().any(|q| q == p))
                })
                .collect(),
            None => piece.copied().into_iter().collect(),
        };
        for piece in chosen {
            // The piece holds its ends' pads, which the order keeps with it.
            if let Some(s) = self.graph.segments.iter().find(|s| s.name == *piece) {
                found.retain(|m| m.name != s.start && m.name != s.end);
            }
            found.push(Metal {
                name: piece.clone(),
                layers: [layer.to_string()].into(),
            });
        }
        found
    }

    /// Each `most_gap(a, b, length)` as the graph's distance (graph.proto's
    /// `Distance`): of two columns, what stands for each, its run's piece,
    /// whose x is its centre line's, or where it has none its join, a via, a
    /// junction or a row of cells' pin that it stands on, held at most
    /// `length` nm apart across x by their points; of two joins, the front
    /// end's labelled vias, what stands for each (`join_item`), held at most
    /// `length` nm apart up and down (`Distance.across_y`); named and
    /// labelled by the statement's text, which the lowering's reasons quote
    /// (stick_format.md, "Stating a choice"); refused at the statement where
    /// a column is one that a continued upright rail parts into runs, which
    /// has no one centre line. The front end refuses a column and a join.
    pub(super) fn distances(&mut self) {
        let variant = self.variant;
        for statement in &variant.statements {
            let StatementKind::MostGap { a, b, length } = statement.kind else {
                continue;
            };
            let joins = [a, b]
                .iter()
                .all(|&id| matches!(variant.thing(id).def, Def::Via(_)));
            if joins {
                let (first, second) = (self.join_item(a), self.join_item(b));
                for (join, item) in [(a, &first), (b, &second)] {
                    if item.is_none() {
                        let message = format!(
                            "the expansion makes nothing of {} that a distance holds, a via, a \
                             junction or a pin where its column meets its line: a fault of the \
                             expansion's",
                            variant.name(join)
                        );
                        self.fail(statement.range, message);
                    }
                }
                let (Some(first), Some(second)) = (first, second) else {
                    continue;
                };
                // A join where its column continues an upright rail pin
                // stands at the rail's end that the column runs on from, at
                // both where it runs on from both, so no point of its own
                // stands for it.
                let at_ends: Vec<(Id, String)> = [(a, &first), (b, &second)]
                    .into_iter()
                    .filter_map(|(join, item)| {
                        self.rail_ends.get(item).map(|set| (join, set.clone()))
                    })
                    .collect();
                for (join, set) in &at_ends {
                    let join = *join;
                    let column = variant.via(join).column;
                    let message = format!(
                        "{} joins {} on one of {set}, a cell's rail pin that stands upright, \
                         which {} continues, so the graph holds the join at each end of the \
                         rail that the column runs on from, and at no point of its own that \
                         `most_gap` could hold up and down: bound a join of {} on a track or a \
                         tap row's rail",
                        variant.name(join),
                        variant.name(column),
                        variant.name(column),
                        variant.name(column)
                    );
                    self.fail(statement.range, message);
                }
                if !at_ends.is_empty() {
                    continue;
                }
                // Two joins of one column on one line are one station, one
                // point, which a bound can't hold at a distance from itself.
                // The text settles it, so `resolve` refuses them first (the
                // front end's checks/relations.rs, `most_gap`); held here
                // too, so that the graph never holds an item at a distance
                // from itself.
                if first == second {
                    let message = format!(
                        "{} and {} join {} at one place, which the expansion makes one point, \
                         {first}, so `most_gap` would hold a point at a distance from itself, \
                         which states nothing: bound joins at two points",
                        variant.name(a),
                        variant.name(b),
                        variant.name(variant.via(a).column)
                    );
                    self.fail(statement.range, message);
                    continue;
                }
                let what = format!(
                    "the bound of {} and {} at most {length} nm apart up and down, as the \
                     statement writes it",
                    variant.name(a),
                    variant.name(b)
                );
                self.distance(statement, first, second, length, true, what);
                continue;
            }
            // A column that a continued rail parts into runs, each standing
            // where its rail does, has no one centre line for the bound.
            let parted: Vec<Id> = [a, b]
                .into_iter()
                .filter(|c| self.columns_made.get(c).is_some_and(|m| m.runs.len() > 1))
                .collect();
            for column in &parted {
                let message = format!(
                    "{} continues a cell's rail pin that stands upright, which parts it into \
                     runs that each stand at their rail's middle, so it has no one centre line \
                     that `most_gap` could hold: bound a column that runs straight",
                    variant.name(*column)
                );
                self.fail(statement.range, message);
            }
            if !parted.is_empty() {
                continue;
            }
            let (first, second) = (self.distance_item(a), self.distance_item(b));
            for (column, item) in [(a, &first), (b, &second)] {
                if item.is_some() {
                    continue;
                }
                let message = format!(
                    "the expansion makes nothing of {} that a distance holds, a piece of its run, \
                     a via, a junction or a pin: a fault of the expansion's",
                    variant.name(column)
                );
                self.fail(statement.range, message);
            }
            let (Some(first), Some(second)) = (first, second) else {
                continue;
            };
            let what = format!(
                "the bound of {} and {} at most {length} nm apart, as the statement writes it",
                variant.name(a),
                variant.name(b)
            );
            self.distance(statement, first, second, length, false, what);
        }
    }

    /// The graph's distance of `first` and `second` that `statement` states,
    /// at most `length` nm apart, across y where `across_y`, named and
    /// labelled by its text, with its provenance `what`; once, as a name is
    /// claimed once.
    fn distance(
        &mut self,
        statement: &Statement,
        first: String,
        second: String,
        length: i64,
        across_y: bool,
        what: String,
    ) {
        let name = statement.text.clone();
        if !self.claim(&name, statement.range) {
            return;
        }
        self.graph.distances.push(Distance {
            name: name.clone(),
            first,
            second,
            most: length,
            label: statement.text.clone(),
            across_y,
            ..Default::default()
        });
        self.distances.push(origin(&name, statement.range, what));
    }

    /// What stands for the join `via`, a labelled via of the front end's,
    /// in a distance up and down: its station, the node where its column
    /// meets its line (`parts`), a via, a junction where the column is on
    /// the line's own metal, or a row of cells' pin that the column stands
    /// on on its own metal, whose point the distance holds, the pin's within
    /// its terminal, from its row's offset; `None` where it has none. Two
    /// joins of one column on one line share one station, and a station
    /// where the column continues an upright rail pin is the pin at the
    /// rail's end (`rail_ends`), which `distances` refuses.
    fn join_item(&self, via: Id) -> Option<String> {
        let (nodes, _) = self.parts(via);
        nodes.into_iter().find(|name| {
            self.graph.nodes.iter().any(|n| match &n.kind {
                Some(node::Kind::Via(v)) => v.name == *name,
                Some(node::Kind::Junction(j)) => j.name == *name,
                Some(node::Kind::Pin(p)) => p.name == *name,
                _ => false,
            })
        })
    }

    /// What stands for `column` in a distance: its run's first piece, a
    /// vertical segment whose x is the column's, or where it has none, the
    /// first of its joins that is a via or a junction, or else a pin that it
    /// stands on, whose point the distance holds, within the pin's terminal
    /// as the column's is; `None` where it has none of them.
    fn distance_item(&self, column: Id) -> Option<String> {
        let made = self.columns_made.get(&column)?;
        if let Some((piece, _)) = made.pieces.first() {
            return Some(piece.clone());
        }
        let joined = made.chain.iter().find_map(|(node, _)| {
            self.graph
                .nodes
                .iter()
                .any(|n| match &n.kind {
                    Some(node::Kind::Via(v)) => v.name == *node,
                    Some(node::Kind::Junction(j)) => j.name == *node,
                    _ => false,
                })
                .then(|| node.clone())
        });
        joined.or_else(|| {
            made.chain
                .iter()
                .find(|(node, _)| self.is_pin(node))
                .map(|(node, _)| node.clone())
        })
    }

    /// Refuses each column written between two bands' ends that the rows
    /// place the other way, at the column's place, and each distinct pair of
    /// columns paired by a `mirror_y` whose bound band ends leave no x
    /// between them as placed.
    fn ends_as_placed(&mut self) {
        let variant = self.variant;
        // Of each column, the ends that `columns` writes before it and
        // after it, of the bands whose heights it reaches.
        let mut ends: BTreeMap<Id, (Vec<End>, Vec<End>)> = BTreeMap::new();
        for bound in &variant.bound {
            let Bound::End {
                column,
                band,
                against,
            } = bound
            else {
                continue;
            };
            let row = self.lines.band(*band);
            let name = variant.thing(row).label.clone().unwrap_or_default();
            let Some(rect) = self
                .placed
                .object(&name, Role::BOUND)
                .and_then(|o| o.rect.as_option())
            else {
                continue;
            };
            let (left, right) = ((*band, true, rect.x0), (*band, false, rect.x1));
            let entry = ends.entry(*column).or_default();
            match against {
                Against::Left => entry.1.extend([left, right]),
                Against::Within => {
                    entry.0.push(left);
                    entry.1.push(right);
                }
                Against::Right => entry.0.extend([left, right]),
            }
        }
        let end = |(band, left, _): &End| {
            format!(
                "{}'s {} end",
                variant.name(*band),
                if *left { "left" } else { "right" }
            )
        };
        for (&column, (before, after)) in &ends {
            let (Some(first), Some(second)) = (
                before.iter().max_by_key(|e| e.2),
                after.iter().min_by_key(|e| e.2),
            ) else {
                continue;
            };
            if first.2 < second.2 {
                continue;
            }
            let message = format!(
                "{} is written after {} and before {}, but the rows place {} at or right of {}, \
                 as their widths order them, so that no place lies between them",
                variant.name(column),
                end(first),
                end(second),
                end(first),
                end(second)
            );
            self.fail(variant.thing(column).range, message);
        }
    }

    /// Checks that the x-equality groups formed by all emitted `MIRROR_Y`
    /// correspondences and vertical segments have no contradiction with
    /// emitted `LEFT_TO_RIGHT` orders (including transitive chains across
    /// statements and orders on placed pins' layers) or with placed band ends
    /// (`Bound::End`, per emitted column run/node).
    pub(super) fn check_x_equalities(&mut self) {
        // 1. Collect all emitted graph items that have a single x coordinate:
        //    every node except LEFT/RIGHT boundaries (whose x the lowering
        //    skips across the edge) and every vertical UP/DOWN segment.
        let mut single_x: BTreeSet<String> = BTreeSet::new();
        let mut pin_source: BTreeMap<String, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    single_x.insert(v.name.clone());
                }
                Some(node::Kind::Junction(j)) => {
                    single_x.insert(j.name.clone());
                }
                Some(node::Kind::Pin(p)) => {
                    single_x.insert(p.name.clone());
                    pin_source.insert(p.name.clone(), p.source.clone());
                }
                Some(node::Kind::Boundary(b))
                    if matches!(
                        b.side.as_known(),
                        Some(BoundarySide::TOP | BoundarySide::BOTTOM)
                    ) =>
                {
                    single_x.insert(b.name.clone());
                }
                _ => {}
            }
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::UP | SegmentDir::DOWN)
            ) {
                single_x.insert(seg.name.clone());
            }
        }
        let mut parent: BTreeMap<String, String> = BTreeMap::new();
        for item in &single_x {
            parent.insert(item.clone(), item.clone());
        }
        let find = |parent: &mut BTreeMap<String, String>, start: &str| -> String {
            let mut cur = start.to_string();
            let mut trail = Vec::new();
            while let Some(p) = parent.get(&cur) {
                if *p == cur {
                    break;
                }
                trail.push(cur.clone());
                cur = p.clone();
            }
            for node in trail {
                parent.insert(node, cur.clone());
            }
            cur
        };
        let unite = |parent: &mut BTreeMap<String, String>, a: &str, b: &str| -> (String, bool) {
            let (ra, rb) = (find(parent, a), find(parent, b));
            if ra == rb {
                return (ra, false);
            }
            let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
            parent.insert(merged, root.clone());
            (root, true)
        };
        // Vertical segments, vertical continuations of one placed rail pin
        // (each anchored to its rail's centre x), and Via.at equate x within
        // one run, rail or station, while keeping different rails' classes
        // apart.
        let pin_continues: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Pin(p)) if p.continues => Some(p.name.clone()),
                _ => None,
            })
            .collect();
        let mut vertical_rail_pins: BTreeMap<String, String> = BTreeMap::new();
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::UP | SegmentDir::DOWN)
            ) {
                if single_x.contains(&seg.start) {
                    unite(&mut parent, &seg.name, &seg.start);
                }
                if single_x.contains(&seg.end) {
                    unite(&mut parent, &seg.name, &seg.end);
                }
                for endpoint in [&seg.start, &seg.end] {
                    let is_cont = (seg.continues && endpoint == &seg.start)
                        || pin_continues.contains(endpoint);
                    if is_cont
                        && single_x.contains(endpoint)
                        && let Some(source) = pin_source.get(endpoint)
                    {
                        match vertical_rail_pins.entry(source.clone()) {
                            std::collections::btree_map::Entry::Occupied(e) => {
                                unite(&mut parent, e.get(), endpoint);
                            }
                            std::collections::btree_map::Entry::Vacant(e) => {
                                e.insert(endpoint.clone());
                            }
                        }
                    }
                }
            }
        }
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(at) = &v.at
                && single_x.contains(at)
            {
                unite(&mut parent, &v.name, at);
            }
        }
        // Emitted MIRROR_Y correspondences equate x across pairs.
        let corr_spans: BTreeMap<&str, Span> = self
            .correspondences
            .iter()
            .map(|o| {
                (
                    o.name.as_str(),
                    Span {
                        start: o.start,
                        end: o.end,
                    },
                )
            })
            .collect();
        let mut eq_spans: BTreeMap<String, Span> = BTreeMap::new();
        let mut any_mirror_y_eq = false;
        for c in &self.graph.correspondences {
            if c.transform.as_known() != Some(Transform::MIRROR_Y) {
                continue;
            }
            let span = corr_spans.get(c.name.as_str()).copied().unwrap_or_default();
            for pair in &c.pairs {
                if pair.first == pair.second
                    || !single_x.contains(&pair.first)
                    || !single_x.contains(&pair.second)
                {
                    continue;
                }
                let ra = find(&mut parent, &pair.first);
                let rb = find(&mut parent, &pair.second);
                let prev_a = eq_spans.remove(&ra);
                let prev_b = eq_spans.remove(&rb);
                let (root, merged) = unite(&mut parent, &pair.first, &pair.second);
                if merged || prev_a.is_some() || prev_b.is_some() {
                    any_mirror_y_eq = true;
                    let best = [prev_a, prev_b, Some(span)]
                        .into_iter()
                        .flatten()
                        .max_by_key(|s| (s.start, s.end))
                        .unwrap_or(span);
                    eq_spans.insert(root, best);
                }
            }
        }
        if !any_mirror_y_eq {
            return;
        }
        // Re-key eq_spans to final union-find roots.
        let mut final_eq_spans: BTreeMap<String, Span> = BTreeMap::new();
        for (k, span) in eq_spans {
            let root = find(&mut parent, &k);
            final_eq_spans
                .entry(root)
                .and_modify(|cur| {
                    if (span.start, span.end) > (cur.start, cur.end) {
                        *cur = span;
                    }
                })
                .or_insert(span);
        }
        // Map each emitted column item to its column Id for human-readable names.
        let mut col_of_item: BTreeMap<String, Id> = BTreeMap::new();
        for (&col, made) in &self.columns_made {
            for (node, _) in &made.chain {
                col_of_item.insert(node.clone(), col);
            }
            for (piece, _) in &made.pieces {
                col_of_item.insert(piece.clone(), col);
            }
        }
        // 2. Collect strict LEFT_TO_RIGHT edges between single-x classes.
        #[derive(Clone)]
        struct StrictEdge {
            to: String,
            from_item: String,
            to_item: String,
            label: String,
        }
        let mut adj: BTreeMap<String, Vec<StrictEdge>> = BTreeMap::new();
        for order in &self.graph.orders {
            if order.direction.as_known() != Some(Direction::LEFT_TO_RIGHT)
                || order.items.len() != 2
            {
                continue;
            }
            let (u, v) = (&order.items[0], &order.items[1]);
            if !single_x.contains(u) || !single_x.contains(v) {
                continue;
            }
            let ru = find(&mut parent, u);
            let rv = find(&mut parent, v);
            let label = if order.label.is_empty() {
                order.name.clone()
            } else {
                order.label.clone()
            };
            adj.entry(ru).or_default().push(StrictEdge {
                to: rv,
                from_item: u.clone(),
                to_item: v.clone(),
                label,
            });
        }
        let item_name = |item: &str| -> String {
            col_of_item
                .get(item)
                .map(|&id| self.variant.name(id))
                .unwrap_or_else(|| format!("`{item}`"))
        };
        let mut failures: Vec<(Span, String)> = Vec::new();
        // 3. Detect strict-order cycles involving a MIRROR_Y-equated class.
        let mut reported_cycles: BTreeSet<String> = BTreeSet::new();
        for (root, &root_span) in &final_eq_spans {
            if reported_cycles.contains(root) {
                continue;
            }
            let mut prev: BTreeMap<String, (String, StrictEdge)> = BTreeMap::new();
            let mut queue: VecDeque<String> = VecDeque::new();
            let mut cycle_end: Option<(String, StrictEdge)> = None;
            for edge in adj.get(root).into_iter().flatten() {
                if edge.to == *root {
                    cycle_end = Some((root.clone(), edge.clone()));
                    break;
                }
                if !prev.contains_key(&edge.to) {
                    prev.insert(edge.to.clone(), (root.clone(), edge.clone()));
                    queue.push_back(edge.to.clone());
                }
            }
            while cycle_end.is_none()
                && let Some(curr) = queue.pop_front()
            {
                for edge in adj.get(&curr).into_iter().flatten() {
                    if edge.to == *root {
                        cycle_end = Some((curr.clone(), edge.clone()));
                        break;
                    }
                    if !prev.contains_key(&edge.to) {
                        prev.insert(edge.to.clone(), (curr.clone(), edge.clone()));
                        queue.push_back(edge.to.clone());
                    }
                }
            }
            let Some((last, last_edge)) = cycle_end else {
                continue;
            };
            let mut cycle_classes = vec![root.clone()];
            let mut cycle_edges = vec![last_edge];
            let mut cur = last;
            while cur != *root {
                cycle_classes.push(cur.clone());
                let (p, edge) = prev.get(&cur).expect("BFS parent").clone();
                cycle_edges.push(edge);
                cur = p;
            }
            let mut span = root_span;
            for c in &cycle_classes {
                if let Some(&s) = final_eq_spans.get(c) {
                    reported_cycles.insert(c.clone());
                    if (s.start, s.end) > (span.start, span.end) {
                        span = s;
                    }
                }
            }
            let edge = &cycle_edges[0];
            let message = format!(
                "{} and {} are held at equal x by `mirror_y`, which conflicts with the \
                 left-to-right order `{}` placing {} left of {}",
                item_name(&edge.from_item),
                item_name(&edge.to_item),
                edge.label,
                item_name(&edge.from_item),
                item_name(&edge.to_item),
            );
            failures.push((span, message));
        }
        // 4. Placed band-end bounds per emitted column run/node (Bound::End),
        //    checked within each MIRROR_Y-equated class and along strict edges.
        type BoundEnd = (Id, Id, bool, i64);
        let mut class_before: BTreeMap<String, Vec<BoundEnd>> = BTreeMap::new();
        let mut class_after: BTreeMap<String, Vec<BoundEnd>> = BTreeMap::new();
        for bound in &self.variant.bound {
            let Bound::End {
                column,
                band,
                against,
            } = bound
            else {
                continue;
            };
            let row = self.lines.band(*band);
            let name = self.variant.thing(row).label.clone().unwrap_or_default();
            let Some(rect) = self
                .placed
                .object(&name, Role::BOUND)
                .and_then(|o| o.rect.as_option())
            else {
                continue;
            };
            let (left, right) = (
                (*column, *band, true, rect.x0),
                (*column, *band, false, rect.x1),
            );
            for item in self.end_items(*column, *band) {
                if !single_x.contains(&item.name) {
                    continue;
                }
                let cls = find(&mut parent, &item.name);
                match against {
                    Against::Left => class_after.entry(cls).or_default().extend([left, right]),
                    Against::Within => {
                        class_before.entry(cls.clone()).or_default().push(left);
                        class_after.entry(cls).or_default().push(right);
                    }
                    Against::Right => class_before.entry(cls).or_default().extend([left, right]),
                }
            }
        }
        let end_words = |(_, band, left, _): &BoundEnd| {
            format!(
                "{}'s {} end",
                self.variant.name(*band),
                if *left { "left" } else { "right" }
            )
        };
        let mut reported_ends: BTreeSet<(Id, Id)> = BTreeSet::new();
        for (c1, befores) in &class_before {
            let Some(first) = befores.iter().max_by_key(|e| e.3) else {
                continue;
            };
            // BFS from c1 along 0 or more strict edges, tracking whether any
            // MIRROR_Y-equated class is traversed.
            let mut visited: BTreeMap<String, Option<Span>> = BTreeMap::new();
            let mut queue: VecDeque<String> = VecDeque::new();
            visited.insert(c1.clone(), final_eq_spans.get(c1).copied());
            queue.push_back(c1.clone());
            while let Some(curr) = queue.pop_front() {
                let cur_span = visited[&curr];
                for edge in adj.get(&curr).into_iter().flatten() {
                    let next_span = [cur_span, final_eq_spans.get(&edge.to).copied()]
                        .into_iter()
                        .flatten()
                        .max_by_key(|s| (s.start, s.end));
                    let better = match visited.get(&edge.to) {
                        None => true,
                        Some(None) => next_span.is_some(),
                        Some(Some(_)) => false,
                    };
                    if better {
                        visited.insert(edge.to.clone(), next_span);
                        queue.push_back(edge.to.clone());
                    }
                }
            }
            for (c2, eq_span) in visited {
                let Some(span) = eq_span else {
                    continue;
                };
                let Some(second) = class_after
                    .get(&c2)
                    .and_then(|afters| afters.iter().min_by_key(|e| e.3))
                else {
                    continue;
                };
                if first.3 < second.3 {
                    continue;
                }
                // Skip single-column failures already reported by ends_as_placed.
                if first.0 == second.0 && *c1 == c2 {
                    continue;
                }
                let pair_key = (first.0.min(second.0), first.0.max(second.0));
                if !reported_ends.insert(pair_key) {
                    continue;
                }
                let (after_col, before_col) = (first.0, second.0);
                let message = if *c1 == c2 {
                    format!(
                        "{} and {} are held at one x by `mirror_y`, but {} is written after {} \
                         and {} before {}, and the rows place {} at or right of {}, so that no \
                         place lies between them",
                        self.variant.name(after_col),
                        self.variant.name(before_col),
                        self.variant.name(after_col),
                        end_words(first),
                        self.variant.name(before_col),
                        end_words(second),
                        end_words(first),
                        end_words(second),
                    )
                } else {
                    format!(
                        "{} (written after {}) is forced at or left of {} (written before {}) by \
                         `mirror_y` and the left-to-right order, but the rows place {} at or \
                         right of {}, so that no place lies between them",
                        self.variant.name(after_col),
                        end_words(first),
                        self.variant.name(before_col),
                        end_words(second),
                        end_words(first),
                        end_words(second),
                    )
                };
                failures.push((span, message));
            }
        }
        for (span, message) in failures {
            self.fail(span, message);
        }
    }
}

/// The within named `name` that holds a column's `item`, its run's piece
/// or, where it has none, its join at a band, a via or a junction, within
/// `object`, the band's row's: the one place that says how a column is held.
/// It holds the item's points (`points`), a segment's two ends, its axis, or
/// a node's point, as the format places the column's centre line within the
/// band's width, its wire free to stand past an end by up to half its width
/// (stick_format.md, "Row ends").
fn column_within(name: &str, item: String, object: String, label: String) -> Within {
    Within {
        name: name.to_string(),
        item,
        object,
        end: EnumValue::from(within::End::NEITHER),
        points: true,
        label,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
