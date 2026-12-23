// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An open choice, the orders that a picture leaves open: the orders that
//! the layout states (`stated_orders`), which the passes' preamble reads,
//! and those of them that a pass holds at their stated side
//! (`held_orders`), which the assembly reads; the candidates in the
//! discovery problem (`order_candidates`), the options that the completion
//! takes by the rule that the request names (`order_options`, `offered`),
//! and their rows and terms in the solve (`opened_orders`, `open_orders`,
//! `order_terms`), with the stated orders held among them (`held_open`,
//! `held_as_drawn`, `state_held`), as decisions/routing.md, "Every
//! layout completes its orders in the lowering's solve, ...",
//! and "A completed order holds the shapes that the proof lacked an order
//! for: ...", hold them. A row is exact until the Constraints take it
//! (`WideRow`), refused there past the 64 bits in which the solve holds a
//! row, as every row of the solve is (the crate `constraints`' `row`).
//! Orders compare as orders.py's records do, by each field but the label
//! (`same_order`).

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use constraints::{Constraints, row};
use exact::{Ordered, floor_div, floor_div_wide};
use geometry::Rect;
use graph_order::{Holders, Key, Places, UNHELD};
use graph_rows::{OrderBound, OrderSpaces, Pair, order_differences, order_differences_with, pair};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, Segment, SpatialOrder};
use lowered_rows::Object;
use metric::{Conflict, Row, Solver};
use num_bigint::BigInt;
use placing::{Expr, Footprint, PieceWidths, Wide, at};
use proofs::{facing, one_conductor, proven};
use request::{Request, Rule};
use results::{Candidates, Clusters, Ruled, RuledOut, RuledOutPair, Way};
use routing_ir::{axis, edges, horizontal, labelled, same_order};
use shapes::Shape;
use spacings::Asked;
use statements::{Relation, Stated};
use tech::Tech;

/// An order that the layout states (`order`) as the graph holds it, the
/// inverse of `ordered`: left to right, or else bottom to top, its two
/// objects in that order, on the statement's layers.
pub fn spatial(s: &statements::Ordered) -> SpatialOrder {
    let across = matches!(s.relation, Relation::LeftOf | Relation::RightOf);
    let forward = matches!(s.relation, Relation::LeftOf | Relation::Below);
    let items = if forward {
        vec![s.first.clone(), s.second.clone()]
    } else {
        vec![s.second.clone(), s.first.clone()]
    };
    SpatialOrder {
        direction: EnumValue::from(if across {
            Direction::LEFT_TO_RIGHT
        } else {
            Direction::BOTTOM_TO_TOP
        }),
        items,
        layers: s.layers.clone(),
        ..Default::default()
    }
}

/// `graph` with the orders that the layout states (`order`) between two of
/// its objects, or its native objects, among its orders, after its own;
/// and those statements, which `Layout.finish` refuses where no lowering
/// held them (`stated_orders`).
pub fn stated_orders(
    request: &Request,
    graph: &Graph,
    objects: &Ordered<String, Object>,
) -> (Graph, Vec<statements::Ordered>) {
    let mut names: HashSet<&str> = HashSet::new();
    for n in &graph.nodes {
        names.insert(node_name(n));
    }
    names.extend(graph.segments.iter().map(|s| s.name.as_str()));
    names.extend(objects.iter().map(|(n, _)| n.as_str()));
    let used: Vec<statements::Ordered> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Ordered(o)
                if names.contains(o.first.as_str()) && names.contains(o.second.as_str()) =>
            {
                Some(o.clone())
            }
            _ => None,
        })
        .collect();
    let mut stated = graph.clone();
    stated.orders.extend(used.iter().map(spatial));
    (stated, used)
}

/// The orders of `graph` that the layout states (`order`), which a
/// picture's open orders hold at their stated side (`held_orders`): where
/// the lowering completes the orders (`completing`), all of them; where it
/// draws the orders that a pass completed, those that a completed order
/// holds, its side and its layers alike, as the pass held them. Each in the
/// graph's order, an order matched to a statement's as orders.py's
/// `SpatialOrder` compares them, by each field but the label.
pub fn held_orders(request: &Request, graph: &Graph, completing: bool) -> Vec<SpatialOrder> {
    let stated: Vec<SpatialOrder> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Ordered(o) => Some(spatial(o)),
            _ => None,
        })
        .collect();
    let found = graph
        .orders
        .iter()
        .filter(|o| stated.iter().any(|s| same_order(s, o)))
        .cloned();
    if completing {
        return found.collect();
    }
    let completed: Vec<Side> = graph.orders.iter().filter(|o| o.own).map(side).collect();
    found.filter(|o| completed.contains(&side(o))).collect()
}

/// An order's pair, axis and side, however its direction is spelt, and the
/// layers that it keeps the two apart on, none every layer.
type Side = (
    BTreeSet<String>,
    &'static str,
    Vec<(String, String)>,
    BTreeSet<String>,
    bool,
);

/// `order`'s pair, axis, side and layers, the pair and the layers each a
/// set, which compares whatever its members' order.
fn side(order: &SpatialOrder) -> Side {
    (
        order.items.iter().cloned().collect(),
        axis(order),
        edges(order),
        order.layers.iter().cloned().collect(),
        order.meets,
    )
}

/// Whether `a` and `b` keep the same pair apart on the same side of each
/// other and on the same layers, however their directions are spelt
/// (`same_side`): as a pass holds a stated order among the completion's
/// relations (`held_open`), and as a drawing reports a stated order that
/// it took (`passes::orders_taken`).
pub fn same_side(a: &SpatialOrder, b: &SpatialOrder) -> bool {
    side(a) == side(b)
}

/// A node's name; "" where its kind is unset, which the request's decoding
/// refuses.
fn node_name(node: &graph_rust_proto::ledare::routing::Node) -> &str {
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => "",
    }
}

/// A row of the solve as the open orders make it, exact, its terms and
/// bounds in i128, until the Constraints take it (`transient`), refused
/// as it is made a row of theirs (`kept`) past the 64 bits in which the
/// solve holds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WideRow {
    pub terms: Vec<(String, i128)>,
    pub lower: i128,
    pub upper: Option<i128>,
    pub reason: String,
    pub names: Vec<String>,
}

impl WideRow {
    fn new(
        terms: Vec<(String, i128)>,
        lower: i128,
        upper: Option<i128>,
        reason: &str,
        names: &[String],
    ) -> WideRow {
        WideRow {
            terms,
            lower,
            upper,
            reason: reason.into(),
            names: names.to_vec(),
        }
    }

    /// The row of the solve, refused past 64 bits (`constraints::row`).
    pub fn kept(&self) -> Result<Row, metric::Error> {
        row(
            self.terms.clone(),
            self.lower,
            self.upper,
            &self.reason,
            &self.names,
            "",
            "",
        )
    }
}

/// What `open_orders` completes (`Completed`): the orders opened, each pair
/// that none of its relations is left of, with its relations (`ruled`), and
/// the rows of the pair that the proof asks for, if any (`explained`).
#[derive(Debug)]
struct Completed {
    opened: Opened,
    ruled: Vec<Vec<SpatialOrder>>,
    explained: Option<Vec<Ruled>>,
}

/// The orders that a picture leaves open, as the solve takes them
/// (`Opened`): `stated`, each a pair's one relation, or the one of several
/// that holds wherever the coordinates stand; `choices`, each pair's
/// relations by their binaries, in the order that the completion's rule
/// gives them, which the tie takes first; the rows that hold each relation
/// where its binary is 1; and each order that the layout states, with the
/// order by which the solve holds it (`held_open`), None where the pass
/// leaves its pair open.
#[derive(Clone, Debug, Default)]
pub struct Opened {
    pub stated: Vec<SpatialOrder>,
    pub choices: Vec<Vec<(String, SpatialOrder)>>,
    /// For each choice in `choices`, in matching order, the non-room
    /// [`OrderBound`]s of each of its options as built in the discovery
    /// problem (before `held_open` bars any stated option).
    pub choice_bounds: Vec<Vec<Vec<OrderBound>>>,
    pub rows: Vec<WideRow>,
    pub held: Vec<(SpatialOrder, Option<SpatialOrder>)>,
}

impl Opened {
    /// Every choice's binaries, in their order (`binaries`).
    pub fn binaries(&self) -> Vec<String> {
        self.choices
            .iter()
            .flat_map(|options| options.iter().map(|(z, _)| z.clone()))
            .collect()
    }

    /// The stated orders, and of each choice the relation whose binary
    /// `decided` sets, else its first (`chosen`).
    pub fn chosen(&self, decided: &HashMap<String, i128>) -> Vec<SpatialOrder> {
        let mut found = self.stated.clone();
        for options in &self.choices {
            let taken = options
                .iter()
                .find(|(z, _)| decided.get(z).copied().unwrap_or(0) > 0)
                .unwrap_or(&options[0]);
            found.push(taken.1.clone());
        }
        found
    }
}

/// Why the open orders couldn't be stated: a refusal of the request (a
/// LayoutError) in its words; geometry that the solve leaves undetermined;
/// the Constraints' failure, with the orders that the room of frames side
/// by side counts where the completion raised a ConstraintError
/// (`error.orders`), else none; or the rules'.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Constraint(metric::Error, Vec<SpatialOrder>),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error => Error::Constraint(error, Vec::new()),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<graph_rows::Error> for Error {
    fn from(error: graph_rows::Error) -> Error {
        match error {
            graph_rows::Error::Layout(text) => Error::Layout(text),
            graph_rows::Error::Geometry(text) => Error::Geometry(text),
            graph_rows::Error::Constraint(error) => Error::from(error),
            graph_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

/// An order of `items` along `direction`, named `name`.
fn order_of(direction: Direction, items: [&str; 2], name: String) -> SpatialOrder {
    SpatialOrder {
        direction: EnumValue::from(direction),
        items: items.iter().map(|i| i.to_string()).collect(),
        name,
        ..Default::default()
    }
}

/// The name of a completed order of `items` along `direction`, as the
/// layout reports it: `completed: a below b`, `completed: a left of b`.
fn completed(direction: Direction, items: &[String]) -> String {
    let word = if direction == Direction::LEFT_TO_RIGHT {
        "left of"
    } else {
        "below"
    };
    format!("completed: {} {word} {}", items[0], items[1])
}

/// The IR's rule: every relation that keeps `first` and `second` apart,
/// by line before left to right; by line `first`, the earlier in the
/// graph's order, above `second` first, left to right `first` left of
/// `second` first.
fn every_relation(first: &str, second: &str) -> Vec<SpatialOrder> {
    let mut found = Vec::new();
    for (direction, senses) in [
        (Direction::BOTTOM_TO_TOP, [[second, first], [first, second]]),
        (Direction::LEFT_TO_RIGHT, [[first, second], [second, first]]),
    ] {
        for items in senses {
            let named: Vec<String> = items.iter().map(|i| i.to_string()).collect();
            found.push(order_of(direction, items, completed(direction, &named)));
        }
    }
    found
}

/// The relations by which `first` and `second` meet on `layer`
/// (`SpatialOrder.meets`), along y before along x, as [`every_relation`]
/// takes by line first.
fn meetings(first: &str, second: &str, layer: &str) -> [SpatialOrder; 2] {
    [
        (Direction::BOTTOM_TO_TOP, "y"),
        (Direction::LEFT_TO_RIGHT, "x"),
    ]
    .map(|(direction, along)| SpatialOrder {
        layers: vec![layer.to_string()],
        meets: true,
        ..order_of(
            direction,
            [first, second],
            format!("completed: {first} meets {second} along {along}"),
        )
    })
}

/// The relations that the completion's `rule` offers between `first` and
/// `second`, the earlier in the graph's order first, in the order in which
/// a choice's tie takes them: the IR's, or the IR's reversed
/// (`Rule::Reversed`), under which framework_tests's soundness test
/// lowers (decisions/routing.md, "The separation proof holds
/// whatever the solve prefers: ...").
pub fn offered(rule: Rule, first: &str, second: &str) -> Vec<SpatialOrder> {
    let mut found = every_relation(first, second);
    if rule == Rule::Reversed {
        found.reverse();
    }
    found
}

/// `order`, of two objects, as `order` states it (`ordered`). Panics on an
/// order of other than two items, or of no direction that it knows, a
/// bug: completion constructs pairs, and the draw pass refuses a supplied
/// chosen order of another size before converting it to a statement. No
/// statement says that two items meet, which its callers leave out.
pub fn ordered(order: &SpatialOrder) -> statements::Ordered {
    let [first, second] = &order.items[..] else {
        panic!("a completed order must have exactly two items");
    };
    let relation = match order.direction.as_known() {
        Some(Direction::LEFT_TO_RIGHT) => Relation::LeftOf,
        Some(Direction::BOTTOM_TO_TOP) => Relation::Below,
        Some(Direction::TOP_TO_BOTTOM) => Relation::Above,
        _ => panic!("an order's direction"),
    };
    statements::Ordered {
        first: first.clone(),
        second: second.clone(),
        relation,
        layers: order.layers.clone(),
    }
}

/// The set of an order's items, which compares whatever their order.
fn items_of(order: &SpatialOrder) -> BTreeSet<String> {
    order.items.iter().cloned().collect()
}

/// `opened` with the orders that the layout states (`held`) held at their
/// stated side: a choice's other relations barred from the solve, and the
/// others stated after them all (`holding_orders`), in a pass that chooses
/// (`choose`) those whose every relation the differences rule out among
/// them; with, of each, the order by which the solve holds it.
fn held_open<S: Solver + Clone>(
    mut opened: Opened,
    held: &[SpatialOrder],
    forced: &[SpatialOrder],
    pairs: &[Vec<SpatialOrder>],
    choose: bool,
    constraints: &mut Constraints<S>,
    spaces: &OrderSpaces,
) -> Result<Opened, Error> {
    let (rows, late, holding) = holding_orders(&opened, held, forced, pairs, choose);
    state_held(&late, constraints, spaces)?;
    opened.stated.extend(late);
    opened.rows.extend(rows);
    opened.held = held.iter().cloned().zip(holding).collect();
    Ok(opened)
}

/// Of each order that the layout states, with the order by which a
/// completing pass's solve holds it (`Opened.held`), the order by which the
/// draw pass holds it (`held_as_drawn`): the completion's relation where it
/// is the same order, its pair, side and layers alike, else the stated
/// order on its own.
pub fn held_as_drawn(held: &[(SpatialOrder, Option<SpatialOrder>)]) -> Vec<SpatialOrder> {
    held.iter()
        .map(|(order, found)| match found {
            Some(found) if side(found) == side(order) => found.clone(),
            _ => order.clone(),
        })
        .collect()
}

/// `orders` stated in `constraints`, each named by its label or its name
/// (`labelled`), as the completion states the orders that the layout
/// states on their own, and as the room's single-cut pass states the
/// orders by which its pass held them (`state_held`).
pub fn state_held<S: Solver + Clone>(
    orders: &[SpatialOrder],
    constraints: &mut Constraints<S>,
    spaces: &OrderSpaces,
) -> Result<(), Error> {
    for order in orders {
        for d in order_differences(spaces, order, &labelled(order, 0))? {
            constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
        }
    }
    Ok(())
}

/// How the orders that the layout states (`held`) are held among the open
/// orders (`opened`, of the candidates `forced` and `pairs`): the rows
/// that bar the other relations of a pair's choice where one of them is
/// the stated order, its side and its layers alike; the stated orders that
/// stand on their own, after them all; and the order by which the solve
/// holds each, None where the pair is left open. A candidate's pair that
/// the open orders neither state nor choose, in a pass that chooses
/// (`choose`), is one whose every relation the differences rule out
/// (`open_orders`), each keeping the two apart on every layer that they
/// share: its statement stands on its own, on its own layers, as the draw
/// pass holds it, so that the solve holds it where it can hold, as on
/// fewer layers it may, and the pass fails on it, naming it among the
/// constraints that can't all hold, only where it can't; a pass that
/// decides nothing holds it by nothing, as every statement whose pair it
/// leaves open.
#[allow(clippy::type_complexity)]
fn holding_orders(
    opened: &Opened,
    held: &[SpatialOrder],
    forced: &[SpatialOrder],
    pairs: &[Vec<SpatialOrder>],
    choose: bool,
) -> (Vec<WideRow>, Vec<SpatialOrder>, Vec<Option<SpatialOrder>>) {
    let mut found: HashSet<BTreeSet<String>> = forced.iter().map(items_of).collect();
    found.extend(pairs.iter().flatten().map(items_of));
    let mut stated: Ordered<BTreeSet<String>, SpatialOrder> = Ordered::new();
    // Index stated orders by their ordered item slice (`same_order` compares
    // `items` directly) so each candidate option only inspects stated orders
    // for its own item pair instead of scanning all of `opened.stated`.
    let mut stated_by_items: HashMap<&[String], Vec<&SpatialOrder>> =
        HashMap::with_capacity(opened.stated.len());
    for o in &opened.stated {
        stated.insert(items_of(o), o.clone());
        stated_by_items
            .entry(o.items.as_slice())
            .or_default()
            .push(o);
    }
    for options in pairs {
        let Some(taken) = options.iter().find(|o| {
            stated_by_items
                .get(o.items.as_slice())
                .is_some_and(|ss| ss.iter().any(|s| same_order(s, o)))
        }) else {
            continue;
        };
        for o in options {
            stated.setdefault(items_of(o), || taken.clone());
        }
    }
    let mut choices: Ordered<BTreeSet<String>, &Vec<(String, SpatialOrder)>> = Ordered::new();
    for c in &opened.choices {
        for (_, o) in c {
            choices.insert(items_of(o), c);
        }
    }
    let (mut rows, mut late, mut holding) = (Vec::new(), Vec::new(), Vec::new());
    for own in held {
        let pair = items_of(own);
        let options: &[(String, SpatialOrder)] =
            choices.get(&pair).map(|c| c.as_slice()).unwrap_or(&[]);
        let barred: Vec<&String> = options
            .iter()
            .filter(|(_, o)| side(o) != side(own))
            .map(|(z, _)| z)
            .collect();
        if barred.len() < options.len() {
            let why = format!(
                "{}: stated {}",
                labelled(own, 0),
                ordered(own).relation.word()
            );
            rows.extend(
                barred
                    .iter()
                    .map(|z| WideRow::new(vec![((*z).clone(), 1)], 0, Some(0), &why, &own.items)),
            );
            let kept = options
                .iter()
                .find(|(_, o)| side(o) == side(own))
                .expect("a relation that the barred leave");
            holding.push(Some(kept.1.clone()));
        } else if !options.is_empty()
            || !found.contains(&pair)
            || stated.get(&pair).is_some_and(|s| side(s) != side(own))
            || (choose && stated.get(&pair).is_none())
        {
            late.push(own.clone());
            holding.push(Some(own.clone()));
        } else {
            holding.push(stated.get(&pair).cloned());
        }
    }
    (rows, late, holding)
}

/// Of each object that `image` maps, its image, a straight run of several
/// segments by its first (`run_of`, each run's segments `members`): an
/// object outside the runs onto one outside them, and a run onto the run
/// whose segments are the images of its own, each segment of either the
/// image of one of the other's.
fn run_images(
    image: &Ordered<String, String>,
    run_of: &Ordered<String, String>,
    members: &Ordered<String, Vec<String>>,
) -> Ordered<String, String> {
    let mut imaged: Ordered<String, String> = Ordered::new();
    for (n, m) in image.iter() {
        if !run_of.contains_key(n) && !run_of.contains_key(m) {
            imaged.insert(n.clone(), m.clone());
        }
    }
    let onto = |names: &[String]| -> Option<String> {
        let mapped: Option<BTreeSet<&String>> = names.iter().map(|n| image.get(n)).collect();
        let mapped = mapped?;
        let others: BTreeSet<Option<&String>> = mapped.iter().map(|m| run_of.get(*m)).collect();
        if others.len() != 1 {
            return None;
        }
        let other = (*others.iter().next().expect("one"))?;
        let own: BTreeSet<&String> = members
            .get(other)
            .expect("a run's segments")
            .iter()
            .collect();
        if mapped != own {
            return None;
        }
        Some(other.clone())
    };
    for (first, names) in members.iter() {
        if let Some(other) = onto(names)
            && onto(members.get(&other).expect("a run's segments")).as_ref() == Some(first)
        {
            imaged.insert(first.clone(), other);
        }
    }
    imaged
}

/// Whether a correspondence's transform turns an order along `direction`
/// about, as `imaged` reads it: a mirror about x reverses an order left to
/// right, one about y an order by line, a half turn both.
fn flips(direction: Direction, transform: Transform) -> bool {
    match direction {
        Direction::LEFT_TO_RIGHT => matches!(transform, Transform::MIRROR_X | Transform::HALF_TURN),
        _ => matches!(transform, Transform::MIRROR_Y | Transform::HALF_TURN),
    }
}

/// Each of `own`'s options' binaries with its image's of `other`, the
/// choice of the pair's image under a correspondence (`image`, by
/// `transform`): of the same direction, and where `other` offers both
/// senses of it, the one that the transform turns the option into; None
/// where the two don't offer alike.
fn imaged(
    own: &[(String, SpatialOrder)],
    other: &[(String, SpatialOrder)],
    image: &Ordered<String, String>,
    transform: Transform,
) -> Option<Vec<(String, String)>> {
    if own.len() != other.len() {
        return None;
    }
    let mut pairs = Vec::new();
    for (z, o) in own {
        let mut alike: Vec<&(String, SpatialOrder)> = other
            .iter()
            .filter(|(_, u)| u.direction == o.direction && u.meets == o.meets)
            .collect();
        if alike.len() > 1 {
            // `own` and `other` are completion candidates, constructed
            // as two-item relations by `every_relation`.
            let [first, second] = &o.items[..] else {
                panic!("a completed order must have exactly two items");
            };
            let (first, second) = (
                image.get(first).expect("an item's image"),
                image.get(second).expect("an item's image"),
            );
            let direction = o.direction.as_known().expect("an order's direction");
            let sense = if flips(direction, transform) {
                [second, first]
            } else {
                [first, second]
            };
            alike.retain(|(_, u)| {
                u.items.len() == 2 && u.items[0] == *sense[0] && u.items[1] == *sense[1]
            });
        }
        let [(w, _)] = alike[..] else {
            return None;
        };
        pairs.push((z.clone(), w.clone()));
    }
    Some(pairs)
}

/// The objective's terms of `opened`'s choices, which prefer no relation:
/// the graph's order, each choice's first option first, each choice by its
/// two items' places, a choice and its images under the graph's
/// correspondences once, its images' binaries held to its own relation by
/// relation. A straight run of several segments (`runs`, the
/// graph's) is one object here, by its first segment; its image is a run
/// only where the correspondence maps the whole run onto a whole run. The
/// rows that hold the images alike, and the ties.
fn order_terms(
    opened: &Opened,
    graph: &Graph,
    places: &Places,
    runs: &[Vec<Segment>],
) -> (Vec<WideRow>, Vec<String>) {
    let mut by_ends: Ordered<BTreeSet<String>, String> = Ordered::new();
    for s in &graph.segments {
        by_ends.insert(
            BTreeSet::from([s.start.clone(), s.end.clone()]),
            s.name.clone(),
        );
    }
    // Each segment of a run of several, by the run's first.
    let mut run_of: Ordered<String, String> = Ordered::new();
    for run in runs.iter().filter(|r| r.len() > 1) {
        for s in run {
            run_of.insert(s.name.clone(), run[0].name.clone());
        }
    }
    let mut members: Ordered<String, Vec<String>> = Ordered::new();
    for (name, first) in run_of.iter() {
        members
            .setdefault(first.clone(), Vec::new)
            .push(name.clone());
    }
    let mut images: Vec<(Ordered<String, String>, Transform)> = Vec::new();
    for c in &graph.correspondences {
        let mut image: Ordered<String, String> = Ordered::new();
        for p in &c.pairs {
            image.insert(p.first.clone(), p.second.clone());
        }
        for p in &c.pairs {
            image.insert(p.second.clone(), p.first.clone());
        }
        for s in &graph.segments {
            if let (Some(a), Some(b)) = (image.get(&s.start), image.get(&s.end)) {
                let ends = BTreeSet::from([a.clone(), b.clone()]);
                if let Some(found) = by_ends.get(&ends) {
                    let found = found.clone();
                    image.insert(s.name.clone(), found);
                }
            }
        }
        let transform = c
            .transform
            .as_known()
            .expect("a correspondence's transform");
        images.push((run_images(&image, &run_of, &members), transform));
    }
    let key = |options: &Vec<(String, SpatialOrder)>| -> Vec<Key> {
        let mut found: Vec<Key> = options[0].1.items.iter().map(|i| places.of(i)).collect();
        found.sort();
        found
    };
    let objects = |order: &SpatialOrder| -> Vec<String> {
        order
            .items
            .iter()
            .map(|i| run_of.get(i).cloned().unwrap_or_else(|| i.clone()))
            .collect()
    };
    let mut choices: Vec<&Vec<(String, SpatialOrder)>> = opened.choices.iter().collect();
    choices.sort_by_cached_key(|options| key(options));
    let mut at: Ordered<BTreeSet<String>, usize> = Ordered::new();
    for (k, options) in choices.iter().enumerate() {
        at.insert(objects(&options[0].1).into_iter().collect(), k);
    }
    let mut parent: Vec<usize> = (0..choices.len()).collect();
    let find = |parent: &mut Vec<usize>, mut k: usize| -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    };
    let with_objects = |options: &[(String, SpatialOrder)]| -> Vec<(String, SpatialOrder)> {
        options
            .iter()
            .map(|(z, o)| {
                (
                    z.clone(),
                    SpatialOrder {
                        items: objects(o),
                        ..o.clone()
                    },
                )
            })
            .collect()
    };
    let mut rows = Vec::new();
    for (k, options) in choices.iter().enumerate() {
        for (image, transform) in &images {
            let items = &options[0].1.items;
            let pair = objects(&options[0].1);
            if !pair.iter().all(|i| image.contains_key(i)) {
                continue;
            }
            let mapped: BTreeSet<String> = pair
                .iter()
                .map(|i| image.get(i).expect("an item's image").clone())
                .collect();
            let Some(&other) = at.get(&mapped) else {
                continue;
            };
            let pairs = imaged(
                &with_objects(options),
                &with_objects(choices[other]),
                image,
                *transform,
            );
            let (a, b) = (find(&mut parent, k), find(&mut parent, other));
            let Some(pairs) = pairs else {
                continue;
            };
            if a == b {
                continue;
            }
            parent[a.max(b)] = a.min(b);
            let why = format!(
                "the orders of {}: as their images' under the picture's symmetry",
                items.join(" and ")
            );
            rows.extend(
                pairs
                    .into_iter()
                    .map(|(z, w)| WideRow::new(vec![(z, 1), (w, -1)], 0, Some(0), &why, items)),
            );
        }
    }
    let mut ties = Vec::new();
    for (k, options) in choices.iter().enumerate() {
        if find(&mut parent, k) == k {
            // The last option's binary first: each held as low as it can
            // be in turn, the choice takes the first option that the terms
            // before allow, then the second, and so on.
            ties.extend(options[1..].iter().rev().map(|(z, _)| z.clone()));
        }
    }
    (rows, ties)
}

/// The rows that rule out `d`, a difference of a relation, where the
/// differences rule it out (`ruling`): its own row, `after - before >=
/// distance` in grid units, a pinned variable the origin, then each edge's
/// row of the longest path of differences from its `after` back to its
/// `before` (`Constraints::path`), in order, so that taken once each they
/// add up to 0 >= its distance and the path's, which is positive as the
/// differences rule it out, and `metric.Conflict.describe` says them as
/// any conflict whose factors add up to its sum. Found only for a pair
/// that a proof lacks (`open_orders`' `explain`), so that the common
/// cases, a pair with a relation left and a pair that the proof holds
/// apart, find no path. Its own row is refused past the 64 bits in which
/// a row holds its bound (`constraints::row`), where the report would hold
/// it; each edge's is of 64 bits already.
fn ruling<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    d: &Wide,
) -> Result<Conflict, Error> {
    let grid = constraints.grid;
    let (ua, ub, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    // The origin is 0, left out, as in every conflict's rows.
    let terms = |after: &str, before: &str| -> Vec<(String, i64)> {
        if after == before {
            return Vec::new();
        }
        [(after, 1), (before, -1)]
            .into_iter()
            .filter(|(n, _)| *n != "$zero")
            .map(|(n, k)| (n.to_string(), k))
            .collect()
    };
    let wide = terms(&ub, &ua)
        .into_iter()
        .map(|(n, k)| (n, i128::from(k)))
        .collect();
    let mut rows = vec![row(wide, units, None, &d.reason, &d.names, "", "")?];
    let mut excess = units;
    if ua != ub {
        for e in constraints.path(&ub, &ua)? {
            let lower = floor_div(e.distance, grid);
            excess += i128::from(lower);
            rows.push(Row {
                terms: terms(&e.after, &e.before),
                lower,
                upper: None,
                reason: e.reason,
                names: e.names,
                unit: String::new(),
                source: e.source,
                enforcement: None,
            });
        }
    }
    // The path is the longest, which ruled `d` out (`open_orders`).
    assert!(
        excess > 0,
        "a path of the differences as long as the one that rules {} out",
        d.reason
    );
    Ok(Conflict {
        factors: Some(vec![BigInt::from(1); rows.len()]),
        rows,
        grid,
        of: i64::try_from(constraints.edges.len()).expect("a count of 64 bits"),
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    })
}

/// Whether the differences rule out `d`, a difference of a relation
/// (`rules_out`): that they hold `after - before` below its distance, in
/// grid units, exact.
fn rules_out<S: Solver + Clone>(constraints: &mut Constraints<S>, d: &Wide) -> Result<bool, Error> {
    let grid = i128::from(constraints.grid);
    let (ua, ub, units) = constraints.unpinned_refs(&d.before, &d.after, d.distance);
    if ua == ub {
        return Ok(units > 0);
    }
    let back = constraints.distance(ub, ua)?;
    Ok(back.is_some_and(|back| back + units * grid > 0))
}

/// The first of `found` that the differences rule out (`first_ruled_out`);
/// None where they rule out none.
fn first_ruled_out<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    found: &[Wide],
) -> Result<Option<usize>, Error> {
    for (k, d) in found.iter().enumerate() {
        if rules_out(constraints, d)? {
            return Ok(Some(k));
        }
    }
    Ok(None)
}

/// The orders of `forced` and of `pairs`' candidates in `constraints`: a
/// pair's one relation stated, unless the differences rule it out; of a
/// pair's several relations, those that the differences rule out drop
/// out; one left is stated, as is one that holds wherever the coordinates
/// stand; more are a choice of the solve's where `choose`, each relation's
/// rows relaxed by as little as the differences allow where its binary is
/// 0 (`big` at most), and otherwise left open. And each pair that none of
/// its relations is left of, forced or of several, with its relations, in
/// the order taken: the pair stays the proof's, which a metric proof may
/// still hold apart, and which, where it can't, says what rows rule each
/// relation out, rather than asking for an order (decisions/routing.md,
/// "Every layout completes its orders in the lowering's solve, ..."). Of
/// the first such pair whose relations `explain` takes, each relation with
/// those rows, by the first of its differences that the differences rule
/// out (`ruling`), found as the pair is ruled out: a proof that lacks the
/// pair asks for them by building the decide pass again (`How.explain`),
/// so that a pass finds no path of a pair that its proof holds apart, as
/// it holds most.
#[cfg(test)]
fn open_orders<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    forced: &[SpatialOrder],
    pairs: &[Vec<SpatialOrder>],
    differences: &dyn Fn(&SpatialOrder) -> Result<Vec<Wide>, Error>,
    big: i128,
    choose: bool,
    explain: &dyn Fn(&[SpatialOrder]) -> bool,
) -> Result<Completed, Error> {
    let with_bounds = |order: &SpatialOrder, _collect: bool| Ok((differences(order)?, Vec::new()));
    open_orders_with(
        constraints,
        forced,
        pairs,
        &with_bounds,
        big,
        choose,
        None,
        explain,
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn open_orders_with<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    forced: &[SpatialOrder],
    pairs: &[Vec<SpatialOrder>],
    differences: &dyn Fn(&SpatialOrder, bool) -> Result<(Vec<Wide>, Vec<OrderBound>), Error>,
    big: i128,
    choose: bool,
    keep_open: Option<&BTreeSet<String>>,
    explain: &dyn Fn(&[SpatialOrder]) -> bool,
) -> Result<Completed, Error> {
    let grid = i128::from(constraints.grid);
    let units_big = -floor_div_wide(-big, grid);
    let add = |constraints: &mut Constraints<S>, found: &[Wide]| -> Result<(), Error> {
        for d in found {
            constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
        }
        Ok(())
    };
    let mut opened = Opened::default();
    let mut ruled: Vec<Vec<SpatialOrder>> = Vec::new();
    let mut explained: Option<Vec<Ruled>> = None;
    // Each relation of `relations`, which the differences rule out, each
    // by the first of its differences that they rule out, with the rows
    // that rule it out, where `explain` takes them and none were taken.
    let mut explaining = |constraints: &mut Constraints<S>,
                          relations: &[(SpatialOrder, Wide)]|
     -> Result<(), Error> {
        let orders: Vec<SpatialOrder> = relations.iter().map(|(o, _)| o.clone()).collect();
        if explained.is_some() || !explain(&orders) {
            return Ok(());
        }
        let mut found = Vec::new();
        for (order, d) in relations {
            found.push(Ruled {
                order: order.clone(),
                conflict: ruling(constraints, d)?,
            });
        }
        explained = Some(found);
        Ok(())
    };
    for order in forced {
        let (found, _) = differences(order, false)?;
        if let Some(k) = first_ruled_out(constraints, &found)? {
            explaining(constraints, &[(order.clone(), found[k].clone())])?;
            ruled.push(vec![order.clone()]);
            continue;
        }
        add(constraints, &found)?;
        opened.stated.push(order.clone());
    }
    for (i, options) in pairs.iter().enumerate() {
        let keep = choose
            && options.first().is_some_and(|o| {
                keep_open.is_some_and(|ks| o.items.iter().any(|it| ks.contains(it)))
            });
        let mut taken: Vec<(String, SpatialOrder, Vec<Wide>, Vec<OrderBound>)> = Vec::new();
        let mut rows_of: Vec<WideRow> = Vec::new();
        let mut holds: Option<(&SpatialOrder, Vec<Wide>)> = None;
        // Each relation that the differences rule out, with the first of
        // its differences that they rule out.
        let mut out: Vec<(SpatialOrder, Wide)> = Vec::new();
        for (k, order) in options.iter().enumerate() {
            let z = format!("$binary.order.{i}.{k}");
            let mut rows_k = Vec::new();
            let (found, bounds) = differences(order, choose)?;
            if let Some(j) = first_ruled_out(constraints, &found)? {
                out.push((order.clone(), found[j].clone()));
                continue;
            }
            for d in &found {
                let (ua, ub, units) = constraints.unpinned_refs(&d.before, &d.after, d.distance);
                if ua == ub {
                    continue;
                }
                let low = constraints.distance(ua, ub)?;
                let slack = match low {
                    None => units_big,
                    Some(low) => units_big.min(units - floor_div_wide(low, grid)),
                };
                if slack > 0 {
                    rows_k.push(WideRow::new(
                        vec![
                            (ub.to_string(), 1),
                            (ua.to_string(), -1),
                            (z.clone(), -slack),
                        ],
                        units - slack,
                        None,
                        &d.reason,
                        &d.names,
                    ));
                }
            }
            if rows_k.is_empty() && !keep {
                holds = Some((order, found));
                break;
            }
            taken.push((z, order.clone(), found, bounds));
            rows_of.extend(rows_k);
        }
        if holds.is_some() || taken.len() == 1 {
            let (order, diffs) = match holds {
                Some((order, diffs)) => (order.clone(), diffs),
                None => {
                    let (_, order, diffs, _) = taken.pop().expect("one taken option");
                    (order, diffs)
                }
            };
            add(constraints, &diffs)?;
            opened.stated.push(order);
        } else if taken.is_empty() {
            // Every relation ruled out, none stated since: the differences
            // that ruled each out still do. A pair of no relation, which no
            // candidate is, reports nothing.
            if !out.is_empty() {
                explaining(constraints, &out)?;
                ruled.push(out.into_iter().map(|(o, _)| o).collect());
            }
        } else if choose {
            opened.rows.extend(rows_of);
            let items = &taken[0].1.items;
            let kept = if taken.iter().any(|(_, o, _, _)| o.meets) {
                "keep them apart or have them meet"
            } else {
                "keep them apart"
            };
            opened.rows.push(WideRow::new(
                taken.iter().map(|(z, _, _, _)| (z.clone(), 1)).collect(),
                1,
                keep.then_some(1),
                &format!(
                    "the orders of {}: one of the relations that {kept}",
                    items.join(" and ")
                ),
                items,
            ));
            let mut option_orders = Vec::with_capacity(taken.len());
            let mut option_bounds = Vec::with_capacity(taken.len());
            for (z, o, _, bounds) in taken {
                option_orders.push((z, o));
                option_bounds.push(bounds);
            }
            opened.choices.push(option_orders);
            opened.choice_bounds.push(option_bounds);
        }
    }
    Ok(Completed {
        opened,
        ruled,
        explained,
    })
}

/// What the orders' candidates read of a lowering's (`order_candidates`'
/// arguments): its rules, the shapes' ways of their vias (`ways`, the kind
/// pads), the stated spaces, the arrays' rule, what the proof takes as one
/// conductor (`one`), the graph's orders that the candidates leave alone
/// (`given`), the completion's options (`relations`), each straight run's
/// last segment by its first's name (`run_ends`), the graph's order, and
/// the objects with their footprints, by which an object's space of its own
/// is a candidate's (`objects`, `extents`), with the joints of each object
/// of a net, as of a shape drawn before the routing at its rectangle on its
/// own layer (`object_joints`, `proofs::native_joints`), by which the proof
/// takes a route that lands on it as one conductor with it.
pub struct Candidating<'a> {
    pub tech: &'a Tech,
    pub ways: &'a Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub room_ways: &'a Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub spaced: &'a Asked,
    pub clustered: &'a Clusters,
    pub one: &'a dyn Fn(&Footprint, &Footprint) -> bool,
    pub given: &'a [SpatialOrder],
    pub relations: &'a dyn Fn(&Lack) -> Result<Vec<SpatialOrder>, Error>,
    /// The completion's rule, by which the meetings go before or after the
    /// relations.
    pub rule: Rule,
    pub run_ends: &'a Ordered<String, Segment>,
    pub places: &'a Places,
    pub objects: &'a Ordered<String, Object>,
    pub extents: &'a Ordered<String, Vec<Footprint>>,
    pub object_joints: &'a Ordered<String, BTreeSet<String>>,
    /// The width at which a candidate reads each routed shape for its wide
    /// metal's space (`placing::PieceWidths`).
    pub widths: &'a PieceWidths,
    /// The parts of the MIM capacitors' bottom plates as the decks grow
    /// them (`spacing::deck_plates`), each at its rectangle, held by the
    /// object that holds its shape, with the capacitor's space, which the
    /// proof keeps every routed shape of its layer from, and every room of
    /// an end pad on it, whatever its net (`proofs::deck_plates_lacked`).
    pub deck: &'a [(Footprint, i64)],
    /// The graph's vias, whose pads a candidate keeps from `deck`'s parts
    /// though the proof takes them as one conductor with the plate: a
    /// segment may run on out of the plate's reach from a leg's foot, which
    /// the proof lets it, but a via's pad, wider, seldom does.
    pub vias: &'a BTreeSet<String>,
    /// Whether `kept_spaces` skips a netless bound's rectangle when
    /// `constraints` prove the routing shape overlaps it in every admitted
    /// placement. Enabled for site alternatives (`offered_pairs`), where an
    /// offered pair with no feasible relation rules the alternative out; left
    /// disabled for plain graphs (`opened_orders`), which preserve the
    /// ruled-out relations for failure diagnostics (`plate_reach_words`).
    pub skip_overlapping_netless_bounds: bool,
}

/// Two shapes that the separation proof lacks apart, by their owners and
/// layers, the earlier in the graph's order first (results.py's `Lack`,
/// of no fill).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lack {
    pub first: String,
    pub first_layer: String,
    pub second: String,
    pub second_layer: String,
}

/// The space that `f`'s layer's metal keeps (`Tech.wide_space`) at the
/// width at which the orders read it, its static width, or its piece's
/// where its layer reads pieces (`widths`), `pair` the two shapes that it
/// keeps apart: refused where the width passes the 64 bits in which the
/// rules take it, before they take it.
fn candidate_wide_space(
    tech: &Tech,
    widths: &PieceWidths,
    f: &Footprint,
    pair: (&str, &str),
) -> Result<i64, Error> {
    let width = widths.width(f);
    let Ok(taken) = i64::try_from(width) else {
        return Err(Error::Layout(format!(
            "the orders that a picture leaves open, of {} and {}: {}'s {}: {width} nm wide, \
             past the 64 bits in which the rules take a width",
            pair.0, pair.1, f.owner, f.layer
        )));
    };
    Ok(tech.wide_space(&f.layer, taken)?)
}

/// Each pair of one of `routing`, the routing's shapes, and an object of
/// `objects` that keeps a space of its own above 0 on the shape's layer
/// from a shape of its net (`Object::space_from`), the object as its one
/// footprint (`extents`), in the objects' order and then the shapes', with
/// that space, given to `offer`; but the object's own shape, and one that
/// the proof takes as one conductor with the shape (`one`), by the
/// object's joints (`object_joints`), as a cell's pin's metal on a layer
/// that it leaves open is joined to a via that lands on the pin; another of
/// the route's net keeps its space. The routing's shapes by layer
/// (`proofs::ByLayer`) give an object those of the layers that it keeps a
/// space on, each object's spaces read once for each layer, and its joined
/// footprint made once, when a pair first asks: an object for each of a
/// placed block's shapes, against every routing shape, asked little else
/// of most pairs.
fn kept_spaces<E>(
    objects: &Ordered<String, Object>,
    extents: &Ordered<String, Vec<Footprint>>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    routing: &[Footprint],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
    mut offer: impl FnMut(&Footprint, &Footprint, i64) -> Result<(), E>,
) -> Result<(), E> {
    let layered = proofs::ByLayer::of(routing);
    for (name, o) in objects.iter() {
        if o.no_layers || o.spaces.iter().all(|(_, &nm)| nm <= 0) {
            continue;
        }
        let Some([object]) = extents.get(name.as_str()).map(Vec::as_slice) else {
            continue;
        };
        let spaces: Vec<lowered_rows::SpaceOn> = layered
            .names
            .iter()
            .map(|layer| {
                #[cfg(test)]
                tests::count_spaces();
                o.space_on(layer)
            })
            .collect();
        let keeping: Vec<usize> = (0..spaces.len()).filter(|&l| spaces[l].any()).collect();
        let joined = OnceCell::new();
        for &i in layered.on(&keeping).iter() {
            let a = &routing[i];
            #[cfg(test)]
            tests::count_pair();
            let Some(space) = spaces[layered.of[i]].from(&a.net) else {
                continue;
            };
            if space <= 0 || a.owner == *name {
                continue;
            }
            let joined = joined.get_or_init(|| {
                #[cfg(test)]
                tests::count_joined();
                let mut joined = object.clone();
                joined.net = o.net.clone();
                if let Some(joints) = object_joints.get(name.as_str()) {
                    joined.joins = joints.clone();
                }
                joined
            });
            if !one(a, joined) {
                offer(a, object, space)?;
            }
        }
    }
    Ok(())
}

/// A pair's relations as the candidates merge them, by direction, items and
/// whether they meet, each with the layers of its shapes.
type Merged = Ordered<(i32, Vec<String>, bool), SpatialOrder>;

/// The orders that a picture leaves open, a structure pass: every pair of
/// shapes that the proof holds apart and that the differences prove apart
/// on none of its four sides, a choice via's pad at one cut about its
/// point, with the relations that the completion offers between their
/// objects, the earlier in the graph's order first, a straight run of
/// several segments read as one footprint, merged by the pair of objects,
/// each relation along a straight run naming the run's end that faces the
/// other object, each of its items' own shapes, but those that an order of
/// the graph's already keeps apart on those layers, and none of a shape
/// drawn before the routing that no object holds: those with one relation,
/// forced; those with more in the order in which the completion offers
/// them. And every pair of one of the routing's shapes and an object that
/// keeps a space of its own on that shape's layer (`Object::space_from`,
/// the less that its own net keeps where it gives one), but one that the
/// proof takes the shape as one conductor with, by the object's joints
/// (`object_joints`), as a via that lands on a cell's pin is with the pin's
/// metal, at that space from the object's rectangle, which the differences
/// prove on
/// none of its sides, with the relations that the completion offers between
/// the shape's object and the object on that layer, as for two shapes of
/// it: so that an order keeps a route's via3 the 0.4 um that a row of cells'
/// bound asks of it for a child's MIM top plate on sky130A, which no rule
/// between via3 and the plate's layer asks of the two shapes, and the
/// pair of shapes would ask nothing (decisions/routing.md, "An order keeps
/// a shape's wide-metal space from what it faces on its layer, ..."). And
/// every pair of one of the routing's shapes and a shape drawn before it on
/// another layer of the same GDS layer, which the decks can't tell from the
/// routing's, where the object that holds it stands for the routing's layer
/// too, as a cell's open top plate's cut, `capm_via`, stands for via3 on
/// sky130A: at the larger of the two layers' spaces, as of two shapes of
/// one layer, which the rules between the two layers by name don't ask. And
/// every pair of one of the routing's shapes and a piece of its net's native
/// metal that the proof takes as one conductor with it by an access's landing
/// alone, which `own_base`, `base` with the joints of `Opening::own_joints`,
/// tells: with the completion's relations, and then those that have the two
/// meet (`SpatialOrder.meets`) along y and along x (decisions/routing.md, "The
/// solve keeps an access's landing apart from its net's other native metal, or
/// has them meet, ...").
#[allow(clippy::too_many_arguments)]
fn order_candidates<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    rooms: &[Footprint],
    base: &[Footprint],
    own_base: &[Footprint],
    given: &Candidating<'_>,
) -> Result<(Vec<SpatialOrder>, Vec<Vec<SpatialOrder>>), Error> {
    let tech = given.tech;
    // A footprint of a choice via at `of` of its ways, or at their bound
    // where `of` is None.
    let at_way =
        |f: &Footprint, ways: &Ordered<String, Ordered<Way, Vec<Shape>>>, of: Option<Way>| {
            let Some(ways) = ways.get(&f.owner) else {
                return f.clone();
            };
            let boxes: Vec<Rect> = ways
                .iter()
                .filter(|(w, _)| of.is_none_or(|of| **w == of))
                .flat_map(|(_, pads)| pads.iter().filter(|s| s.layer == f.layer).map(|s| s.rect))
                .collect();
            match Rect::bounding(boxes) {
                Some(bounds) => at(
                    &f.owner,
                    &f.owner,
                    &Shape::new(&f.layer, bounds, &f.net),
                    f.joins.clone(),
                ),
                None => f.clone(),
            }
        };
    let routing: Vec<Footprint> = footprints
        .iter()
        .map(|f| at_way(f, given.ways, Some(Way::One)))
        .collect();
    // The rooms of the end pads, which keep apart from other nets' shapes
    // as a pad does (decisions/routing.md, "The lowering keeps
    // the room of the end pad ..."), a choice via's at the bound of its
    // ways' rooms: an order then keeps the room of whichever way the solve
    // takes, where a pad's larger ways take sides (`sides::near_sides`).
    let rooms: Vec<Footprint> = rooms
        .iter()
        .map(|f| at_way(f, given.room_ways, None))
        .collect();
    constraints.check_differences()?;
    let clustered_idx = given.clustered.index();
    let mut layer_ids: HashMap<String, usize> = HashMap::new();
    let mut layer_names: Vec<String> = Vec::new();
    let mut layer_conductor: Vec<bool> = Vec::new();
    let mut layer_id = |layer: &str| -> usize {
        if let Some(&id) = layer_ids.get(layer) {
            return id;
        }
        let id = layer_names.len();
        layer_names.push(layer.to_string());
        layer_conductor.push(tech.is_conductor(layer));
        layer_ids.insert(layer.to_string(), id);
        id
    };
    let routing_layers: Vec<usize> = routing.iter().map(|f| layer_id(&f.layer)).collect();
    let room_layers: Vec<usize> = rooms.iter().map(|f| layer_id(&f.layer)).collect();
    let base_layers: Vec<usize> = base.iter().map(|f| layer_id(&f.layer)).collect();
    let wide_routing: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); routing.len()];
    let wide_rooms: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); rooms.len()];
    let wide_base: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); base.len()];
    let mut shape_spaces: HashMap<(usize, usize), i64> = HashMap::new();
    // Exact, as the arrays' gap may pass 64 bits, which `proven` compares
    // in i128.
    let mut gap_of = |a: &Footprint,
                      b: &Footprint,
                      la: usize,
                      lb: usize,
                      wa: &OnceCell<Option<i64>>,
                      wb: &OnceCell<Option<i64>>,
                      drawn_before: bool|
     -> Result<i128, Error> {
        let key = if la <= lb { (la, lb) } else { (lb, la) };
        let mut gap = match shape_spaces.get(&key) {
            Some(&space) => space,
            None => {
                let space = spacing::shapes_space(tech, &layer_names[la], &layer_names[lb])?;
                shape_spaces.insert(key, space);
                space
            }
        };
        if la != lb && gap == 0 {
            return Ok(0);
        }
        if la == lb && layer_conductor[la] {
            let pair = (a.object(), b.object());
            let wide_of = |f: &Footprint, cell: &OnceCell<Option<i64>>| -> Result<i64, Error> {
                if let Some(cached) = cell.get() {
                    return match *cached {
                        Some(space) => Ok(space),
                        None => candidate_wide_space(tech, given.widths, f, pair),
                    };
                }
                let width = given.widths.width(f);
                let Ok(taken) = i64::try_from(width) else {
                    let _ = cell.set(None);
                    return candidate_wide_space(tech, given.widths, f, pair);
                };
                let space = tech.wide_space(&f.layer, taken)?;
                let _ = cell.set(Some(space));
                Ok(space)
            };
            gap = gap.max(wide_of(a, wa)?).max(wide_of(b, wb)?);
        }
        let spaced_dist = spacings::least_distance(given.spaced, a, b);
        if spaced_dist > gap {
            gap = spaced_dist;
        }
        Ok(i128::from(gap).max(if drawn_before {
            clustered_idx.before_gap(a, b, None)
        } else {
            clustered_idx.gap(a, b, None)
        }))
    };
    let mut found: Ordered<BTreeSet<String>, Merged> = Ordered::new();
    // The pairs of objects with two shapes that the proof doesn't take as
    // one conductor, which a meeting wouldn't keep apart.
    let mut unmet: BTreeSet<BTreeSet<String>> = BTreeSet::new();
    // A pair kept `gap` apart, where the differences don't already, or
    // offered whatever they prove where `gap` is None; `layers` the layers
    // of the shapes of `a`'s and of `b`'s that the relations keep apart; and
    // where `meeting`, or sharing the layer's least width along an axis.
    let mut offer = |constraints: &mut Constraints<S>,
                     a: &Footprint,
                     b: &Footprint,
                     gap: Option<i128>,
                     layers: (&str, &str),
                     meeting: bool|
     -> Result<(), Error> {
        if let Some(gap) = gap {
            if gap == 0 {
                return Ok(());
            }
            for (low, high) in [
                (&b.x0, &a.x1),
                (&a.x0, &b.x1),
                (&b.y0, &a.y1),
                (&a.y0, &b.y1),
            ] {
                if proven(constraints, low, high, gap, false)? {
                    return Ok(());
                }
            }
        }
        if a.owner == UNHELD || b.owner == UNHELD {
            // An order names objects, so none keeps apart a shape drawn
            // before the routing that no object holds: the pair's lack
            // stays the proof's.
            return Ok(());
        }
        // The earlier in the graph's order first.
        let ((a, first_layer), (b, second_layer)) =
            if given.places.of(b.object()) < given.places.of(a.object()) {
                ((b, layers.1), (a, layers.0))
            } else {
                ((a, layers.0), (b, layers.1))
            };
        let mut options = (given.relations)(&Lack {
            first: a.object().to_string(),
            first_layer: first_layer.to_string(),
            second: b.object().to_string(),
            second_layer: second_layer.to_string(),
        })?;
        if options.is_empty() {
            return Ok(());
        }
        if meeting {
            let meetings = meetings(a.object(), b.object(), first_layer);
            // The rule reversed takes every option the other way round.
            if given.rule == Rule::Reversed {
                options.splice(0..0, meetings.into_iter().rev());
            } else {
                options.extend(meetings);
            }
        } else {
            unmet.insert(items_of(&options[0]));
        }
        let merged = found.setdefault(items_of(&options[0]), Ordered::new);
        for o in options {
            let relation = (o.direction.to_i32(), o.items.clone(), o.meets);
            match merged.get_mut(&relation) {
                None => merged.insert(relation, o),
                Some(known) => {
                    if !known.layers.is_empty() && !o.layers.is_empty() {
                        let mut layers: Vec<String> = Vec::new();
                        for l in known.layers.iter().chain(&o.layers) {
                            if !layers.contains(l) {
                                layers.push(l.clone());
                            }
                        }
                        known.layers = layers;
                    } else {
                        known.layers = Vec::new();
                    }
                }
            }
        }
        Ok(())
    };
    for (i, j) in facing(tech, &routing, None)? {
        let (a, b) = (&routing[i], &routing[j]);
        if !(given.one)(a, b) {
            let gap = gap_of(
                a,
                b,
                routing_layers[i],
                routing_layers[j],
                &wide_routing[i],
                &wide_routing[j],
                false,
            )?;
            offer(constraints, a, b, Some(gap), (&a.layer, &b.layer), false)?;
        }
    }
    // Whether the object that holds `b`, which an order names, is `b`'s metal
    // and no more: a meeting with more of it needn't be one with `b`, so that
    // the pair stays the proof's.
    let pinned = constraints.pinned.clone();
    // Where `e` stands, of a pinned variable from the origin, as the object's
    // edges name its row's or its frame's offset where the metal's don't.
    let stands = |e: &Expr| match pinned.get(e.variable.as_str()) {
        Some(&at) => ("$zero".to_string(), e.offset + i128::from(at)),
        None => (e.variable.clone(), e.offset),
    };
    let edges_of = |f: &Footprint| [&f.x0, &f.y0, &f.x1, &f.y1].map(stands);
    let whole = |b: &Footprint| {
        given
            .extents
            .get(b.object())
            .is_some_and(|fs| match &fs[..] {
                [f] => edges_of(f) == edges_of(b),
                _ => false,
            })
    };
    // A shape drawn before the routing, of another net or of the
    // footprint's own that the proof doesn't take as one conductor with it,
    // as the proof holds them apart.
    for (i, j) in facing(tech, &routing, Some(base))? {
        let (a, b) = (&routing[i], &base[j]);
        if a.net != b.net || !(given.one)(a, b) {
            let gap = gap_of(
                a,
                b,
                routing_layers[i],
                base_layers[j],
                &wide_routing[i],
                &wide_base[j],
                true,
            )?;
            offer(constraints, a, b, Some(gap), (&a.layer, &b.layer), false)?;
        } else if a.layer == b.layer && !(given.one)(a, &own_base[j]) && whole(b) {
            // One conductor by an access's landing alone, which joins the two
            // by the net and not by metal: the solve keeps them apart or has
            // them meet, as the proof fills no gap too narrow to fill, nor a
            // corner.
            let gap = gap_of(
                a,
                b,
                routing_layers[i],
                base_layers[j],
                &wide_routing[i],
                &wide_base[j],
                true,
            )?;
            // At its largest, a choice via's: the sides of its larger ways
            // (`sides::near_sides`) read the two as one conductor.
            let a = &at_way(&footprints[i], given.ways, None);
            offer(constraints, a, b, Some(gap), (&a.layer, &b.layer), true)?;
        }
    }
    if !rooms.is_empty() {
        let mut others: Vec<Footprint> = routing.clone();
        others.extend(rooms.iter().cloned());
        for (i, j) in facing(tech, &rooms, Some(&others))? {
            let (a, b) = (&rooms[i], &others[j]);
            // Each pair of rooms once, the earlier first.
            if a.net != b.net
                && given.spaced.room_kept(&a.net, &b.net)
                && (j < routing.len() || j - routing.len() > i)
            {
                let (lb, wb) = if j < routing.len() {
                    (routing_layers[j], &wide_routing[j])
                } else {
                    let k = j - routing.len();
                    (room_layers[k], &wide_rooms[k])
                };
                let gap = gap_of(a, b, room_layers[i], lb, &wide_rooms[i], wb, false)?;
                offer(constraints, a, b, Some(gap), (&a.layer, &b.layer), false)?;
            }
        }
        for (i, j) in facing(tech, &rooms, Some(base))? {
            let (a, b) = (&rooms[i], &base[j]);
            if a.net != b.net && given.spaced.room_kept(&a.net, &b.net) {
                let gap = gap_of(
                    a,
                    b,
                    room_layers[i],
                    base_layers[j],
                    &wide_rooms[i],
                    &wide_base[j],
                    true,
                )?;
                offer(constraints, a, b, Some(gap), (&a.layer, &b.layer), false)?;
            }
        }
    }
    // A MIM capacitor's bottom plate as the decks grow it: its space from
    // each part, whatever the net, but for a segment that the proof takes
    // as one conductor with it, which may run on out of its reach; and from
    // each room of an end pad on its layer, which never runs on.
    for (part, space) in given.deck {
        for a in routing.iter().filter(|a| a.layer == part.layer) {
            if !(given.one)(a, part) || given.vias.contains(&a.owner) {
                offer(
                    constraints,
                    a,
                    part,
                    Some(i128::from(*space)),
                    (&a.layer, &part.layer),
                    false,
                )?;
            }
        }
        for a in rooms.iter().filter(|a| a.layer == part.layer) {
            offer(
                constraints,
                a,
                part,
                Some(i128::from(*space)),
                (&a.layer, &part.layer),
                false,
            )?;
        }
    }
    // A shape drawn before the routing on the GDS layer of a routing
    // shape's, where its holder stands for the routing shape's layer: the
    // shapes drawn before of such a holder, first, by the routing's layers
    // that they alias.
    let layers: BTreeSet<&str> = routing.iter().map(|f| f.layer.as_str()).collect();
    let mut aliased: Vec<(&Footprint, &str)> = Vec::new();
    for b in base {
        let Some(holder) = given.objects.get(b.owner.as_str()) else {
            continue;
        };
        for &layer in &layers {
            if layer != b.layer
                && holder.layers.iter().any(|l| l == layer)
                && proofs::same_gds(tech, layer, &b.layer)
            {
                aliased.push((b, layer));
            }
        }
    }
    for (b, layer) in aliased {
        let gap = spacing::layer_space(tech, layer, layer)?
            .max(spacing::layer_space(tech, &b.layer, &b.layer)?);
        for a in routing.iter().filter(|a| a.layer == layer) {
            if a.net != b.net || !(given.one)(a, b) {
                offer(
                    constraints,
                    a,
                    b,
                    Some(i128::from(gap)),
                    (layer, layer),
                    false,
                )?;
            }
        }
    }
    // An object's space of its own on a routing shape's layer, from its
    // rectangle, which faces the shape as a shape of that layer would. A shape
    // that overlaps a netless bound in every placement `constraints` admit (as
    // a capacitor-unit foot's stub overlaps its own row's bound, both moving
    // with the row) is skipped by the proof (`proofs::declared`), so do not
    // offer the bound's rectangle as an open order while still offering any
    // physical shape held by that bound from `base`.
    kept_spaces(
        given.objects,
        given.extents,
        given.object_joints,
        &routing,
        given.one,
        |a, object, space| {
            if given.skip_overlapping_netless_bounds
                && given
                    .objects
                    .get(object.object())
                    .is_some_and(|o| o.net.is_empty())
                && proven(constraints, &object.x1, &a.x0, 1, false)?
                && proven(constraints, &a.x1, &object.x0, 1, false)?
                && proven(constraints, &object.y1, &a.y0, 1, false)?
                && proven(constraints, &a.y1, &object.y0, 1, false)?
            {
                return Ok(());
            }
            offer(
                constraints,
                a,
                object,
                Some(i128::from(space)),
                (&a.layer, &a.layer),
                false,
            )
        },
    )?;
    let mut given_by_items: HashMap<&[String], Vec<&SpatialOrder>> =
        HashMap::with_capacity(given.given.len());
    for o in given.given {
        given_by_items
            .entry(o.items.as_slice())
            .or_default()
            .push(o);
    }
    let is_given = |order: &SpatialOrder| {
        given_by_items
            .get(order.items.as_slice())
            .is_some_and(|list| {
                list.iter().any(|o| {
                    o.layers.is_empty()
                        || (!order.layers.is_empty()
                            && order.layers.iter().all(|l| o.layers.contains(l)))
                })
            })
    };
    let (mut forced, mut choices) = (Vec::new(), Vec::new());
    for (items, merged) in found.iter() {
        let options: Vec<SpatialOrder> = merged
            .iter()
            .filter(|(_, o)| !o.meets || !unmet.contains(items))
            .map(|(_, o)| SpatialOrder {
                own: true,
                ..facing_end(o, given.run_ends)
            })
            .collect();
        if options.iter().any(is_given) {
            continue;
        }
        if options.len() == 1 {
            forced.extend(options);
        } else {
            choices.push(options);
        }
    }
    Ok((forced, choices))
}

/// `order`, of two objects, with the one before the other along its axis,
/// where that is a straight run of several segments along the axis, named
/// by the run's last segment (`run_ends`, by the run's first's name), and
/// its name naming the last too. Panics on an order of other than two
/// items, a bug: a candidate is of two.
fn facing_end(order: &SpatialOrder, run_ends: &Ordered<String, Segment>) -> SpatialOrder {
    if order.meets {
        return order.clone();
    }
    let [(low, _)] = &edges(order)[..] else {
        panic!("a completed order must have exactly two items");
    };
    let Some(last) = run_ends.get(low) else {
        return order.clone();
    };
    if horizontal(last) != (axis(order) == "x") {
        return order.clone();
    }
    let items: Vec<String> = order
        .items
        .iter()
        .map(|i| {
            if i == low {
                last.name.clone()
            } else {
                i.clone()
            }
        })
        .collect();
    let direction = order.direction.as_known().expect("an order's direction");
    SpatialOrder {
        name: completed(direction, &items),
        items,
        ..order.clone()
    }
}

/// What `opened_orders` reads of a lowering's: its request, its graph as
/// read, its rules, the footprints of its routing and the shapes drawn
/// before it, each with its joints, the objects, the graph's order, what
/// moves with the rows (`moving`), the vias' pads by their ways, the stated
/// spaces, the arrays' rule, the pins' terminals, the segments that
/// continue a rail, what the orders keep apart by, the straight runs, more
/// than any distance of the solve (`big`), the vias that the graph's
/// segments and tracks join, and the objects' joints
/// (`proofs::object_joints`).
pub struct Opening<'a> {
    pub request: &'a Request,
    pub graph: &'a Graph,
    pub tech: &'a Tech,
    pub footprints: &'a [Footprint],
    pub base_shapes: &'a [Shape],
    pub joints: &'a [BTreeSet<String>],
    /// The joints by which a pair that the proof takes as one conductor by
    /// an access's landing alone is a candidate, apart or meeting
    /// (`Assembled::own_joints`).
    pub own_joints: &'a [BTreeSet<String>],
    pub objects: &'a Ordered<String, Object>,
    pub places: &'a Places,
    pub moving: &'a dyn Fn(&str, &Shape) -> Footprint,
    pub kind_pads: &'a Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub rooms: &'a [Footprint],
    pub room_ways: &'a Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub spaced: &'a Asked,
    pub clustered: &'a Clusters,
    pub terminals: &'a Ordered<String, Shape>,
    pub checked_pins: Option<&'a Ordered<String, lowered_rows::CheckedPin>>,
    pub continued: &'a proofs::Continued,
    pub order_spaces: &'a OrderSpaces<'a>,
    pub runs: &'a [Vec<Segment>],
    pub big: i128,
    pub dry: bool,
    pub joined: &'a Ordered<Pair, BTreeSet<String>>,
    pub object_joints: &'a Ordered<String, BTreeSet<String>>,
    /// The two objects of a pair whose rows a proof that lacks it asks
    /// for, as it names them (`How.explain`); none where none does.
    pub explain: Option<(&'a str, &'a str)>,
    /// Base items whose footprints are modified by at least one live site
    /// alternative (`How.keep_open`), preventing `D_uncond` from collapsing a
    /// multi-option pair into a forced single direction when its relaxed or
    /// single-cut footprints satisfy one direction trivially.
    pub keep_open: Option<&'a BTreeSet<String>>,
}

/// The orders that the graph leaves open, by the rule that the request
/// names (`order_options`), which the solve states or chooses, in the
/// graph's order (`order_candidates`, `open_orders`), with their choices'
/// ties (`order_terms`): the pass that decides nothing (`dry`) states those
/// that it needn't choose. And the candidates as found, which the discovery
/// reports (`opened_orders`), with the pairs whose every relation the
/// differences rule out, each by its two objects as the candidates read
/// them (a run's relation along it may name its last segment, which the
/// proof's footprint of the run names by its first: `facing_end`), in the
/// graph's order; and the pair that `given.explain` names, where it is
/// one of them, with the rows that rule out each of its relations.
pub fn opened_orders<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    given: &Opening<'_>,
) -> Result<(Opened, Vec<String>, Candidates, Option<RuledOut>), Error> {
    let (request, graph) = (given.request, given.graph);
    let held = held_orders(request, graph, true);
    let others: Vec<SpatialOrder> = graph
        .orders
        .iter()
        .filter(|o| !held.iter().any(|h| same_order(h, o)))
        .cloned()
        .collect();
    let (mut forced, mut pairs, run_ends) = candidates_found(constraints, given, &others, false)?;
    opened_found(
        constraints,
        given,
        &held,
        (&mut forced, &mut pairs),
        &run_ends,
    )
}

/// The candidates of `given` (`order_candidates`), the graph's orders
/// `others` keeping apart those that they name, with each straight run's
/// last segment by its first's name (`candidates_found`).
#[allow(clippy::type_complexity)]
fn candidates_found<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    given: &Opening<'_>,
    others: &[SpatialOrder],
    skip_overlapping_netless_bounds: bool,
) -> Result<
    (
        Vec<SpatialOrder>,
        Vec<Vec<SpatialOrder>>,
        Ordered<String, Segment>,
    ),
    Error,
> {
    let (request, graph, tech) = (given.request, given.graph, given.tech);
    let sources_of = proofs::pin_sources(graph);
    let held_by = proofs::held(
        request,
        graph,
        given.terminals,
        &sources_of,
        given.footprints,
        given.continued,
    );
    assert_eq!(
        given.base_shapes.len(),
        given.joints.len(),
        "a joint of each shape drawn before the routing"
    );
    let holders = Holders::of(given.objects, given.places);
    let base: Vec<Footprint> = given
        .base_shapes
        .iter()
        .zip(given.joints)
        .map(|(shape, j)| Footprint {
            joins: j.clone(),
            ..(given.moving)(holders.holder(shape), shape)
        })
        .collect();
    let own_base: Vec<Footprint> = base
        .iter()
        .zip(given.own_joints)
        .map(|(f, j)| Footprint {
            joins: j.clone(),
            ..f.clone()
        })
        .collect();
    let pieces = proofs::pin_pieces_with_regions(
        given.terminals,
        given.checked_pins,
        given.base_shapes,
        &[],
    )
    .0;
    let rail_sides = proofs::rail_sides(
        request,
        graph,
        given.runs,
        given.terminals,
        &sources_of,
        tech,
    );
    let continued_runs = proofs::continued_runs(given.runs, given.continued);
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &sources_of,
            &held_by,
            &pieces,
            &rail_sides,
        )
    };
    let relations = |lack: &Lack| order_options(tech, given.joined, lack, request.completion);
    let mut run_ends: Ordered<String, Segment> = Ordered::new();
    for run in given.runs.iter().filter(|r| r.len() > 1) {
        run_ends.insert(run[0].name.clone(), run[run.len() - 1].clone());
    }
    let views: Vec<spacing::Shape> = given
        .base_shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let mut deck: Vec<(Footprint, i64)> = Vec::new();
    for plate in spacing::deck_plates(tech, &views) {
        for &(i, part, _) in &plate.parts {
            let shape = &given.base_shapes[i];
            let at = Shape::new(&shape.layer, part, &shape.net);
            deck.push((
                Footprint {
                    joins: given.joints[i].clone(),
                    ..(given.moving)(holders.holder(shape), &at)
                },
                plate.space,
            ));
        }
    }
    let vias: BTreeSet<String> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.clone()),
            _ => None,
        })
        .collect();
    let (forced, pairs) = order_candidates(
        constraints,
        given.footprints,
        given.rooms,
        &base,
        &own_base,
        &Candidating {
            tech,
            ways: given.kind_pads,
            room_ways: given.room_ways,
            spaced: given.spaced,
            clustered: given.clustered,
            one: &one,
            given: others,
            relations: &relations,
            rule: request.completion,
            run_ends: &run_ends,
            places: given.places,
            objects: given.objects,
            extents: &given.order_spaces.extents,
            object_joints: given.object_joints,
            widths: &given.order_spaces.widths,
            deck: &deck,
            vias: &vias,
            skip_overlapping_netless_bounds,
        },
    )?;
    Ok((forced, pairs, run_ends))
}

/// `opened_orders` past its candidates, `forced` and `pairs`, as found.
fn opened_found<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    given: &Opening<'_>,
    held: &[SpatialOrder],
    (forced, pairs): (&mut Vec<SpatialOrder>, &mut Vec<Vec<SpatialOrder>>),
    run_ends: &Ordered<String, Segment>,
) -> Result<(Opened, Vec<String>, Candidates, Option<RuledOut>), Error> {
    let graph = given.graph;
    let (found_forced, found_pairs) = (forced.clone(), pairs.clone());
    // In the graph's order, by their two items' places.
    let places = given.places;
    let key = |o: &SpatialOrder| -> Vec<Key> {
        let mut found: Vec<Key> = o.items.iter().map(|i| places.of(i)).collect();
        found.sort();
        found
    };
    forced.sort_by_cached_key(key);
    pairs.sort_by_cached_key(|os| key(&os[0]));
    let spaces = given.order_spaces;
    let differences =
        |order: &SpatialOrder, collect: bool| -> Result<(Vec<Wide>, Vec<OrderBound>), Error> {
            let label = labelled(order, 0);
            if collect {
                Ok(order_differences_with(spaces, order, &label)?)
            } else {
                Ok((order_differences(spaces, order, &label)?, Vec::new()))
            }
        };
    // A run's last segment, by which a relation along it names the run, by
    // the run's first, which names its footprint.
    let mut run_of: HashMap<&str, &str> = HashMap::new();
    for (first, last) in run_ends.iter() {
        run_of.insert(last.name.as_str(), first.as_str());
    }
    // The two objects that the first of `relations` names, as each of the
    // pair's does, a run by its first segment, in the graph's order.
    let items_of = |relations: &[SpatialOrder]| -> Vec<String> {
        let mut items: Vec<String> = relations[0]
            .items
            .iter()
            .map(|i| run_of.get(i.as_str()).map_or(i.clone(), |f| f.to_string()))
            .collect();
        items.sort_by_cached_key(|i| places.of(i));
        items
    };
    // The pair that a proof lacks, either way round, whose rows it asks for.
    let explain = |relations: &[SpatialOrder]| -> bool {
        given
            .explain
            .is_some_and(|(first, second)| match &items_of(relations)[..] {
                [a, b] => (a == first && b == second) || (a == second && b == first),
                _ => false,
            })
    };
    let mut ruled: Vec<Vec<SpatialOrder>> = Vec::new();
    let mut explained: Option<Vec<Ruled>> = None;
    let opened = open_orders_with(
        constraints,
        forced,
        pairs,
        &differences,
        given.big,
        !given.dry,
        given.keep_open,
        &explain,
    )
    .and_then(|completed| {
        let Completed {
            opened,
            ruled: found,
            explained: rows,
        } = completed;
        ruled = found;
        explained = rows;
        held_open(opened, held, forced, pairs, !given.dry, constraints, spaces)
    })
    .map_err(|error| match error {
        // The room of frames side by side counts the orders that it
        // states (`passes::room_of`).
        Error::Constraint(error @ metric::Error::Constraint { .. }, _) => {
            Error::Constraint(error, forced.clone())
        }
        error => error,
    })?;
    let (images, order_ties) = order_terms(&opened, graph, places, given.runs);
    if !opened.rows.is_empty() {
        let mut kept = Vec::new();
        for r in opened.rows.iter().chain(&images) {
            kept.push(r.kept()?);
        }
        constraints.transient(kept, &opened.binaries(), &[]);
    }
    let explained = explained.map(|relations| {
        let orders: Vec<SpatialOrder> = relations.iter().map(|r| r.order.clone()).collect();
        RuledOut {
            items: items_of(&orders),
            relations,
        }
    });
    let mut ruled_out: Vec<RuledOutPair> = ruled
        .into_iter()
        .map(|relations| RuledOutPair {
            items: items_of(&relations),
            relations,
        })
        .collect();
    ruled_out.sort_by_cached_key(|r| r.items.iter().map(|i| places.of(i)).collect::<Vec<Key>>());
    let found = Candidates {
        forced: found_forced,
        pairs: found_pairs,
        ruled_out,
    };
    Ok((opened, order_ties, found, explained))
}

/// The options of the order that the lowering's solve completes between
/// two objects that its proof can't relate without one (`lack`, the
/// earlier in the graph's order first), by the completion's `rule`
/// (`order_options`): each on the layer of the two shapes, but for the
/// layers on which the graph joins them (`joined`), whose pads there are
/// one conductor (`completing`).
pub fn order_options(
    tech: &Tech,
    joined: &Ordered<Pair, BTreeSet<String>>,
    lack: &Lack,
    rule: Rule,
) -> Result<Vec<SpatialOrder>, Error> {
    let options = offered(rule, &lack.first, &lack.second);
    if lack.first_layer == lack.second_layer && !lack.first_layer.is_empty() {
        let mut found = Vec::new();
        for o in options {
            let runs = match &o.items[..] {
                [a, b] => joined.get(&pair(a, b)),
                _ => None,
            };
            let layers = completing(tech, &lack.first_layer, runs)?;
            found.push(SpatialOrder { layers, ..o });
        }
        return Ok(found);
    }
    Ok(options
        .into_iter()
        .map(|o| SpatialOrder {
            layers: Vec::new(),
            ..o
        })
        .collect())
}

/// One pair's relations as the completion offers them, each with the
/// differences that it states (`Offered`), in the order in which the
/// completion offers them.
pub type Offered = Vec<(SpatialOrder, Vec<Wide>)>;

/// The pairs that the completion of `given` would offer orders between
/// (`order_candidates`), each with its relations' differences as an order of
/// the graph states them (`order_differences`), of those whose objects
/// `keep` keeps (`offered_pairs`): the pairs of a site's alternative's
/// shapes, among themselves and with the graph's, which the proof holds
/// apart and the alternative's own differences, `constraints`, the graph's
/// without sites with the alternative's, prove apart on none of their sides
/// (proposals/done/lowering_construction_choices.md, "Sound pre-solve pruning +
/// exact CP-SAT enforcement"). The graph's orders, every one, keep apart
/// those that they name, as a stated order is held whichever side the
/// completion would offer. A pair of one relation is a list of one.
pub fn offered_pairs<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    given: &Opening<'_>,
    keep: &dyn Fn(&str) -> bool,
) -> Result<Vec<Offered>, Error> {
    let others = given.graph.orders.clone();
    let (forced, pairs, _) = candidates_found(constraints, given, &others, true)?;
    let mut found = Vec::new();
    for relations in forced
        .into_iter()
        .map(|o| vec![o])
        .chain(pairs)
        .filter(|relations| relations[0].items.iter().any(|i| keep(i)))
    {
        let mut offered = Vec::new();
        for o in relations {
            let label = labelled(&o, 0);
            let differences = order_differences(given.order_spaces, &o, &label)?;
            offered.push((o, differences));
        }
        found.push(offered);
    }
    Ok(found)
}

/// The layers of an order that keeps apart two shapes on `layer`: that
/// layer alone; with a cut, the metals whose pads enclose it, but for the
/// layers of `runs` that join the two objects, two vias, whose pads on
/// them are one conductor.
fn completing(
    tech: &Tech,
    layer: &str,
    runs: Option<&BTreeSet<String>>,
) -> Result<Vec<String>, Error> {
    if !tech.is_cut(layer) {
        return Ok(vec![layer.to_string()]);
    }
    let mut found = vec![layer.to_string()];
    for m in tech.connects(layer)? {
        if tech.is_metal(m) && !runs.is_some_and(|r| r.contains(m)) {
            found.push(m.to_string());
        }
    }
    Ok(found)
}

#[cfg(test)]
#[path = "open_orders_tests.rs"]
mod tests;
