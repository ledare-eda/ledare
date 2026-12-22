// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's footprints and relations in one lowering's solve
//! (`assembled`): the pads at each node and of each choice (`Pads`), the
//! segments' and the straight runs' footprints and what they join, the pins'
//! windows, the anchors, the cell's edges, the extents, the withins, the
//! distances, the exported pin pieces' lengths, the orders and the
//! accesses' bounds, each in the graph's order. Its mappings keep their order
//! of insertion (`exact::Ordered`), never a hash's, as the order reaches the
//! solve's rows, its tie-breaks and the refusals (decisions.md, "Results are
//! reproducible, ..."; decisions/routing.md, "The metric solve
//! breaks its ties in the graph's order"). Each refusal is the first that it
//! meets. Its arithmetic on a request's coordinates is exact, in i128; a
//! value derived from the request that passes 64 bits where a 64-bit type
//! takes it is refused there, a restriction of the input
//! (decisions/routing.md, "The lowering's requests and its results,
//! ... are messages ..."): a difference where the Constraints hold it
//! (`Constraints::add`), and a via's regions and a rail window's middle
//! before the rules take them.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use constraints::{Chooses, Constraints};
use devices::primitives::{self, Around, Stack};
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rows::{Lanes, OrderSpaces, OverhangEnd, Track, landing_layer};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::cover_edge::Side as CoverSide;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::within::End as WithinEnd;
use graph_rust_proto::ledare::routing::{CoverEdge, Segment, SpatialOrder, Via};
use metric::Solver;
use placing::{Coordinates, Expr, Footprint, PieceWidths, Region, Wide};
use proofs::{direction, um};
use reading::{Read, RowsHeld};
use results::{AccessBound, Clusters, CutChoice, Way, way};
use routing_ir::horizontal;
use shapes::Shape;
use tech::{LeastRows, Tech};
use via_rows::{GuardedSiteChoice, Leaving, OptionRows, Pick};

/// Maximum number of maximal rectangles permitted in a single nonrectangular
/// site cover before refusing with an explicit budget-exhaustion diagnostic.
/// The cover is never truncated or relaxed to its bounding box.
pub const MAX_SITE_MAXIMAL_RECTS: usize = 64;

/// Maximum total number of site-rectangle choice options emitted across all
/// footprints at a single nonrectangular contact before refusing with an
/// explicit budget-exhaustion diagnostic.
pub const MAX_SITE_CONTAINMENT_OPTIONS: usize = 256;

/// Why the graph's relations can't be assembled: the lowering's refusal,
/// in its own words (`LayoutError`); an UnspecifiedGeometry; a containment
/// cover/choice budget exhaustion (never swallowed as geometric infeasibility);
/// the relations' own failure, a ConstraintError (a reflection off the grid);
/// or the rules' (`TechError`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Budget(String),
    Constraint(metric::Error),
    Rules(tech::Error),
}

impl From<cuts::Error> for Error {
    fn from(error: cuts::Error) -> Error {
        match error {
            cuts::Error::Layout(text) => Error::Layout(text),
            cuts::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error => Error::Constraint(error),
        }
    }
}

impl From<proofs::Error> for Error {
    fn from(error: proofs::Error) -> Error {
        match error {
            proofs::Error::Layout(text) => Error::Layout(text),
            proofs::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<graph_rows::Error> for Error {
    fn from(error: graph_rows::Error) -> Error {
        match error {
            graph_rows::Error::Layout(text) => Error::Layout(text),
            graph_rows::Error::Geometry(text) => Error::Geometry(text),
            graph_rows::Error::Constraint(error) => Error::Constraint(error),
            graph_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<via_rows::Error> for Error {
    fn from(error: via_rows::Error) -> Error {
        match error {
            via_rows::Error::Layout(text) => Error::Layout(text),
            via_rows::Error::Geometry(text) => Error::Geometry(text),
            via_rows::Error::Budget(text) => Error::Budget(text),
            via_rows::Error::Constraint(error) => Error::Constraint(error),
            via_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        match error {
            devices::Error::Tech(error) => Error::Rules(error),
            // The devices' own errors, a bug's, which no via's pads raise on
            // the rules once `pads_drawable` has held them.
            other => panic!("{other}"),
        }
    }
}

impl From<widths::Error> for Error {
    fn from(error: widths::Error) -> Error {
        match error {
            widths::Error::Layout(text) => Error::Layout(text),
            widths::Error::Rules(error) => Error::Rules(error),
            widths::Error::Draw(error) => Error::from(error),
        }
    }
}

/// The pads at each node (`caps`), and of the vias whose cuts the solve
/// chooses, each with its choice and the cuts of its stack that the choice
/// covers (`chosen_of`): its pads by option and for each of the kind's
/// ways, the squares within its pin that its first cut keeps by option,
/// its footprints and the edges that the solve places where the options
/// differ, what of `caps` its options' pads are, and the nodes that hold
/// them; the metals that each node reaches (`layers`); each via's own
/// pads (`own`); and the rooms of the end pads that G13 draws where its
/// cuts end narrow lines (`end_rooms`), with those of a via whose cuts the
/// solve chooses by way and by option (`room_ways`, `room_options`).
#[derive(Clone, Debug)]
pub struct Pads {
    pub caps: Ordered<String, Vec<Shape>>,
    /// Of each node's `caps`, by place, whether it is a pad of a via whose
    /// cuts the solve chooses, its first option's: by place rather than by
    /// the shape, as two equal shapes may be of different vias.
    choice_caps: HashMap<String, Vec<bool>>,
    pub chosen_of: Ordered<String, (CutChoice, BTreeSet<String>)>,
    pub layers: HashMap<String, BTreeSet<String>>,
    pub option_pads: Ordered<String, Vec<Vec<Shape>>>,
    pub kind_pads: Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub option_within: Ordered<String, Vec<Option<Region>>>,
    pub choice_fps: Ordered<String, Vec<Footprint>>,
    pub edge_vars: Ordered<String, Vec<String>>,
    pub choice_at: Ordered<String, Vec<String>>,
    /// All feasible pad orientations per cut option for a choice via standing
    /// at a nonrectangular checked site when at least one cut option admits
    /// both default and rotated pad orientations on the pin's layer.
    pub option_orientations: Ordered<String, Vec<Vec<Vec<Shape>>>>,
    /// Exact edge-fixing rows tying `$pad.<via>.<layer>.*` to `<via>.{x,y}`
    /// for each `(cut_option, orientation)` of a multi-orientation choice via.
    pub option_orient_rows: Ordered<String, Vec<Vec<Vec<Wide>>>>,
    /// Of each node's `caps`, by place, whether it is a pad of a non-choice
    /// via with multiple feasible pad orientations on a nonrectangular site.
    fixed_orient_caps: HashMap<String, Vec<bool>>,
    /// Non-choice vias at checked sites with multiple feasible pad orientations
    /// on `orient_layers[via]`.
    pub fixed_orient_pads: Ordered<String, Vec<Vec<Shape>>>,
    pub fixed_orient_fps: Ordered<String, Vec<Footprint>>,
    pub fixed_orient_rows: Ordered<String, Vec<Vec<Wide>>>,
    pub fixed_orient_at: Ordered<String, Vec<String>>,
    /// Conductor layers whose pad orientation is kept open for a
    /// multi-orientation via (either choice or non-choice) standing at one or
    /// more checked sites.
    pub orient_layers: Ordered<String, Vec<String>>,
    /// Each via's own pads and cuts about its point, as it draws them, at
    /// its first option's room where the solve chooses its cuts: what a
    /// within holds of it, never what else stands at its node, as the
    /// squares of the wires' ends that meet it.
    pub own: Ordered<String, Vec<Shape>>,
    /// Each via's rooms of its end pads (decisions/routing.md,
    /// "The lowering keeps the room of the end pad ..."): footprints of
    /// its own, net and joins, which the solve keeps apart from other nets'
    /// shapes and the lowering never draws, edges of the solve's own
    /// where the options of a choice give them different rooms.
    pub end_rooms: Ordered<String, Vec<Footprint>>,
    pub room_ways: Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub room_options: Ordered<String, Vec<Vec<Shape>>>,
    /// The rooms of a via whose cuts the solve doesn't choose, about its
    /// point, and the vias whose rooms stand at each node, the via's own
    /// and its pin's or junction's, which the cell's edges hold.
    pub room_shapes: Ordered<String, Vec<Shape>>,
    pub room_at: Ordered<String, Vec<String>>,
    /// The pins where a via with stated-width cut arrays touches the pin's own
    /// layer, so conflict diagnostics can name the holding pin's dimensions.
    array_at: BTreeSet<String>,
}

impl Pads {
    /// `shape` among `node`'s pads, last; `chosen` where it is a pad of a
    /// via whose cuts the solve chooses, and `fixed_orient` where it is a pad
    /// of a non-choice via whose pad orientation on its pin's layer is kept
    /// open across a nonrectangular site.
    fn push(&mut self, node: &str, shape: Shape, chosen: bool) {
        self.push_marked(node, shape, chosen, false);
    }

    fn push_marked(&mut self, node: &str, shape: Shape, chosen: bool, fixed_orient: bool) {
        // `caps` holds every node; one that it doesn't is a bug.
        self.caps.get_mut(node).expect("a node's pads").push(shape);
        self.choice_caps
            .entry(node.to_string())
            .or_default()
            .push(chosen);
        self.fixed_orient_caps
            .entry(node.to_string())
            .or_default()
            .push(fixed_orient);
    }

    /// Whether `node`'s `index`th pad belongs to a non-choice multi-orientation
    /// via on a nonrectangular site.
    fn of_fixed_orient(&self, node: &str, index: usize) -> bool {
        self.fixed_orient_caps
            .get(node)
            .and_then(|marks| marks.get(index))
            .copied()
            .unwrap_or(false)
    }

    /// Whether `node`'s `index`th pad is one of a via whose cuts the solve
    /// chooses, by its first option. Each pad is marked as it is pushed.
    pub fn of_choice(&self, node: &str, index: usize) -> bool {
        self.choice_caps
            .get(node)
            .and_then(|marks| marks.get(index))
            .copied()
            .expect("a pad's mark")
    }

    /// `node`'s pads but those of the vias whose cuts the solve chooses,
    /// in their order.
    fn unchosen(&self, node: &str) -> impl Iterator<Item = &Shape> {
        let pads = self.caps.get(node).expect("a node's pads");
        pads.iter()
            .enumerate()
            .filter(move |&(i, _)| !self.of_choice(node, i))
            .map(|(_, s)| s)
    }

    /// `node`'s fixed pads, excluding both cut-choice vias and non-choice
    /// multi-orientation vias whose footprints carry symbolic `$pad.*` edges.
    fn fixed_caps(&self, node: &str) -> impl Iterator<Item = &Shape> {
        let pads = self.caps.get(node).expect("a node's pads");
        pads.iter()
            .enumerate()
            .filter(move |&(i, _)| !self.of_choice(node, i) && !self.of_fixed_orient(node, i))
            .map(|(_, s)| s)
    }

    /// `caps[node]`, with the pads of each via whose choice `pick` names as
    /// that option, and none of another choice's (`caps_of`).
    pub fn caps_of(&self, node: &str, pick: &Pick) -> Vec<Shape> {
        let Some(at) = self.choice_at.get(node) else {
            return self.caps.get(node).expect("a node's pads").clone();
        };
        let mut out: Vec<Shape> = self.unchosen(node).cloned().collect();
        for v in at {
            let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
            let Some(k) = picked(pick, &choice.name) else {
                continue;
            };
            let option = &self
                .option_pads
                .get(v.as_str())
                .expect("a via's pads by option")[k];
            if node == v {
                out.extend(option.iter().cloned());
            } else {
                let layers = self.layers.get(node).expect("a node's metals");
                out.extend(option.iter().filter(|s| layers.contains(&s.layer)).cloned());
            }
        }
        out
    }

    /// Like [`caps_of`], additionally including all feasible pad orientations
    /// on `orient_layers` for multi-orientation vias owned by `node` itself
    /// (such as `access()` landing vias) so access-lane obstacle clearance
    /// conservatively covers every orientation the solver may select.
    pub fn caps_of_for_lane(&self, node: &str, pick: &Pick) -> Vec<Shape> {
        let mut out = self.caps_of(node, pick);
        if let Some(layers) = self.orient_layers.get(node) {
            if let Some((choice, _)) = self.chosen_of.get(node)
                && let Some(k) = picked(pick, &choice.name)
                && let Some(by_opt) = self.option_orientations.get(node)
                && by_opt[k].len() > 1
            {
                for shapes in &by_opt[k][1..] {
                    out.extend(shapes.iter().filter(|s| layers.contains(&s.layer)).cloned());
                }
            } else if let Some(orients) = self.fixed_orient_pads.get(node)
                && orients.len() > 1
            {
                for shapes in &orients[1..] {
                    out.extend(shapes.iter().filter(|s| layers.contains(&s.layer)).cloned());
                }
            }
        }
        out
    }

    /// The pads at each node of the vias whose cuts the solve chooses as
    /// `chosen` draws them: each node's other pads, in their order, then
    /// each via's of its chosen option, those at the via whole and those of
    /// the metals that another node reaches. None of them is a first
    /// option's pad any longer.
    pub fn choose(&mut self, chosen: &Ordered<String, usize>) {
        let at: Vec<(String, Vec<String>)> = self
            .choice_at
            .iter()
            .map(|(n, vias)| (n.clone(), vias.clone()))
            .collect();
        for (node, vias) in at {
            let mut found: Vec<Shape> = self.unchosen(&node).cloned().collect();
            for v in &vias {
                let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
                let k = *chosen.get(choice.name.as_str()).expect("a chosen option");
                let option = &self
                    .option_pads
                    .get(v.as_str())
                    .expect("a via's pads by option")[k];
                let layers = self.layers.get(&node).expect("a node's metals");
                found.extend(
                    option
                        .iter()
                        .filter(|s| node == *v || layers.contains(&s.layer))
                        .cloned(),
                );
            }
            self.choice_caps
                .insert(node.clone(), vec![false; found.len()]);
            self.fixed_orient_caps
                .insert(node.clone(), vec![false; found.len()]);
            self.caps.insert(node, found);
        }
    }

    /// Resolves the solved pad orientation index for `via` against `coordinates`
    /// by comparing the solved `$pad.<via>.<layer>.*` box relative to
    /// `(<via>.x, <via>.y)` against each candidate orientation's grid-rounded
    /// pad box on `layer`.
    pub fn solved_orientation(
        &self,
        via: &str,
        fps: &[Footprint],
        candidates: &[Vec<Shape>],
        coordinates: &Coordinates,
        grid: i64,
    ) -> usize {
        if candidates.len() <= 1 {
            return 0;
        }
        let Some(layers) = self.orient_layers.get(via) else {
            return 0;
        };
        let (Some(&vx), Some(&vy)) = (
            coordinates.get(format!("{via}.x").as_str()),
            coordinates.get(format!("{via}.y").as_str()),
        ) else {
            return 0;
        };
        let mut solved_by_layer: Vec<(&str, Region)> = Vec::with_capacity(layers.len());
        for layer in layers {
            let Some(fp) = fps.iter().find(|f| f.layer == *layer) else {
                continue;
            };
            let Ok(solved) = fp.shape(coordinates) else {
                return 0;
            };
            solved_by_layer.push((
                layer.as_str(),
                Region {
                    x0: i128::from(solved.rect.x0) - vx,
                    y0: i128::from(solved.rect.y0) - vy,
                    x1: i128::from(solved.rect.x1) - vx,
                    y1: i128::from(solved.rect.y1) - vy,
                },
            ));
        }
        if solved_by_layer.is_empty() {
            return 0;
        }
        let grid = i128::from(grid);
        candidates
            .iter()
            .position(|shapes| {
                solved_by_layer.iter().all(|(layer, rel)| {
                    pad_box_on_layer(shapes, layer)
                        .is_some_and(|raw| round_out_region(raw, grid) == *rel)
                })
            })
            .unwrap_or(0)
    }

    /// Updates `option_pads` for every multi-orientation choice via to the
    /// exact orientation solved at `coordinates` for its chosen cut option.
    pub fn resolve_option_orientations(
        &mut self,
        chosen: &Ordered<String, usize>,
        coordinates: &Coordinates,
        grid: i64,
    ) {
        let vias: Vec<String> = self
            .option_orientations
            .iter()
            .map(|(v, _)| v.clone())
            .collect();
        for v in vias {
            let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
            let k = *chosen.get(choice.name.as_str()).expect("a chosen option");
            let candidates = self
                .option_orientations
                .get(v.as_str())
                .expect("a via's orientations")[k]
                .clone();
            if candidates.len() <= 1 {
                continue;
            }
            let fps = self
                .choice_fps
                .get(v.as_str())
                .expect("a via's choice footprints");
            let o = self.solved_orientation(&v, fps, &candidates, coordinates, grid);
            let pads = self
                .option_pads
                .get_mut(v.as_str())
                .expect("a via's pads by option");
            pads[k] = candidates[o].clone();
        }
    }

    /// Resolves every non-choice multi-orientation via in `footprints` and
    /// `self` (`caps`, `own`) to the exact orientation solved at `coordinates`.
    pub fn resolve_fixed_orientations(
        &mut self,
        footprints: &mut Vec<Footprint>,
        alias: &Ordered<String, String>,
        coordinates: &Coordinates,
        grid: i64,
    ) {
        if self.fixed_orient_pads.is_empty() {
            return;
        }
        let mut selected: Ordered<String, Vec<Shape>> = Ordered::new();
        let vias: Vec<String> = self
            .fixed_orient_pads
            .iter()
            .map(|(v, _)| v.clone())
            .collect();
        for v in &vias {
            let candidates = self
                .fixed_orient_pads
                .get(v.as_str())
                .expect("fixed orientation candidates");
            let fps = self
                .fixed_orient_fps
                .get(v.as_str())
                .expect("fixed orientation footprints");
            let o = self.solved_orientation(v, fps, candidates, coordinates, grid);
            selected.insert(v.clone(), candidates[o].clone());
            self.own.insert(v.clone(), candidates[o].clone());
        }
        let mut joined: Ordered<(String, String), BTreeSet<String>> = Ordered::new();
        for f in footprints.iter() {
            if selected.contains_key(f.owner.as_str()) {
                joined
                    .setdefault((f.owner.clone(), f.layer.clone()), BTreeSet::new)
                    .extend(f.joins.iter().cloned());
            }
        }
        let mut out: Vec<Footprint> = footprints
            .iter()
            .filter(|f| !selected.contains_key(f.owner.as_str()))
            .cloned()
            .collect();
        for (v, pads) in selected.iter() {
            for s in pads {
                let joins = joined
                    .get(&(v.clone(), s.layer.clone()))
                    .cloned()
                    .unwrap_or_else(|| {
                        BTreeSet::from([alias.get(v.as_str()).expect("an alias").clone()])
                    });
                out.push(placing::at(v, v, s, joins));
            }
        }
        *footprints = out;
        let at_nodes: Vec<(String, Vec<String>)> = self
            .fixed_orient_at
            .iter()
            .map(|(n, vs)| (n.clone(), vs.clone()))
            .collect();
        for (node, vs) in at_nodes {
            let mut found: Vec<Shape> = self
                .caps
                .get(node.as_str())
                .expect("a node's pads")
                .iter()
                .enumerate()
                .filter(|&(i, _)| !self.of_fixed_orient(&node, i))
                .map(|(_, s)| s.clone())
                .collect();
            let mut choice_marks: Vec<bool> = self
                .choice_caps
                .get(node.as_str())
                .expect("choice marks")
                .iter()
                .enumerate()
                .filter(|&(i, _)| !self.of_fixed_orient(&node, i))
                .map(|(_, &m)| m)
                .collect();
            let layers = self.layers.get(&node).expect("a node's metals");
            for v in &vs {
                let pads = selected.get(v.as_str()).expect("selected orientation");
                for s in pads
                    .iter()
                    .filter(|s| node == *v || layers.contains(&s.layer))
                {
                    found.push(s.clone());
                    choice_marks.push(false);
                }
            }
            self.choice_caps.insert(node.clone(), choice_marks);
            self.fixed_orient_caps
                .insert(node.clone(), vec![false; found.len()]);
            self.caps.insert(node, found);
        }
    }

    /// The rooms of the end pads of the vias at `node` (`rooms_at`), as
    /// its pads are (`caps_of`): each via's own, and those on the metals
    /// that the node reaches of a via at its pin or junction; a via's whose
    /// cuts the solve chooses at the option that `pick` names, and none
    /// where it names none.
    pub fn rooms_at(&self, node: &str, pick: Option<&Pick>) -> Vec<Shape> {
        let mut out = Vec::new();
        for v in self.room_at.get(node).into_iter().flatten() {
            let shapes: &[Shape] = match self.room_options.get(v.as_str()) {
                Some(options) => {
                    let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
                    match pick.and_then(|pick| picked(pick, &choice.name)) {
                        Some(k) => &options[k],
                        None => continue,
                    }
                }
                None => self.room_shapes.get(v.as_str()).map_or(&[], Vec::as_slice),
            };
            if node == v {
                out.extend(shapes.iter().cloned());
            } else {
                let layers = self.layers.get(node).expect("a node's metals");
                out.extend(shapes.iter().filter(|s| layers.contains(&s.layer)).cloned());
            }
        }
        out
    }

    /// Every via's rooms of its end pads, in the vias' order (`rooms`).
    pub fn rooms(&self) -> Vec<Footprint> {
        self.end_rooms
            .iter()
            .flat_map(|(_, rooms)| rooms.iter().cloned())
            .collect()
    }

    /// The rooms of the end pads of each via whose cuts the solve chose,
    /// as its chosen option's, each about its point (`choose_rooms`), as
    /// `choose` takes its pads.
    pub fn choose_rooms(&mut self, chosen: &Ordered<String, usize>) {
        let by: Vec<(String, Vec<Vec<Shape>>)> = self
            .room_options
            .iter()
            .map(|(v, options)| (v.clone(), options.clone()))
            .collect();
        for (v, options) in by {
            let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
            let k = *chosen.get(choice.name.as_str()).expect("a chosen option");
            let joins = self
                .end_rooms
                .get(v.as_str())
                .and_then(|rooms| rooms.first())
                .map(|f| f.joins.clone())
                .unwrap_or_default();
            let fixed = options[k]
                .iter()
                .map(|s| placing::at(&v, &v, s, joins.clone()))
                .collect();
            self.end_rooms.insert(v, fixed);
        }
    }

    /// The choices of the vias whose pads `caps` holds at `at`, each once,
    /// in the order found (`choices_at`).
    pub fn choices_at(&self, at: &[&str]) -> Vec<CutChoice> {
        let mut found: Ordered<String, CutChoice> = Ordered::new();
        for node in at {
            for v in self.choice_at.get(*node).into_iter().flatten() {
                let choice = &self.chosen_of.get(v.as_str()).expect("a via's choice").0;
                found.setdefault(choice.name.clone(), || choice.clone());
            }
        }
        found.iter().map(|(_, c)| c.clone()).collect()
    }
}

/// `pick`'s option of the choice `name`, None where it names none.
fn picked(pick: &Pick, name: &str) -> Option<usize> {
    pick.iter().find(|(n, _)| n == name).map(|&(_, k)| k)
}

/// The one solve's relations that the graph states (`constraints`), before
/// the keep-off and the rows' own, with the variables that it pins, in the
/// order given (`pinned`); the footprints, a straight run's as one, and
/// each segment's own; the pads at each node and of each choice (`Pads`)
/// and the rows of each option (`OptionRows`); the first vias above a
/// matched device's metal (`matched_vias`); what the orders keep apart by
/// and the orders that the layout states of those that a picture leaves
/// open; the accesses whose cuts the solve chooses, with their choices,
/// and what their bounds read (`bounds`); and the joints of each shape
/// drawn before the routing (`proofs::native_joints`) (`Assembled`); and the
/// reading that it holds, as the assembly left it (`read`).
pub struct Assembled<'a, 'r, S: Solver + Clone> {
    pub read: &'a Read<'r>,
    pub constraints: Constraints<S>,
    pub pinned: Vec<(String, i64)>,
    pub footprints: Vec<Footprint>,
    pub local_segments: Ordered<String, Footprint>,
    pub pad_sets: Pads,
    pub option_rows: OptionRows,
    pub around: Ordered<String, Around>,
    pub order_spaces: OrderSpaces<'a>,
    pub stated_held: Vec<SpatialOrder>,
    pub access_choice: Ordered<String, Vec<CutChoice>>,
    pub lanes: Lanes<'a>,
    pub joints: Vec<BTreeSet<String>>,
    /// `joints`, with each access's landing joined to its own pin's piece and
    /// pieces of no pin alone.
    pub own_joints: Vec<BTreeSet<String>>,
    pub object_joints: Ordered<String, BTreeSet<String>>,
}

impl<S: Solver + Clone> Assembled<'_, '_, S> {
    /// The accesses' bounds by native metal in their lanes, by the proofs
    /// that the caller gives (`bounds`, `graph_rows::access_bounds`).
    pub fn bounds<T: Solver + Clone>(
        &self,
        proofs: &mut Constraints<T>,
        capsf: Option<graph_rows::Caps>,
        only: Option<&str>,
    ) -> Result<(Vec<Wide>, Vec<AccessBound>), graph_rows::Error> {
        graph_rows::access_bounds(&self.lanes, proofs, capsf, only)
    }

    /// `shape`, `owner`'s, drawn before the routing, moving with its row
    /// and its frame (`placing::moving`), where the constraints don't pin
    /// them.
    pub fn moving(&self, held: &RowsHeld, owner: &str, shape: &Shape) -> Footprint {
        placing::moving(
            &self.constraints.pinned,
            owner,
            shape,
            &held.shape_rows,
            &held.shape_tops,
            &held.rows_at,
            &held.shape_frames,
        )
    }
}

/// `difference` stated (`Constraints::add`), refused where the Constraints
/// would hold it past their 64 bits.
fn add<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    difference: &Wide,
) -> Result<(), Error> {
    constraints.add(
        &difference.before,
        &difference.after,
        difference.distance,
        &difference.reason,
        &difference.names,
        "",
    )?;
    Ok(())
}

/// The names of a relation, in their order.
fn names(of: &[&str]) -> Vec<String> {
    of.iter().map(|n| n.to_string()).collect()
}

/// `name`'s value in `map`. Panics where it has none, a bug: the reading
/// holds every node's.
fn of<'m, V>(map: &'m Ordered<String, V>, name: &str) -> &'m V {
    map.get(name)
        .unwrap_or_else(|| panic!("the checked graph has no value for {name}"))
}

/// A via's pads as the rules draw them, of no known source
/// (`Shape::new`).
fn shapes_of(drawn: Vec<devices::Shape>) -> Vec<Shape> {
    drawn
        .into_iter()
        .map(|s| Shape::new(&s.layer, s.rect, &s.net))
        .collect()
}

/// `regions`, by cut, that via `n`'s cuts fill, as the rules take them:
/// refused where an edge of one passes the 64 bits in which they take a
/// rectangle, before they take them.
fn regions_held(n: &Via, regions: &Ordered<String, Region>) -> Result<Vec<(String, Rect)>, Error> {
    regions
        .iter()
        .map(|(cut, region)| match region.rect() {
            Some(rect) => Ok((cut.clone(), rect)),
            None => Err(Error::Layout(format!(
                "{}: its {cut} cuts' region {}, past the 64 bits in which the rules take a \
                 rectangle",
                n.name,
                region.text()
            ))),
        })
        .collect()
}

/// Via `n` whose pads `primitives::via` could compute past the 64 bits in
/// which the rules take their area, refused before it computes them, a
/// restriction of the input (decisions/routing.md, "The lowering's
/// requests and its results, ... are messages ..."): a bound that covers
/// each of its sums, from its stack's largest figures, rather than an exact
/// condition, which would copy its sums and change with them.
/// Its pads stand within half a cut's size, an enclosure of one of its cuts
/// by a rule, a figure of `around`, half a conductor's least width and two
/// grid steps, the largest of each, and a nm, of its point, and the
/// farthest edge of its cuts' `regions` and their cuts' space or their
/// array's further where it fills regions: so twice that holds the pads
/// across, its square their area, and each sum that they take.
fn pads_held(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
) -> Result<(), Error> {
    let layout = &tech.pdk().layout;
    let cuts: Vec<_> = tech
        .stack(&n.bottom, &n.top)?
        .into_iter()
        .map(|index| &layout.cuts[index])
        .collect();
    let names: BTreeSet<&str> = cuts.iter().map(|c| c.name.as_str()).collect();
    let joined: BTreeSet<&str> = cuts
        .iter()
        .flat_map(|c| c.below.iter().chain([&c.above]).map(String::as_str))
        .collect();
    let most = |values: &mut dyn Iterator<Item = i64>| -> i128 {
        values.map(|v| i128::from(v).abs()).max().unwrap_or(0)
    };
    let half_up = |v: i128| -floor_div_wide(-v, 2);
    let mut reach = half_up(most(&mut cuts.iter().map(|c| c.size_nm)))
        + most(
            &mut layout
                .rules
                .iter()
                .filter(|r| names.contains(r.other.as_str()))
                .flat_map(|r| [r.enclosure_nm, r.end_enclosure_nm].map(|v| v.unwrap_or(0))),
        )
        + most(
            &mut around
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .flat_map(|(_, by)| by.iter().map(|(_, v)| *v)),
        )
        + half_up(most(
            &mut layout
                .layers
                .iter()
                .filter(|l| joined.contains(l.name.as_str()))
                .map(|l| l.min_width_nm),
        ))
        + 2 * i128::from(tech.grid()).abs()
        + 1;
    if !regions.is_empty() {
        reach += most(&mut regions.iter().flat_map(|(_, r)| [r.x0, r.y0, r.x1, r.y1]));
        reach += most(&mut cuts.iter().flat_map(|c| [c.space_nm, c.array_space_nm]));
    }
    let across = 2 * reach;
    // Past 128 bits, the area is past 64 too.
    if across
        .checked_mul(across)
        .is_none_or(|area| area > i128::from(i64::MAX))
    {
        return Err(Error::Layout(format!(
            "{}: its pads {across} nm across, as far as its cuts' rules and regions reach, an \
             area past the 64 bits in which the rules take one",
            n.name
        )));
    }
    Ok(())
}

/// [`pads_drawable_as`] of pads that run as their layers do, as the tests
/// read it.
#[cfg(test)]
fn pads_drawable(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
) -> Result<(), Error> {
    pads_drawable_as(tech, n, regions, around, &[])
}

/// Refuse via `n` whose pads `primitives::via` would draw empty, or whose
/// cuts in a region it would count at a pitch of 0, its own errors, which the
/// lowering takes as a bug's, before it draws them, a request's descriptor
/// that the decoding takes. As it draws each cut of the stack in turn, at the
/// via's point: a cut of no size or less; its region (`regions`) of which the
/// inset by which the pads hold the cuts (`primitives::array_inset`) leaves
/// nothing; a pitch of 0, the array's among them, where the region holds a
/// cut; and each conductor's pad, which an enclosure below 0 empties, the
/// rules' of the cuts, which stand alone or as the array that the region
/// holds, or the PDK's figure for a matched device's cuts (`around`). Each is
/// refused where `primitives::via` would fail, under exactly its condition,
/// in its order, and every rule that it reads before is read in turn, so that
/// its rules' error comes first where it would (a conductor of no least width
/// before a later pad left empty).
///
/// Its pads run as `horizontal` says on its layers, as `primitives::via`
/// draws them (`Stack.horizontal`), and else as their layers run.
fn pads_drawable_as(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
    horizontal: &[(String, bool)],
) -> Result<(), Error> {
    let layout = &tech.pdk().layout;
    let conductors = tech.conductors();
    let mut bottom = n.bottom.clone();
    for index in tech.stack(&n.bottom, &n.top)? {
        let cut = &layout.cuts[index];
        let size = i128::from(cut.size_nm);
        if size <= 0 {
            return Err(Error::Layout(format!(
                "{}: its {} cut {size} nm wide, which no square holds",
                n.name, cut.name
            )));
        }
        // The stack's cut joins `bottom`, which `primitives::via` stands it
        // on.
        let layers: Vec<&str> = [bottom.as_str(), cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figures: Option<&[(String, i64)]> = around
            .and_then(|by| by.iter().find(|(c, _)| *c == cut.name))
            .map(|(_, figures)| figures.as_slice());
        let (mut width, mut height) = (size, size);
        if let Some((_, region)) = regions.iter().find(|(c, _)| *c == cut.name) {
            let inset = i128::from(primitives::array_inset(tech, &cut.name, &layers, figures)?);
            let w = i128::from(region.x1) - i128::from(region.x0) - 2 * inset;
            let h = i128::from(region.y1) - i128::from(region.y0) - 2 * inset;
            if w <= 0 || h <= 0 {
                return Err(Error::Layout(format!(
                    "{}: its {} cuts' region {region}, of which the inset by which their pads \
                     hold them, {inset} nm, leaves nothing",
                    n.name, cut.name
                )));
            }
            if w >= size && h >= size {
                (width, height) = array_extent(n, cut, w, h)?;
            }
        }
        for &layer in &layers {
            let enclosure = tech.enclosure(layer, &cut.name)?;
            let (sides, ends) = (i128::from(enclosure.sides), i128::from(enclosure.ends));
            let along_x = horizontal
                .iter()
                .find(|(l, _)| l == layer)
                .map_or_else(|| primitives::default_horizontal(tech, layer), |&(_, x)| x);
            let (across_x, across_y) = if along_x {
                (ends, sides)
            } else {
                (sides, ends)
            };
            if width + 2 * across_x <= 0 || height + 2 * across_y <= 0 {
                return Err(Error::Layout(format!(
                    "{}: its {layer} pad around its {} cuts, enclosing them by {sides} nm on their \
                     sides and {ends} nm on their ends, empty",
                    n.name, cut.name
                )));
            }
            // The pad's least width, which `primitives::via` reads next, its
            // rules' error where the descriptor gives none; its area, which
            // it reads after, can't fail where the width doesn't.
            tech.width(layer)?;
            let least = figures
                .and_then(|by| by.iter().find(|(l, _)| l == layer))
                .map_or(0, |&(_, figure)| figure);
            if least != 0 {
                let grow = i128::from(tech.snap_up(least)?);
                if width + 2 * grow <= 0 || height + 2 * grow <= 0 {
                    return Err(Error::Layout(format!(
                        "{}: its {layer} pad around its {} cuts, enclosing them by {grow} nm on \
                         every side, the PDK's figure for a matched device's cuts, empty",
                        n.name, cut.name
                    )));
                }
            }
        }
        bottom = cut.above.clone();
    }
    Ok(())
}

/// How wide and how tall `primitives::via` draws the array of `cut`'s cuts
/// in a region `w` by `h` inside its pads' inset (`primitives::cuts`): as
/// many as fit at the cut's space, or at its array's where they are an
/// array, each count at least one; refused at a pitch of 0, where it would
/// divide by it.
fn array_extent(
    n: &Via,
    cut: &pdk_rust_proto::ledare::Cut,
    w: i128,
    h: i128,
) -> Result<(i128, i128), Error> {
    let size = i128::from(cut.size_nm);
    let counts = |space: i128| -> Result<(i128, i128), Error> {
        if size + space == 0 {
            return Err(Error::Layout(format!(
                "{}: its {} cuts {size} nm wide and {space} nm apart, at a pitch of 0, by which no \
                 count of them in its region divides",
                n.name, cut.name
            )));
        }
        Ok((
            floor_div_wide(w + space, size + space).max(1),
            floor_div_wide(h + space, size + space).max(1),
        ))
    };
    let mut space = i128::from(cut.space_nm);
    let (mut columns, mut rows) = counts(space)?;
    if cut.array_space_nm != 0 && columns.min(rows) >= i128::from(cut.array_cuts) {
        space = i128::from(cut.array_space_nm);
        (columns, rows) = counts(space)?;
    }
    let pitch = (size + space).abs();
    Ok((size + (columns - 1) * pitch, size + (rows - 1) * pitch))
}

/// The cut layers of `via`'s stack on which its natural pads (without a cut
/// choice) hold only a single cut (`natural_single_cuts`): a cut layer whose
/// `widths::arrays` region already fits two or more cuts is omitted so wide
/// multi-cut vias keep their full array rather than being narrowed to a 2-cut
/// choice.
pub fn natural_single_cuts(
    read: &Read,
    pins: &Ordered<String, Shape>,
    via: &Via,
) -> Result<BTreeSet<String>, Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &via.name);
    let net = of(&read.nets, &via.name);
    let meeting: &[Segment] = read.incident.get(alias.as_str()).map_or(&[], Vec::as_slice);
    let continued: BTreeSet<String> = read.continued.iter().map(|(s, _)| s.clone()).collect();
    let (around_map, _) = cuts::matched_vias(read.request, &read.graph, &read.nodes, pins, tech)?;
    let around = around_map.get(via.name.as_str());
    let mut left_out: Vec<String> = Vec::new();
    for w in read.graph.widths.iter().filter(|w| !w.layers.is_empty()) {
        if w.nets.iter().any(|n| n == net.as_str()) {
            left_out = tech
                .pdk()
                .layout
                .metals
                .iter()
                .skip(1)
                .filter(|m| !w.layers.contains(m))
                .cloned()
                .collect();
        }
    }
    let regions = widths::arrays(
        tech,
        via,
        meeting,
        &read.stated,
        &continued,
        &read.terminals,
        &read.rails,
        &read.terminal_pins,
        &read.tracks,
        &left_out,
        around,
    )?;
    let conductors = tech.conductors();
    let mut bottom = via.bottom.clone();
    let mut single = BTreeSet::new();
    for idx in tech.stack(&via.bottom, &via.top)? {
        let cut = &tech.pdk().layout.cuts[idx];
        let size = i128::from(cut.size_nm);
        let layers: Vec<&str> = [bottom.as_str(), cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figures: Option<&[(String, i64)]> = around
            .and_then(|by| by.iter().find(|(c, _)| *c == cut.name))
            .map(|(_, figures)| figures.as_slice());
        let multi = if let Some(region) = regions.get(cut.name.as_str()) {
            let inset = i128::from(primitives::array_inset(tech, &cut.name, &layers, figures)?);
            let w = region.x1 - region.x0 - 2 * inset;
            let h = region.y1 - region.y0 - 2 * inset;
            if w >= size && h >= size {
                let (ew, eh) = array_extent(via, cut, w, h)?;
                ew > size || eh > size
            } else {
                false
            }
        } else {
            false
        };
        if !multi {
            single.insert(cut.name.clone());
        }
        bottom = cut.above.clone();
    }
    Ok(single)
}

/// What `pads` gives besides the pads: the access landings that a small
/// native gate pad sizes, by the pin's layer; the first vias above a
/// matched device's metal, with how far their first cut's pads enclose it,
/// and the squares that it keeps within each pin (`matched_vias`); and the
/// metals that each net's width leaves out.
struct Padded {
    sized_landings: Ordered<String, String>,
    around: Ordered<String, Around>,
    within: Ordered<String, Vec<Region>>,
    left_out: HashMap<String, Vec<String>>,
}

/// The pads at each node, none yet, and of the vias of `choices` (`Pads`);
/// what `Padded` holds; and each choice's options' rows, none yet.
fn pads(
    read: &Read,
    pins: &Ordered<String, Shape>,
    choices: &[CutChoice],
) -> Result<(Pads, Padded, OptionRows), Error> {
    let (graph, nodes, terminals, tech) = (&read.graph, &read.nodes, &read.terminals, read.tech);
    let mut caps = Ordered::new();
    for (n, _) in nodes.iter() {
        caps.insert(n.clone(), Vec::new());
    }
    // A small native gate pad cannot credit the access's area. Size its
    // landing instead of requiring an independently area-sized escape as
    // well.
    let mut sized_landings = Ordered::new();
    for access in &graph.accesses {
        let Some(terminal) = terminals.get(access.pin.as_str()) else {
            continue;
        };
        let auto = matches!(
            &of(nodes, &access.pin).kind,
            Some(Kind::Pin(pin)) if pin.native_area.as_known() == Some(NativeArea::AUTO)
        );
        if auto
            && !read
                .native_area
                .contains(&(access.pin.clone(), terminal.layer.clone()))
        {
            sized_landings.insert(access.landing.clone(), terminal.layer.clone());
        }
    }
    // The first vias above a matched device's metal (`Rows.matched`).
    let (around, within) = cuts::matched_vias(read.request, graph, nodes, pins, tech)?;
    // The metals that each net's width leaves out (layers=), where its
    // vias' pads stay those of one cut.
    let mut left_out: HashMap<String, Vec<String>> = HashMap::new();
    for w in graph.widths.iter().filter(|w| !w.layers.is_empty()) {
        let left: Vec<String> = tech
            .pdk()
            .layout
            .metals
            .iter()
            .skip(1)
            .filter(|m| !w.layers.contains(m))
            .cloned()
            .collect();
        for net in &w.nets {
            left_out.insert(net.clone(), left.clone());
        }
    }
    // The vias whose cuts the solve chooses, each with its choice and the
    // cuts of its stack that the choice covers; and each choice's options'
    // differences, which `choose_cuts` states.
    let mut chosen_of = Ordered::new();
    let mut option_rows = OptionRows::default();
    for c in choices {
        for (v, cuts) in &c.members {
            chosen_of.insert(v.clone(), (c.clone(), cuts.clone()));
        }
    }
    for c in choices {
        option_rows
            .by
            .insert(c.name.clone(), vec![Vec::new(); c.options.len()]);
    }
    let pad_sets = Pads {
        caps,
        choice_caps: HashMap::new(),
        chosen_of,
        layers: read.layers.clone(),
        option_pads: Ordered::new(),
        kind_pads: Ordered::new(),
        option_within: Ordered::new(),
        choice_fps: Ordered::new(),
        edge_vars: Ordered::new(),
        choice_at: Ordered::new(),
        option_orientations: Ordered::new(),
        option_orient_rows: Ordered::new(),
        fixed_orient_caps: HashMap::new(),
        fixed_orient_pads: Ordered::new(),
        fixed_orient_fps: Ordered::new(),
        fixed_orient_rows: Ordered::new(),
        fixed_orient_at: Ordered::new(),
        orient_layers: Ordered::new(),
        own: Ordered::new(),
        end_rooms: Ordered::new(),
        room_ways: Ordered::new(),
        room_options: Ordered::new(),
        room_shapes: Ordered::new(),
        room_at: Ordered::new(),
        array_at: BTreeSet::new(),
    };
    let padded = Padded {
        sized_landings,
        around,
        within,
        left_out,
    };
    Ok((pad_sets, padded, option_rows))
}

/// A via's pads, the layer of the native pin whose landing it sizes, and
/// the regions that its cuts fill with arrays.
type ViaPads = (Vec<Shape>, Option<String>, Ordered<String, widths::Region>);

/// Via `n`'s pads, its first option's where the solve chooses its cuts,
/// with its pads for each of the kind's ways and by option (`pad_sets`);
/// the layer of the native pin whose landing it sizes, if it does; and the
/// regions that its cuts fill with arrays.
fn via_pads(read: &Read, pad_sets: &mut Pads, n: &Via, padded: &Padded) -> Result<ViaPads, Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name);
    let net = of(&read.nets, &n.name);
    // Incident runs meet area directly or through checked native metal.
    // Pads need enclosure, not another independent area rectangle.
    let mut landed: BTreeSet<String> = match &n.at {
        Some(at) if read.terminals.contains_key(at.as_str()) => read
            .layers
            .get(at.as_str())
            .expect("a node's metals")
            .clone(),
        _ => BTreeSet::new(),
    };
    if let Some(layer) = landing_layer(n) {
        // The track's metal, which meets area.
        landed.insert(layer.to_string());
    }
    let meeting: &[Segment] = read.incident.get(alias.as_str()).map_or(&[], Vec::as_slice);
    landed.extend(meeting.iter().map(|s| s.layer.clone()));
    let sized = padded.sized_landings.get(n.name.as_str()).cloned();
    if let Some(sized) = &sized {
        landed.remove(sized);
    }
    let around = padded.around.get(n.name.as_str());
    let continued: BTreeSet<String> = read.continued.iter().map(|(s, _)| s.clone()).collect();
    let left = padded
        .left_out
        .get(net.as_str())
        .map_or(&[][..], Vec::as_slice);
    // Its stack's figures, before the regions' inset reads them.
    pads_held(tech, n, &[], around)?;
    let regions = widths::arrays(
        tech,
        n,
        meeting,
        &read.stated,
        &continued,
        &read.terminals,
        &read.rails,
        &read.terminal_pins,
        &read.tracks,
        left,
        around,
    )?;
    let landed: Vec<String> = landed.into_iter().collect();
    // Track participating pin constraints independently per conductor layer so
    // a via standing directly at an upper-layer terminal while also serving as
    // an `access()` landing from a lower-layer checked site evaluates pad
    // orientations on both layers independently.
    let direct_pin =
        n.at.as_deref()
            .filter(|at| read.terminals.contains_key(*at));
    let mut participating_pins: Vec<(&Shape, Option<Vec<Rect>>, bool)> = Vec::new();
    if let Some(at) = direct_pin
        && let Some(pin) = read.terminals.get(at)
    {
        let cover = read
            .nonrectangular_site(at)
            .map(|site| site.region.maximal_rectangles());
        participating_pins.push((pin, cover, false));
    }
    for acc in &read.graph.accesses {
        if acc.landing != n.name
            || Some(acc.pin.as_str()) == direct_pin
            || !read.pin_sites.contains_key(acc.pin.as_str())
        {
            continue;
        }
        let Some(pin) = read.terminals.get(acc.pin.as_str()) else {
            continue;
        };
        if participating_pins
            .iter()
            .any(|(existing, _, _)| existing.layer == pin.layer)
        {
            continue;
        }
        let cover = read
            .nonrectangular_site(acc.pin.as_str())
            .map(|site| site.region.maximal_rectangles());
        participating_pins.push((pin, cover, true));
    }
    let grid = i128::from(tech.grid());
    // Each way's feasible pad orientations, one cut or two along either axis:
    // evaluate each participating pin layer independently and take the
    // Cartesian product of feasible orientations across layers (usually 1 or 2,
    // at most 4 when two overlying checked sites both admit two orientations).
    let drawn_orientations = |regions: &Ordered<String, Region>| -> Result<Vec<Vec<Shape>>, Error> {
        let regions = regions_held(n, regions)?;
        pads_held(tech, n, &regions, around)?;
        let draw = |horizontal: primitives::Horizontal| -> Result<Vec<Shape>, Error> {
            pads_drawable_as(tech, n, &regions, around, &horizontal)?;
            let stack = Stack {
                horizontal,
                landed: landed.clone(),
                regions: regions.clone(),
                around: around.cloned().unwrap_or_default(),
                ..Stack::default()
            };
            Ok(shapes_of(primitives::via(
                tech, &n.bottom, &n.top, 0, 0, net, &stack,
            )?))
        };
        let pads = draw(Vec::new())?;
        if participating_pins.is_empty() {
            return Ok(vec![pads]);
        }
        let mut per_layer_turns: Vec<(&str, Vec<bool>)> = Vec::new();
        for (pin, nonrect_cover, is_access_pin) in &participating_pins {
            let turned = vec![(
                pin.layer.clone(),
                !primitives::default_horizontal(tech, &pin.layer),
            )];
            let pads_distinct = |along: &[Shape]| match (
                pad_box_on_layer(&pads, &pin.layer),
                pad_box_on_layer(along, &pin.layer),
            ) {
                (Some(a), Some(b)) => round_out_region(a, grid) != round_out_region(b, grid),
                _ => false,
            };
            let flags: Vec<bool> = match nonrect_cover {
                None => {
                    if fits_pin(&pads, pin) {
                        vec![false]
                    } else {
                        let along = draw(turned)?;
                        if fits_pin(&along, pin) {
                            if *is_access_pin && pads_distinct(&along) {
                                vec![false, true]
                            } else {
                                vec![true]
                            }
                        } else {
                            vec![false]
                        }
                    }
                }
                Some(rects) => {
                    let along = draw(turned)?;
                    let def_fits = fits_pin_region(&pads, pin, rects, grid);
                    let rot_fits = fits_pin_region(&along, pin, rects, grid);
                    let distinct = pads_distinct(&along);
                    match (def_fits, rot_fits) {
                        (true, true) if distinct => vec![false, true],
                        (false, true) if *is_access_pin && distinct => vec![false, true],
                        (true, _) => vec![false],
                        (false, true) => vec![true],
                        (false, false) => vec![false],
                    }
                }
            };
            per_layer_turns.push((pin.layer.as_str(), flags));
        }
        let mut combos: Vec<primitives::Horizontal> = vec![Vec::new()];
        for (layer, flags) in per_layer_turns {
            let mut next = Vec::with_capacity(combos.len() * flags.len());
            for combo in &combos {
                for &turn in &flags {
                    let mut entry = combo.clone();
                    if turn {
                        entry.push((
                            layer.to_string(),
                            !primitives::default_horizontal(tech, layer),
                        ));
                    }
                    next.push(entry);
                }
            }
            combos = next;
        }
        let mut out = Vec::with_capacity(combos.len());
        for combo in combos {
            if combo.is_empty() {
                out.push(pads.clone());
            } else {
                out.push(draw(combo)?);
            }
        }
        Ok(out)
    };
    let varying_layers_in = |sets: &[&[Vec<Shape>]]| -> Vec<String> {
        let mut varying = Vec::new();
        for (pin, _, _) in &participating_pins {
            let differs = sets.iter().any(|orients| {
                if orients.len() <= 1 {
                    return false;
                }
                let first =
                    pad_box_on_layer(&orients[0], &pin.layer).map(|r| round_out_region(r, grid));
                orients[1..].iter().any(|shapes| {
                    pad_box_on_layer(shapes, &pin.layer).map(|r| round_out_region(r, grid)) != first
                })
            });
            if differs {
                varying.push(pin.layer.clone());
            }
        }
        varying
    };
    let base_orients = drawn_orientations(&regions)?;
    let mut pads = base_orients[0].clone();
    if let Some((choice, mine)) = pad_sets.chosen_of.get(n.name.as_str()).cloned() {
        // Its pads for each of the kind's ways, one cut or two along either
        // axis, whatever its options, which name the ways.
        let mut way_orients: Ordered<Way, Vec<Vec<Shape>>> = Ordered::new();
        way_orients.insert(Way::One, base_orients);
        let mut inside: Ordered<Way, Option<Region>> = Ordered::new();
        inside.insert(Way::One, None);
        for axis in [Way::X, Way::Y] {
            let mut axes: Ordered<String, Way> = Ordered::new();
            for cut in &mine {
                axes.insert(cut.clone(), axis);
            }
            let at = n.at.as_deref();
            let mut squares: Ordered<String, Vec<Region>> = Ordered::new();
            if let Some(at) = at.filter(|at| padded.within.contains_key(*at)) {
                squares.insert(at.to_string(), Vec::new());
            }
            via_rows::within_two(tech, n, &read.terminals, &axes, &mut squares)?;
            let square = at
                .and_then(|at| squares.get(at))
                .and_then(|found| found.first())
                .copied();
            inside.insert(axis, square);
            let two = via_rows::two_cuts(tech, n, &regions, &axes, around)?;
            way_orients.insert(axis, drawn_orientations(&two)?);
        }
        let all_way_slices: Vec<&[Vec<Shape>]> =
            way_orients.iter().map(|(_, os)| os.as_slice()).collect();
        let varying_layers = varying_layers_in(&all_way_slices);
        let mut ways: Ordered<Way, Vec<Shape>> = Ordered::new();
        for (w, orients) in way_orients.iter() {
            if orients.len() == 1 {
                ways.insert(*w, orients[0].clone());
            } else {
                // Combine all feasible orientations on `varying_layers` into the
                // way's shape list so `open_orders` and `sides` (which take
                // `Rect::bounding` per layer) cover both default and rotated pads.
                let mut combined = orients[0].clone();
                combined.extend(
                    orients[1..]
                        .iter()
                        .flat_map(|o| o.iter().filter(|s| varying_layers.contains(&s.layer)))
                        .cloned(),
                );
                ways.insert(*w, combined);
            }
        }
        let by_option_orients: Vec<Vec<Vec<Shape>>> = choice
            .options
            .iter()
            .map(|o| way_orients.get(&way(o)).expect("a way's pads").clone())
            .collect();
        let by_option: Vec<Vec<Shape>> = by_option_orients.iter().map(|os| os[0].clone()).collect();
        let within: Vec<Option<Region>> = choice
            .options
            .iter()
            .map(|o| *inside.get(&way(o)).expect("a way's square"))
            .collect();
        pads = by_option[0].clone();
        if by_option_orients.iter().any(|os| os.len() > 1) {
            let opt_slices: Vec<&[Vec<Shape>]> =
                by_option_orients.iter().map(Vec::as_slice).collect();
            let opt_varying = varying_layers_in(&opt_slices);
            pad_sets
                .option_orientations
                .insert(n.name.clone(), by_option_orients);
            pad_sets.orient_layers.insert(n.name.clone(), opt_varying);
        }
        pad_sets.kind_pads.insert(n.name.clone(), ways);
        pad_sets.option_pads.insert(n.name.clone(), by_option);
        pad_sets.option_within.insert(n.name.clone(), within);
    } else if base_orients.len() > 1 {
        let varying = varying_layers_in(&[base_orients.as_slice()]);
        pad_sets
            .fixed_orient_pads
            .insert(n.name.clone(), base_orients);
        pad_sets.orient_layers.insert(n.name.clone(), varying);
    }
    Ok((pads, sized, regions))
}

/// Whether `pads`, a via's at `pin`, its point at the origin, fit the pin on
/// its layer, as wide and as tall as the pin or less (`fits_pin`): each of
/// its pads on the pin's layer, by its spans in i128, where a pin's edges
/// within 64 bits may span past them. Its pads on other layers aren't the
/// pin's to hold; a via with none on the pin's layer fits it. The way that a
/// pad runs is chosen by it (`via_pads`), as the window that holds the pads
/// within the pin (`window`) reads the same pads.
fn fits_pin(pads: &[Shape], pin: &Shape) -> bool {
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    let (width, height) = (
        span(pin.rect.x0, pin.rect.x1),
        span(pin.rect.y0, pin.rect.y1),
    );
    pads.iter()
        .filter(|p| p.layer == pin.layer)
        .all(|p| span(p.rect.x0, p.rect.x1) <= width && span(p.rect.y0, p.rect.y1) <= height)
}

/// Returns the valid contact-point bounds `(low_x, high_x, low_y, high_y)` for
/// footprint `fp` inside maximal rectangle `rect`, or `None` if no grid point
/// `(x, y)` relative to `(frame_at, row_at)` satisfies exact containment when
/// snapped inward to `grid`. Keeps exact equality (`dx_lo + dx_hi == 0`).
fn rect_bounds_for_footprint(
    rect: &Rect,
    fp: Region,
    frame_at: i128,
    row_at: i128,
    grid: i128,
) -> Option<(i128, i128, i128, i128)> {
    let low_x = i128::from(rect.x0) - fp.x0;
    let high_x = i128::from(rect.x1) - fp.x1;
    let low_y = i128::from(rect.y0) - fp.y0;
    let high_y = i128::from(rect.y1) - fp.y1;
    let ceil_div = |n: i128| -floor_div_wide(-n, grid);
    let dx_lo = ceil_div(low_x - frame_at);
    let dx_hi = ceil_div(frame_at - high_x);
    let dy_lo = ceil_div(low_y - row_at);
    let dy_hi = ceil_div(row_at - high_y);
    if dx_lo + dx_hi > 0 || dy_lo + dy_hi > 0 {
        return None;
    }
    Some((low_x, high_x, low_y, high_y))
}

/// Rounds `fp` outward to multiples of `grid`, matching `via_rows::choice_footprints`.
fn round_out_region(fp: Region, grid: i128) -> Region {
    Region {
        x0: floor_div_wide(fp.x0, grid) * grid,
        y0: floor_div_wide(fp.y0, grid) * grid,
        x1: -floor_div_wide(-fp.x1, grid) * grid,
        y1: -floor_div_wide(-fp.y1, grid) * grid,
    }
}

/// Bounding box of `shapes` on `layer`, or `None` if no shape lies on `layer`.
fn pad_box_on_layer(shapes: &[Shape], layer: &str) -> Option<Region> {
    shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| Region::of(&s.rect))
        .reduce(|a, b| Region {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        })
}

/// Encodes a sequence of identifier parts injectively as length-prefixed
/// tokens (`<len>:<part>` joined by `.`) so legal dotted names such as
/// `(p, a.v)` and `(p.a, v)` never collide in solver choice or binary names.
fn encoded_key(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| format!("{}:{part}", part.len()))
        .collect::<Vec<_>>()
        .join(".")
}

/// Whether every pad of `pads` on `pin.layer` fits inside at least one maximal
/// rectangle of `rects` on `grid`.
fn fits_pin_region(pads: &[Shape], pin: &Shape, rects: &[Rect], grid: i128) -> bool {
    pads.iter().filter(|p| p.layer == pin.layer).all(|p| {
        let fp = Region::of(&p.rect);
        rects
            .iter()
            .any(|r| rect_bounds_for_footprint(r, fp, 0, 0, grid).is_some())
    })
}

/// The area of `r`, exact: the product of its two spans, each below 2^64,
/// in u128, which holds every such product.
fn area(r: &Rect) -> u128 {
    let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
    span(r.x0, r.x1) * span(r.y0, r.y1)
}

/// Via `n`'s `pads` as footprints and at the nodes that hold them, by
/// option where the solve chooses its cuts, at its pin or junction and on
/// its track; and why its pads are as wide as they are, and whether a
/// landing's pad meets its pin's native area.
#[allow(clippy::too_many_arguments)]
fn via_placed<S: Solver + Clone>(
    read: &mut Read,
    pad_sets: &mut Pads,
    n: &Via,
    pads: Vec<Shape>,
    sized: Option<String>,
    stated_regions: &Ordered<String, widths::Region>,
    constraints: &mut Constraints<S>,
    footprints: &mut Vec<Footprint>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    if !stated_regions.is_empty() {
        // Its arrays' pads, which a width makes, as a conflict says.
        let across = stated_regions
            .iter()
            .map(|(_, r)| (r.x1 - r.x0).max(r.y1 - r.y0))
            .max()
            .expect("a region");
        let why = format!(
            "its cuts arrays, its pads up to {} um across by {}",
            um(across),
            widths::named(&read.graph.widths, &net)
        );
        read.widened_by.insert(n.name.clone(), why);
        if let Some(at) = n.at.as_deref()
            && let Some(terminal) = read.terminals.get(at)
            && stated_regions.iter().any(|(cut, _)| {
                tech.connects(cut)
                    .is_ok_and(|layers| layers.iter().any(|l| l == &terminal.layer))
            })
        {
            pad_sets.array_at.insert(at.to_string());
        }
    }
    if let Some(sized) = &sized {
        let mut meets = false;
        for s in pads.iter().filter(|s| s.layer == *sized) {
            let need = tech.area(sized)?;
            if need <= 0 || area(&s.rect) >= need.unsigned_abs().into() {
                meets = true;
                break;
            }
        }
        if meets {
            read.native_area.insert((alias.clone(), sized.clone()));
        }
    }
    let chosen = pad_sets.chosen_of.get(n.name.as_str()).cloned();
    let mut is_fixed_orient = false;
    if let Some((choice, _)) = &chosen {
        pad_sets
            .choice_at
            .setdefault(n.name.clone(), Vec::new)
            .push(n.name.clone());
        if let Some(at) = &n.at {
            pad_sets
                .choice_at
                .setdefault(at.clone(), Vec::new)
                .push(n.name.clone());
        }
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(n.name.as_str()).cloned() {
            let mut flat_options: Vec<Vec<Shape>> = Vec::new();
            let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(by_opt_orients.len());
            for orients in &by_opt_orients {
                let start = flat_options.len();
                flat_options.extend(orients.iter().cloned());
                ranges.push((start, orients.len()));
            }
            let (fps, variables, flat_rows) = via_rows::choice_footprints(
                &n.name,
                &net,
                &flat_options,
                &alias,
                tech.grid(),
                "pad",
            );
            let pin_prefixes: Vec<String> = pad_sets
                .orient_layers
                .get(n.name.as_str())
                .expect("orient layers")
                .iter()
                .map(|l| format!("$pad.{}.{l}.", n.name))
                .collect();
            let mut orient_rows: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(ranges.len());
            let by = option_rows
                .by
                .get_mut(choice.name.as_str())
                .expect("a choice's options");
            for (k, &(start, len)) in ranges.iter().enumerate() {
                let slice = &flat_rows[start..start + len];
                if len == 1 {
                    by[k].extend(slice[0].iter().cloned());
                } else {
                    by[k].extend(via_rows::edge_bounds(slice));
                }
                let pin_only: Vec<Vec<Wide>> = slice
                    .iter()
                    .map(|rows| {
                        rows.iter()
                            .filter(|d| {
                                pin_prefixes
                                    .iter()
                                    .any(|p| d.before.starts_with(p) || d.after.starts_with(p))
                            })
                            .cloned()
                            .collect()
                    })
                    .collect();
                orient_rows.push(pin_only);
            }
            for difference in via_rows::edge_bounds(&flat_rows) {
                add(constraints, &difference)?;
            }
            let determined_vars: Vec<String> = variables
                .into_iter()
                .filter(|var| !pin_prefixes.iter().any(|p| var.starts_with(p)))
                .collect();
            footprints.extend(fps.iter().cloned());
            pad_sets.choice_fps.insert(n.name.clone(), fps);
            pad_sets.edge_vars.insert(n.name.clone(), determined_vars);
            pad_sets
                .option_orient_rows
                .insert(n.name.clone(), orient_rows);
        } else {
            let options = pad_sets
                .option_pads
                .get(n.name.as_str())
                .expect("a via's pads by option");
            let (fps, variables, rows) =
                via_rows::choice_footprints(&n.name, &net, options, &alias, tech.grid(), "pad");
            let by = option_rows
                .by
                .get_mut(choice.name.as_str())
                .expect("a choice's options");
            for (k, differences) in rows.iter().enumerate() {
                by[k].extend(differences.iter().cloned());
            }
            for difference in via_rows::edge_bounds(&rows) {
                add(constraints, &difference)?;
            }
            footprints.extend(fps.iter().cloned());
            pad_sets.choice_fps.insert(n.name.clone(), fps);
            pad_sets.edge_vars.insert(n.name.clone(), variables);
        }
    } else if let Some(orients) = pad_sets.fixed_orient_pads.get(n.name.as_str()).cloned() {
        is_fixed_orient = true;
        pad_sets
            .fixed_orient_at
            .setdefault(n.name.clone(), Vec::new)
            .push(n.name.clone());
        if let Some(at) = &n.at {
            pad_sets
                .fixed_orient_at
                .setdefault(at.clone(), Vec::new)
                .push(n.name.clone());
        }
        let (fps, _, rows) =
            via_rows::choice_footprints(&n.name, &net, &orients, &alias, tech.grid(), "pad");
        for difference in via_rows::edge_bounds(&rows) {
            add(constraints, &difference)?;
        }
        footprints.extend(fps.iter().cloned());
        pad_sets.fixed_orient_fps.insert(n.name.clone(), fps);
        pad_sets.fixed_orient_rows.insert(n.name.clone(), rows);
    } else {
        let joins = BTreeSet::from([alias.clone()]);
        footprints.extend(
            pads.iter()
                .map(|s| placing::at(&n.name, &n.name, s, joins.clone())),
        );
    }
    let of_choice = chosen.is_some();
    for s in &pads {
        pad_sets.push_marked(&n.name, s.clone(), of_choice, is_fixed_orient);
    }
    if let Some(at) = &n.at {
        for axis in ["x", "y"] {
            constraints.equal(
                &format!("{}.{axis}", n.name),
                &format!("{at}.{axis}"),
                &format!("{} at {at}", n.name),
                &names(&[&n.name, at]),
                "",
            )?;
        }
        let layers = read.layers.get(at.as_str()).expect("a node's metals");
        for s in pads.iter().filter(|s| layers.contains(&s.layer)) {
            pad_sets.push_marked(at, s.clone(), of_choice, is_fixed_orient);
        }
    }
    if n.on.as_option().is_some() {
        // On the track's line, at or between its ends' x, the left one
        // first along the track's run.
        let Track {
            ends: (first, last),
            ..
        } = of(&read.tracks, &n.name);
        constraints.equal(
            &format!("{}.y", n.name),
            &format!("{first}.y"),
            &format!("{}: on the track of {first} and {last}", n.name),
            &names(&[&n.name, first]),
            "",
        )?;
        for (low, high, word) in [
            (first, &n.name, format!("no further left than {first}")),
            (&n.name, last, format!("no further right than {last}")),
        ] {
            let end = if low == first { first } else { last };
            constraints.add(
                &format!("{low}.x"),
                &format!("{high}.x"),
                0,
                &format!("{}: on its track, {word}", n.name),
                &names(&[&n.name, end]),
                "",
            )?;
        }
    }
    Ok(())
}

/// Whether `n` is a legacy bottom-layer track landing between two vias on
/// `layer`: `Via.on` with its track on `n.bottom` and both track ends vias,
/// where the endpoint vias already hold the track ends' end-pad rooms. Top-layer
/// landings and landings whose track ends include a junction or boundary can
/// sit at a qualifying narrow track end with no other via holding it, so they
/// reserve end-pad room on their track's layer.
fn legacy_bottom_landing(read: &Read, n: &Via, layer: &str) -> bool {
    let Some(on) = n.on.as_option() else {
        return false;
    };
    if landing_layer(n) != Some(layer) || layer != n.bottom {
        return false;
    }
    [&on.first, &on.second].into_iter().all(|end| {
        matches!(
            read.nodes
                .get(end.as_str())
                .and_then(|node| node.kind.as_ref()),
            Some(Kind::Via(_))
        )
    })
}

/// The metals of via `n`'s stack on which it keeps the room of its end
/// pads, bottom up (`room_metals`; decisions/routing.md, "The lowering
/// keeps the room of the end pad ..."): a metal above the PDK's first,
/// which a cut of the via's stack names for the end-pad guideline
/// (`Tech::end_pad_reach`) and the block's `no_end_pads` statements leave
/// (`Read::releases_end_pads`); none of a legacy bottom-layer track between
/// two vias (`legacy_bottom_landing`), nor the metal of the pin or the rail
/// that it stands at, where the line goes on as native metal.
fn room_metals(read: &Read, n: &Via) -> Result<Vec<String>, Error> {
    let tech = read.tech;
    let Some(first) = tech.pdk().layout.metals.first() else {
        return Ok(Vec::new());
    };
    let cuts = &tech.pdk().layout.cuts;
    let net = of(&read.nets, &n.name);
    let at_layer = n.at.as_deref().and_then(|at| {
        read.terminals
            .get(at)
            .map(|t| t.layer.clone())
            .or_else(|| read.rails.contains(at).then(|| n.bottom.clone()))
    });
    let mut layers: Vec<String> = Vec::new();
    for index in tech.stack(&n.bottom, &n.top)? {
        let cut = &cuts[index];
        for layer in cut.below.iter().chain([&cut.above]) {
            if layers.contains(layer)
                || layer == first
                || !tech.is_metal(layer)
                || tech.end_pad_reach(layer, &cut.name)?.is_none()
            {
                continue;
            }
            layers.push(layer.clone());
        }
    }
    Ok(layers
        .into_iter()
        .filter(|layer| {
            !(read.releases_end_pads(&n.name, net, layer)
                || legacy_bottom_landing(read, n, layer)
                || at_layer.as_ref() == Some(layer))
        })
        .collect())
}

/// The wires that leave via `n`, by each metal of its stack on which it
/// keeps the room of its end pads (`room_metals`), bottom up, as the IR
/// states them before the solve (`leaving`; decisions/routing.md, "The
/// lowering keeps the room of the end pad ..."), each with one or more
/// configurations of leaving wires: one configuration of the wires that meet
/// the via's point there (none where none do, as the via's pads may be a line
/// of their own); or, where the via lands on a track on that layer
/// (`landing_layer`), one configuration per track end where the via may stand,
/// with the track's wire leaving that end along the run.
fn leaving(
    read: &Read,
    pad_sets: &Pads,
    n: &Via,
) -> Result<Ordered<String, Vec<Vec<Leaving>>>, Error> {
    let tech = read.tech;
    let mut found: Ordered<String, Vec<Vec<Leaving>>> = Ordered::new();
    let point = of(&read.alias, &n.name);
    for layer in room_metals(read, n)? {
        let least = tech.width(&layer)?;
        let mut wires = Vec::new();
        for s in read.incident.get(point.as_str()).into_iter().flatten() {
            if s.layer != layer {
                continue;
            }
            let (far, open) = reached(read, pad_sets, &layer, point, s)?;
            wires.push(Leaving {
                along: if horizontal(s) { Way::X } else { Way::Y },
                forward: away(read, s, point),
                width: if s.width == 0 { least } else { s.width },
                far,
                open,
            });
        }
        if landing_layer(n) != Some(layer.as_str()) {
            found.insert(layer, vec![wires]);
            continue;
        }
        let track = of(&read.tracks, &n.name);
        let mut configs: Vec<Vec<Leaving>> = Vec::new();
        match &track.run {
            Some(run) => {
                let first_pt = of(&read.alias, &track.ends.0);
                let last_pt = of(&read.alias, &track.ends.1);
                let mut add_horiz =
                    |at_pt: &str, seg: &Segment, forward: bool| -> Result<(), Error> {
                        let mut cfg = wires.clone();
                        let (far, open) = reached(read, pad_sets, &layer, at_pt, seg)?;
                        cfg.push(Leaving {
                            along: Way::X,
                            forward,
                            width: if seg.width == 0 { least } else { seg.width },
                            far,
                            open,
                        });
                        configs.push(cfg);
                        Ok(())
                    };
                if let Some(s_right) = run.iter().find(|s| of(&read.alias, &s.start) == first_pt) {
                    add_horiz(first_pt, s_right, true)?;
                }
                if let Some(s_left) = run.iter().find(|s| of(&read.alias, &s.end) == last_pt) {
                    add_horiz(last_pt, s_left, false)?;
                }
                // Check perpendicular branches at every vertex of the track
                // span (both track ends and every interior junction), as the
                // landing may stand at any vertex along its track.
                let along: Vec<&str> = std::iter::once(of(&read.alias, &run[0].start).as_str())
                    .chain(run.iter().map(|s| of(&read.alias, &s.end).as_str()))
                    .collect();
                let lo = along
                    .iter()
                    .position(|&p| p == first_pt.as_str())
                    .unwrap_or(0);
                let hi = along
                    .iter()
                    .position(|&p| p == last_pt.as_str())
                    .unwrap_or(along.len().saturating_sub(1));
                let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                for &v_pt in &along[lo..=hi] {
                    for w in read.incident.get(v_pt).into_iter().flatten() {
                        if w.layer != layer || horizontal(w) {
                            continue;
                        }
                        // Evaluate each perpendicular branch one-sided so a
                        // short opposite stub at the same vertex cannot mask a
                        // long branch's G13 end-pad reservation.
                        let mut cfg = wires.clone();
                        let (far, open) = reached(read, pad_sets, &layer, v_pt, w)?;
                        cfg.push(Leaving {
                            along: Way::Y,
                            forward: away(read, w, v_pt),
                            width: if w.width == 0 { least } else { w.width },
                            far,
                            open,
                        });
                        configs.push(cfg);
                    }
                }
                if configs.is_empty() {
                    configs.push(wires);
                }
            }
            None => {
                let end_pt = of(&read.alias, &track.ends.0);
                let mut cfg = wires;
                for s in read.incident.get(end_pt.as_str()).into_iter().flatten() {
                    if s.layer != layer {
                        continue;
                    }
                    let (far, open) = reached(read, pad_sets, &layer, end_pt, s)?;
                    cfg.push(Leaving {
                        along: if horizontal(s) { Way::X } else { Way::Y },
                        forward: away(read, s, end_pt),
                        width: if s.width == 0 { least } else { s.width },
                        far,
                        open,
                    });
                }
                configs.push(cfg);
            }
        }
        found.insert(layer, configs);
    }
    Ok(found)
}

/// Whether segment `s`, which meets `point`, leaves it forward, right or
/// up: its direction from its start, the other way where it ends there.
fn away(read: &Read, s: &Segment, point: &str) -> bool {
    let forward = matches!(
        s.direction.as_known(),
        Some(Direction::RIGHT | Direction::UP)
    );
    if of(&read.alias, &s.start) == point {
        forward
    } else {
        !forward
    }
}

/// The routing on `layer` that wire `s`, which leaves `point`, leads to,
/// along its line from its other end on (`reached`;
/// decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."), as metal that may stand at G13's far station wherever the
/// solve sets it: the spans across the line, about the line, of each wire
/// at its points, as G13 widens it where it is the least wide, one that
/// turns off it as it is drawn past its point by half its width, and of
/// each pad on the layer of each via at its points, in every way and
/// option of its cuts, and of a pin's metal on the layer at its points,
/// which holds the line, as far either side as it is wide; and whether
/// metal of its own may reach any distance below and above the line
/// (`open`): a wire that turns off it, that way, or a rail's or a track's
/// native metal on the layer at its points, either way.
#[allow(clippy::type_complexity)]
fn reached(
    read: &Read,
    pad_sets: &Pads,
    layer: &str,
    point: &str,
    s: &Segment,
) -> Result<(Vec<(i64, i64)>, (bool, bool)), Error> {
    let tech = read.tech;
    let least = tech.width(layer)?;
    let relaxed = tech.relaxed_width(layer)?.unwrap_or(least);
    let along_x = horizontal(s);
    let forward = away(read, s, point);
    let width = |w: &Segment| -> i64 {
        let drawn = if w.width == 0 { least } else { w.width };
        if drawn == least { relaxed } else { drawn }
    };
    let span = |r: &Rect| -> (i64, i64) { if along_x { (r.y0, r.y1) } else { (r.x0, r.x1) } };
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let mut open = (false, false);
    let mut came = s;
    let mut from = point.to_string();
    let mut visited: BTreeSet<String> = BTreeSet::from([from.clone()]);
    loop {
        let start = of(&read.alias, &came.start);
        let at = if *start == from {
            of(&read.alias, &came.end).clone()
        } else {
            start.clone()
        };
        if !visited.insert(at.clone()) {
            break;
        }
        for n in &read.graph.nodes {
            let name = proofs::name(n);
            if *of(&read.alias, name) != at {
                continue;
            }
            match &n.kind {
                Some(Kind::Via(v)) => {
                    let mut shapes: Vec<&Shape> = Vec::new();
                    shapes.extend(pad_sets.own.get(name).into_iter().flatten());
                    shapes.extend(
                        pad_sets
                            .option_pads
                            .get(name)
                            .into_iter()
                            .flatten()
                            .flatten(),
                    );
                    shapes.extend(
                        pad_sets
                            .option_orientations
                            .get(name)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .flatten(),
                    );
                    shapes.extend(
                        pad_sets
                            .fixed_orient_pads
                            .get(name)
                            .into_iter()
                            .flatten()
                            .flatten(),
                    );
                    for p in shapes.into_iter().filter(|p| p.layer == layer) {
                        let found = span(&p.rect);
                        if !spans.contains(&found) {
                            spans.push(found);
                        }
                    }
                    if landing_layer(v) == Some(layer) {
                        open = (true, true);
                    }
                }
                Some(Kind::Pin(_)) => {
                    // A pin's metal holds the line through its point, so it
                    // stands across the line within its width either side:
                    // at its two furthest, as each between stands within.
                    if let Some(t) = read.terminals.get(name).filter(|t| t.layer == layer) {
                        let (low, high) = span(&t.rect);
                        let width = high - low;
                        for found in [(-width, 0), (0, width)] {
                            if !spans.contains(&found) {
                                spans.push(found);
                            }
                        }
                    } else if read.rails.contains(name) {
                        open = (true, true);
                    }
                }
                _ => {}
            }
        }
        let mut next: Option<&Segment> = None;
        for w in read.incident.get(at.as_str()).into_iter().flatten() {
            if w.layer != layer || w.name == came.name {
                continue;
            }
            // A wire's span about the line, as it is drawn past its point by
            // half its width: one that turns off reaches the other side so.
            let found = about_line(width(w));
            if !spans.contains(&found) {
                spans.push(found);
            }
            if horizontal(w) == along_x {
                if away(read, w, &at) == forward {
                    next = Some(w);
                }
            } else if away(read, w, &at) {
                open.1 = true;
            } else {
                open.0 = true;
            }
        }
        let Some(w) = next else {
            break;
        };
        came = w;
        from = at;
    }
    Ok((spans, open))
}

/// A span `width` wide about the line, its extra nanometer high, as a wire
/// about its point is drawn.
fn about_line(width: i64) -> (i64, i64) {
    (-width.div_euclid(2), width - width.div_euclid(2))
}

/// Via `n`'s rooms of its end pads at its pads `pads` about its point, by
/// the metals that `ends` holds, with the wires that leave it there
/// (`via_rows::end_room`), in their order.
fn rooms_at(
    tech: &Tech,
    n: &Via,
    pads: &[Shape],
    ends: &Ordered<String, Vec<Vec<Leaving>>>,
) -> Result<Ordered<String, Shape>, Error> {
    let mut found = Ordered::new();
    for (layer, configs) in ends.iter() {
        let mut rects: Vec<Rect> = Vec::new();
        let mut net = String::new();
        for at in configs {
            if let Some(room) = via_rows::end_room(tech, n, pads, layer, at)? {
                net = room.net;
                rects.push(room.rect);
            }
        }
        if let Some(bounds) = Rect::bounding(rects) {
            found.insert(layer.clone(), Shape::new(layer, bounds, &net));
        }
    }
    Ok(found)
}

/// Via `n`'s rooms of its end pads (`Pads::end_rooms`), where G13 would draw
/// a pad at its cuts (`leaving`): its pads' at each metal where they have one;
/// of a via whose cuts the solve chooses (`choice`), each way's and each
/// option's, a metal that some way's pads have room on having it in every
/// way, its pads' box there where that way's have none, as footprints
/// whose edges are the solve's where the options differ
/// (`via_rows::choice_footprints`), each option's rows held where it takes
/// that option and the least of them in every pass, as its pads' are. In
/// the draw pass, the rooms that the decide pass read at the option that it
/// took (`held`, by via, none where it read none), which read the routing
/// that the via's wires lead to at every option of its cuts, where the draw
/// pass's choices have one each (`reached`), so that its rooms are the
/// decide pass's (docs/proposals/done/lowering_objective.md, "One derivation").
#[allow(clippy::too_many_arguments)]
fn end_rooms<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    pads: &[Shape],
    choice: Option<&CutChoice>,
    held: Option<&Ordered<String, Vec<Shape>>>,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    let joins = BTreeSet::from([alias.clone()]);
    let fixed = |pad_sets: &mut Pads, shapes: Vec<Shape>| {
        if !shapes.is_empty() {
            let fps = shapes
                .iter()
                .map(|s| placing::at(&n.name, &n.name, s, joins.clone()))
                .collect();
            pad_sets.end_rooms.insert(n.name.clone(), fps);
            pad_sets.room_shapes.insert(n.name.clone(), shapes);
            rooms_stand(pad_sets, n);
        }
    };
    if let Some(held) = held {
        let shapes = held.get(n.name.as_str()).cloned().unwrap_or_default();
        match choice {
            None => fixed(pad_sets, shapes),
            Some(choice) if !shapes.is_empty() => {
                let by_option = vec![shapes; choice.options.len()];
                chosen_rooms(
                    read,
                    pad_sets,
                    n,
                    choice,
                    by_option,
                    constraints,
                    option_rows,
                )?;
            }
            Some(_) => {}
        }
        return Ok(());
    }
    let ends = leaving(read, pad_sets, n)?;
    if ends.is_empty() {
        return Ok(());
    }
    let Some(choice) = choice else {
        let rooms = rooms_at(tech, n, pads, &ends)?;
        fixed(pad_sets, rooms.iter().map(|(_, s)| s.clone()).collect());
        return Ok(());
    };
    let ways = of(&pad_sets.kind_pads, &n.name).clone();
    let mut by_way: Ordered<Way, Ordered<String, Shape>> = Ordered::new();
    let mut layers: Vec<String> = Vec::new();
    for (way, shapes) in ways.iter() {
        let rooms = rooms_at(tech, n, shapes, &ends)?;
        for (layer, _) in rooms.iter() {
            if !layers.contains(layer) {
                layers.push(layer.clone());
            }
        }
        by_way.insert(*way, rooms);
    }
    if layers.is_empty() {
        return Ok(());
    }
    let mut room_ways: Ordered<Way, Vec<Shape>> = Ordered::new();
    for (way, rooms) in by_way.iter() {
        let shapes = of_way(&ways, *way);
        let mut held = Vec::new();
        for layer in &layers {
            let room = match rooms.get(layer.as_str()) {
                Some(room) => room.clone(),
                None => {
                    let bounds =
                        Rect::bounding(shapes.iter().filter(|s| s.layer == *layer).map(|s| s.rect))
                            .expect("a way's pads on a metal of the via's stack");
                    Shape::new(layer, bounds, &net)
                }
            };
            held.push(room);
        }
        room_ways.insert(*way, held);
    }
    let by_option: Vec<Vec<Shape>> = choice
        .options
        .iter()
        .map(|o| of_way(&room_ways, way(o)).clone())
        .collect();
    pad_sets.room_ways.insert(n.name.clone(), room_ways);
    chosen_rooms(
        read,
        pad_sets,
        n,
        choice,
        by_option,
        constraints,
        option_rows,
    )
}

/// The rooms of the end pads of via `n`, whose cuts the solve chooses by
/// `choice`, by its options (`by_option`, each its rooms about its point)
/// (`chosen_rooms`): footprints whose edges are the solve's where the
/// options differ (`via_rows::choice_footprints`), each option's rows held
/// where it takes that option and the least of them in every pass.
fn chosen_rooms<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    choice: &CutChoice,
    by_option: Vec<Vec<Shape>>,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    let (fps, _, rows) =
        via_rows::choice_footprints(&n.name, &net, &by_option, &alias, read.tech.grid(), "room");
    let by = option_rows
        .by
        .get_mut(choice.name.as_str())
        .expect("a choice's options");
    for (k, differences) in rows.iter().enumerate() {
        by[k].extend(differences.iter().cloned());
    }
    for difference in via_rows::edge_bounds(&rows) {
        add(constraints, &difference)?;
    }
    pad_sets.end_rooms.insert(n.name.clone(), fps);
    pad_sets.room_options.insert(n.name.clone(), by_option);
    rooms_stand(pad_sets, n);
    Ok(())
}

/// Via `n`'s rooms stand at the via and at its pin or junction
/// (`Pads::room_at`).
fn rooms_stand(pad_sets: &mut Pads, n: &Via) {
    for node in std::iter::once(&n.name).chain(&n.at) {
        pad_sets
            .room_at
            .setdefault(node.clone(), Vec::new)
            .push(n.name.clone());
    }
}

/// `ways`' shapes of `way`. Panics where it lacks it: a via whose cuts the
/// solve chooses has its pads for each of the kind's ways.
fn of_way(ways: &Ordered<Way, Vec<Shape>>, way: Way) -> &Vec<Shape> {
    ways.get(&way).expect("a way's pads")
}

/// The point at which via `n` stands, as the IR states it, for the vias
/// stacked on it (`stack_point`): its own, or its pin's or junction's
/// (`Read.alias`); of a landing on a track of one via (`Track.run` None),
/// that via's point, so that a chain of such landings, each on the one
/// below, stands at the point of the first via that is none; and of a
/// landing on a track of several vias, which stands wherever between its
/// ends the solve sets it, its own, which the landings on it stand at. A
/// chain that comes back to a via stands at that via, as nothing below it
/// is its point.
fn stack_point<'a>(read: &'a Read, n: &'a Via) -> &'a str {
    let mut at = n.name.as_str();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    while seen.insert(at) {
        let Some(track) = read.tracks.get(at) else {
            return of(&read.alias, at);
        };
        if track.run.is_some() {
            return at;
        }
        at = &track.ends.0;
    }
    at
}

/// The crossed stacks that the rooms of the vias' end pads hold
/// (`crossed_stacks`; decisions/routing.md, "The lowering keeps the room
/// of the end pad ..."): of two vias of one net that the IR stands at one
/// point (`stack_point`), a chain of landings each on the one below at its
/// first via's, the one's top the other's bottom, a metal on
/// which either keeps its room (`room_metals`), each a choice of its own
/// at its cut next to the metal, each pick of the lower's two cuts along
/// one axis and the upper's along the other barred: their pads would cross
/// on the metal, where G13 can pad the ends of neither line, as a same-net
/// corner neck or the same room that two pads want. A choice of one option
/// is barred so too, as a pick of the other's options, and two that the
/// statements give crossed are refused (`via_rows::joint_rows`), each
/// barred pick naming the statement that would release the rooms, every
/// via's that keeps one there. Two vias of one choice take their cuts
/// alike, and no cross; nor does a via whose cut next to the metal the
/// solve doesn't choose, whose one cut's pad is no line.
fn crossed_stacks(
    read: &Read,
    pad_sets: &Pads,
    vias: &[Via],
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let cuts = &tech.pdk().layout.cuts;
    for lower in vias {
        let point = stack_point(read, lower);
        let Some((low_choice, low_cuts)) = pad_sets.chosen_of.get(lower.name.as_str()) else {
            continue;
        };
        let metal = &lower.top;
        let net = of(&read.nets, &lower.name);
        // A via's stack has a cut: the reading refuses a via whose layers
        // aren't ordered.
        let below = &cuts[*tech
            .stack(&lower.bottom, &lower.top)?
            .last()
            .expect("a cut")]
        .name;
        if !low_cuts.contains(below) {
            continue;
        }
        for upper in vias {
            if upper.bottom != *metal
                || of(&read.nets, &upper.name) != net
                || stack_point(read, upper) != point
            {
                continue;
            }
            let Some((up_choice, up_cuts)) = pad_sets.chosen_of.get(upper.name.as_str()) else {
                continue;
            };
            let above = &cuts[*tech
                .stack(&upper.bottom, &upper.top)?
                .first()
                .expect("a cut")]
            .name;
            if up_choice.name == low_choice.name || !up_cuts.contains(above) {
                continue;
            }
            let mut keeping: Vec<&str> = Vec::new();
            for v in [lower, upper] {
                if room_metals(read, v)?.contains(metal) {
                    keeping.push(&v.name);
                }
            }
            if keeping.is_empty() {
                continue;
            }
            let why = format!(
                "{} and {}, stacked at one point, take their cuts along one axis on {metal}, as \
                 two along x and two along y would cross there, where G13 pads the ends of \
                 neither line, keeping the rooms of their end pads, which {} would release",
                lower.name,
                upper.name,
                graph_rows::releasing(net, metal, &keeping)
            );
            let at = |option: &[(String, Way)], cut: &str| -> Way {
                option
                    .iter()
                    .find(|(c, _)| c == cut)
                    .map_or_else(|| way(option), |(_, w)| *w)
            };
            for (kl, low) in low_choice.options.iter().enumerate() {
                for (ku, up) in up_choice.options.iter().enumerate() {
                    let ways = (at(low, below), at(up, above));
                    if matches!(ways, (Way::X, Way::Y) | (Way::Y, Way::X)) {
                        option_rows.drop(
                            &vec![(low_choice.name.clone(), kl), (up_choice.name.clone(), ku)],
                            &why,
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

/// Why each point at the end of a wire of a stated width is as wide as it
/// is, where nothing else says (`read.widened_by`).
fn ends_widened(read: &mut Read) {
    if read.stated.is_empty() {
        return;
    }
    for n in &read.graph.nodes {
        let name = proofs::name(n);
        if matches!(n.kind, Some(Kind::Pin(_))) || read.widened_by.contains_key(name) {
            continue;
        }
        let point = of(&read.alias, name);
        let widest = read
            .graph
            .segments
            .iter()
            .filter(|s| {
                read.stated.contains(&s.name)
                    && (of(&read.alias, &s.start) == point || of(&read.alias, &s.end) == point)
            })
            .map(|s| s.width)
            .max();
        if let Some(widest) = widest {
            let why = format!(
                "at the end of a wire {} um wide by {}",
                um(widest.into()),
                widths::named(&read.graph.widths, of(&read.nets, name))
            );
            read.widened_by.insert(name.to_string(), why);
        }
    }
}

/// Each segment's relations, along and across, its length in the
/// objective, its pads at its ends (`pad_sets.caps`) and its footprint.
fn segment_footprints<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    constraints: &mut Constraints<S>,
    footprints: &mut Vec<Footprint>,
) -> Result<(), Error> {
    let tech = read.tech;
    for s in &read.graph.segments {
        let wide = placing::wide(tech, s.width, &s.layer)?;
        let half = floor_div_wide(wide, 2);
        let (along, across) = if horizontal(s) {
            ("x", "y")
        } else {
            ("y", "x")
        };
        let towards = direction(s);
        constraints.equal(
            &format!("{}.{across}", s.start),
            &format!("{}.{across}", s.end),
            &format!("{}: {towards} alignment", s.name),
            &names(&[&s.name]),
            "",
        )?;
        let (before, after) = if matches!(towards, "right" | "up") {
            (&s.start, &s.end)
        } else {
            (&s.end, &s.start)
        };
        constraints.add(
            &format!("{before}.{along}"),
            &format!("{after}.{along}"),
            tech.grid().into(),
            &format!("{}: positive {towards} length", s.name),
            &names(&[&s.name]),
            "",
        )?;
        // A wire to a boundary is as long as the edge makes it, and a wire
        // to a reaching end as long as its counterparts make it.
        let held = |n: &str| read.boundaries.contains_key(n) || read.reaching.contains_key(n);
        if !held(&s.start) && !held(&s.end) {
            for (endpoint, coefficient) in [(after, 1), (before, -1)] {
                let variable = format!("{endpoint}.{along}");
                let was = constraints
                    .objective
                    .get(variable.as_str())
                    .copied()
                    .unwrap_or(0);
                constraints.objective.insert(variable, was + coefficient);
            }
        }
        let net = of(&read.nets, &s.start);
        let edge = |v: i128| i64::try_from(v).expect("a wire's half of 64 bits");
        let square = Rect::checked(edge(-half), edge(-half), edge(half), edge(half))
            .unwrap_or_else(|e| panic!("{e}"));
        for end in [&s.start, &s.end] {
            let cap = Shape::new(&s.layer, square, net);
            pad_sets.push(end, cap.clone(), false);
            if let Some(Kind::Via(via)) = &of(&read.nodes, end).kind
                && let Some(at) = &via.at
            {
                pad_sets.push(at, cap, false);
            }
        }
        let joins = BTreeSet::from([
            of(&read.alias, &s.start).clone(),
            of(&read.alias, &s.end).clone(),
        ]);
        let (x0, y0, x1, y1) = if horizontal(s) {
            (
                Expr::new(&format!("{before}.x"), -half),
                Expr::new(&format!("{}.y", s.start), -half),
                Expr::new(&format!("{after}.x"), half),
                Expr::new(&format!("{}.y", s.start), half),
            )
        } else {
            (
                Expr::new(&format!("{}.x", s.start), -half),
                Expr::new(&format!("{before}.y"), -half),
                Expr::new(&format!("{}.x", s.start), half),
                Expr::new(&format!("{after}.y"), half),
            )
        };
        footprints.push(Footprint {
            owner: s.name.clone(),
            layer: s.layer.clone(),
            net: net.clone(),
            x0,
            y0,
            x1,
            y1,
            joins,
            of: Vec::new(),
        });
    }
    Ok(())
}

/// What a run's least length depends on: its layer, whether it runs along
/// x, its width, and the rectangles on its layer of the pads before and
/// after it.
type RunKey = (String, bool, i128, Vec<Rect>, Vec<Rect>);

/// How long `run` must be between the pads `before` and `after` it
/// (`graph_rows::least_length`), held in `least_lengths` by what it
/// depends on.
fn run_length(
    tech: &Tech,
    least_lengths: &mut HashMap<RunKey, i128>,
    run: &Segment,
    before: &[Shape],
    after: &[Shape],
    wide: i128,
) -> Result<i128, Error> {
    let on = |pads: &[Shape]| -> Vec<Rect> {
        pads.iter()
            .filter(|s| s.layer == run.layer)
            .map(|s| s.rect)
            .collect()
    };
    let key = (
        run.layer.clone(),
        horizontal(run),
        wide,
        on(before),
        on(after),
    );
    if let Some(&found) = least_lengths.get(&key) {
        return Ok(found);
    }
    let found = graph_rows::least_length(tech, run, before, after, wide)?;
    least_lengths.insert(key, found);
    Ok(found)
}

/// What the straight runs give the assembly (`Runs`): the footprints with
/// each run's segments as one, each segment's own, the wires' far ends past
/// the runs' free ends (`OverhangEnd`), in the runs' order, and the runs
/// whose least length waits on their copper groups (`Waived`).
struct Runs {
    physical: Vec<Footprint>,
    local_segments: Ordered<String, Footprint>,
    overhangs: Vec<OverhangEnd>,
    waived: Vec<Waived>,
    /// Straight runs that carry an independent minimum-area guarantee
    /// (`run_least` or native metal meeting the layer's area): excludes
    /// `area_waived` runs.
    area_backed: BTreeSet<usize>,
}

/// A straight run of which a copper group's `area_waived` names a segment
/// (`Waived`): by its place among the reading's runs, held a grid step long
/// between its far ends, `from` and `to`, until its groups grant it the
/// area of their other metal (`copper_groups`), or else as long as its own
/// pads' area needs (`run_least`); and whether its wire stands past either
/// end's point (`overhung`).
struct Waived {
    run: usize,
    from: String,
    to: String,
    overhung: (bool, bool),
}

/// The points that a straight run's segments run between, before and
/// after it along it, the run's first segment's start and its last's end,
/// as a run's segments run right or up; and the axis along it.
fn run_ends(run: &[Segment]) -> (&str, &str, &'static str) {
    let (first, last) = (&run[0], &run[run.len() - 1]);
    let along = if horizontal(first) { "x" } else { "y" };
    if matches!(direction(first), "right" | "up") {
        (&first.start, &last.end, along)
    } else {
        (&last.end, &first.start, along)
    }
}

/// The names of a straight run's segments, in their order along it, and
/// the reason by which the solve holds it as long as its area needs.
fn run_named(run: &[Segment]) -> (Vec<String>, String) {
    let names: Vec<String> = run.iter().map(|s| s.name.clone()).collect();
    let area = format!("run of {}: minimum area", names.join(", "));
    (names, area)
}

/// Hold `run` as long between `from` and `to`, its far ends' variables
/// along it, as the area of its metal with its ends' pads needs
/// (`run_least`), by option where the solve chooses its pads
/// (`site_picks`), which that option holds, and at least the least of
/// them, which any does: between its ends' points as `run_length` finds
/// it, or, where its wire may stand past either (`overhung`, its low end
/// and its high end), between its far ends as
/// `graph_rows::least_overhung_length` does.
#[allow(clippy::too_many_arguments)]
fn run_least<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    least_lengths: &mut HashMap<RunKey, i128>,
    run: &[Segment],
    (from, to): (&str, &str),
    overhung: (bool, bool),
) -> Result<(), Error> {
    let tech = read.tech;
    let first = &run[0];
    let wide = placing::wide(tech, first.width, &first.layer)?;
    let (before, after, _) = run_ends(run);
    let (run_names, area) = run_named(run);
    let mut length = |before: &[Shape], after: &[Shape]| -> Result<i128, Error> {
        if overhung.0 || overhung.1 {
            Ok(graph_rows::least_overhung_length(
                tech, first, before, after, wide, overhung,
            )?)
        } else {
            run_length(tech, least_lengths, first, before, after, wide)
        }
    };
    let ending = pad_sets.choices_at(&[before, after]);
    let least_run = if !ending.is_empty() {
        let picks = via_rows::site_picks(&ending, &area, true)?;
        let mut lengths = Vec::new();
        for p in &picks {
            lengths.push(length(
                &pad_sets.caps_of(before, p),
                &pad_sets.caps_of(after, p),
            )?);
        }
        let mut least: Option<i128> = None;
        for p in via_rows::free_picks(&ending, &area)? {
            let found = length(&pad_sets.caps_of(before, &p), &pad_sets.caps_of(after, &p))?;
            least = Some(least.map_or(found, |l| l.min(found)));
        }
        let run_refs: Vec<&str> = run_names.iter().map(String::as_str).collect();
        for (pick, length) in picks.iter().zip(lengths) {
            option_rows
                .of(pick)
                .push(Wide::new(from, to, length, &area, &run_refs));
        }
        // Every group gives a free pick at least, so `least` is set.
        least.expect("a free pick")
    } else {
        length(of(&pad_sets.caps, before), of(&pad_sets.caps, after))?
    };
    constraints.add(from, to, least_run, &area, &run_names, "")?;
    Ok(())
}

/// The wire's far end past `node`, the point of a free end of the straight
/// run that `segment` ends on `along`, its `high` end where set, as the
/// solve's variable of its own (`overhang_end`; graph.proto's
/// `Segment.start_overhang`, `end_overhang`): past the point at least as far
/// as the pads at it reach past the wire's half width along it
/// (`graph_rows::pad_reach`), by option where the solve chooses their cuts
/// (`site_picks`), which that option holds, and the least of them, which
/// any does, so that the wire adds no metal past the pads until the area
/// asks it; at most that and what the layer's minimum area asks of the wire
/// alone (`graph_rows::most_overhang`) past the point; each a difference
/// that names the run's segments; and in the wire length twice, so that the
/// solve stands the run's own ends apart before it stands its wire past
/// them and keeps it at the pads' reach where nothing asks it past; and
/// among the ties after the nodes'.
#[allow(clippy::too_many_arguments)]
fn overhang_end<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    run_names: &[String],
    segment: &Segment,
    node: &str,
    along: &'static str,
    high: bool,
    wide: i128,
) -> Result<OverhangEnd, Error> {
    let tech = read.tech;
    let variable = format!(
        "$overhang.{}.{}",
        segment.name,
        if high { "high" } else { "low" }
    );
    let point = format!("{node}.{along}");
    // The far end at least `by` past the point, as a difference.
    let past = |by: i128, reason: &str| -> Wide {
        let names: Vec<&str> = run_names.iter().map(String::as_str).collect();
        if high {
            Wide::new(&point, &variable, by, reason, &names)
        } else {
            Wide::new(&variable, &point, by, reason, &names)
        }
    };
    let way = if high { "beyond" } else { "before" };
    let reaching = format!(
        "{}: its wire's far end {way} {node} along {along} as far as its pads there reach",
        segment.name
    );
    let reach =
        |pads: &[Shape]| graph_rows::pad_reach(pads, &segment.layer, along == "x", high, wide);
    let choices = pad_sets.choices_at(&[node]);
    let most_reach = if choices.is_empty() {
        let found = reach(of(&pad_sets.caps, node));
        add(constraints, &past(found, &reaching))?;
        found
    } else {
        let mut most = 0;
        for pick in via_rows::site_picks(&choices, &reaching, true)? {
            let found = reach(&pad_sets.caps_of(node, &pick));
            most = most.max(found);
            option_rows.of(&pick).push(past(found, &reaching));
        }
        let mut least: Option<i128> = None;
        for pick in via_rows::free_picks(&choices, &reaching)? {
            let found = reach(&pad_sets.caps_of(node, &pick));
            least = Some(least.map_or(found, |l| l.min(found)));
        }
        // Every group gives a free pick at least, so `least` is set.
        add(constraints, &past(least.expect("a free pick"), &reaching))?;
        most
    };
    let most = most_reach + graph_rows::most_overhang(tech, &segment.layer, wide)?;
    let mut farthest = past(
        -most,
        &format!(
            "{}: its wire's far end at most {} um {way} {node} along {along}, past its pads as \
             far as {}'s minimum area asks of its wire alone",
            segment.name,
            um(most),
            segment.layer
        ),
    );
    std::mem::swap(&mut farthest.before, &mut farthest.after);
    add(constraints, &farthest)?;
    let (low, up) = if high {
        (point.as_str(), variable.as_str())
    } else {
        (variable.as_str(), point.as_str())
    };
    for (variable, coefficient) in [(up, 2), (low, -2)] {
        let was = constraints.objective.get(variable).copied().unwrap_or(0);
        constraints
            .objective
            .insert(variable.to_string(), was + coefficient);
    }
    constraints.ties.push(variable.clone());
    Ok(OverhangEnd {
        variable,
        segment: segment.name.clone(),
        node: node.to_string(),
        layer: segment.layer.clone(),
        net: of(&read.nets, node).clone(),
        axis: along,
        high,
        wide,
    })
}

/// `footprints` with each straight run's segments as one footprint, each
/// run as long as its pads' area needs, by option where the solve chooses
/// its pads (`run_least`); each segment's own footprint; the wires' far
/// ends past the runs' free ends that the graph allows them past
/// (`overhang_end`), the run's first segment's own footprint from its far
/// end at its low end, its last's to its far end at its high end, and the
/// run's least length between its far ends; and the runs that a copper
/// group's `area_waived` names a segment of, held a grid step long until
/// their groups are read (`Runs`).
fn run_footprints<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    option_rows: &mut OptionRows,
) -> Result<Runs, Error> {
    let tech = read.tech;
    // Area belongs to a continuous straight run, not each authored
    // subdivision. Keep local footprints for order/export references; use
    // the union for physical separation and emission.
    let segment_names: BTreeSet<&str> = read
        .graph
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let mut local_segments: Ordered<String, Footprint> = Ordered::new();
    for f in footprints
        .iter()
        .filter(|f| segment_names.contains(f.owner.as_str()))
    {
        local_segments.insert(f.owner.clone(), f.clone());
    }
    // The segments whose runs take their area from their copper groups.
    let waiving: BTreeSet<&str> = read
        .graph
        .copper_groups
        .iter()
        .flat_map(|g| g.area_waived.iter().map(String::as_str))
        .collect();
    // The least lengths of runs, by what they depend on: most runs end at
    // pads like others'.
    let mut least_lengths: HashMap<RunKey, i128> = HashMap::new();
    let mut physical: Vec<Footprint> = footprints
        .iter()
        .filter(|f| !local_segments.contains_key(f.owner.as_str()))
        .cloned()
        .collect();
    let mut overhangs: Vec<OverhangEnd> = Vec::new();
    let mut waived: Vec<Waived> = Vec::new();
    let mut area_backed: BTreeSet<usize> = BTreeSet::new();
    for (index, run) in read.runs.iter().enumerate() {
        let (first, last) = (&run[0], &run[run.len() - 1]);
        let wide = placing::wide(tech, first.width, &first.layer)?;
        let half = floor_div_wide(wide, 2);
        let (before, after, along) = run_ends(run);
        let towards = direction(first);
        let (run_names, area) = run_named(run);
        let native = run.iter().any(|s| {
            [&s.start, &s.end].iter().any(|n| {
                read.native_area
                    .contains(&(of(&read.alias, n).clone(), first.layer.clone()))
            })
        });
        // The wire's far ends, past the run's free ends where the graph
        // allows it (the reading's `overhangs_checked`), else the ends'
        // points.
        let mut from = format!("{before}.{along}");
        let mut to = format!("{after}.{along}");
        if first.start_overhang {
            let end = overhang_end(
                read,
                pad_sets,
                constraints,
                option_rows,
                &run_names,
                first,
                before,
                along,
                false,
                wide,
            )?;
            let head = local_segments
                .get_mut(first.name.as_str())
                .expect("a segment's footprint");
            if along == "x" {
                head.x0 = Expr::new(&end.variable, -half);
            } else {
                head.y0 = Expr::new(&end.variable, -half);
            }
            from.clone_from(&end.variable);
            overhangs.push(end);
        }
        if last.end_overhang {
            let end = overhang_end(
                read,
                pad_sets,
                constraints,
                option_rows,
                &run_names,
                last,
                after,
                along,
                true,
                wide,
            )?;
            let tail = local_segments
                .get_mut(last.name.as_str())
                .expect("a segment's footprint");
            if along == "x" {
                tail.x1 = Expr::new(&end.variable, half);
            } else {
                tail.y1 = Expr::new(&end.variable, half);
            }
            to.clone_from(&end.variable);
            overhangs.push(end);
        }
        let overhung = (first.start_overhang, last.end_overhang);
        if native {
            constraints.add(&from, &to, tech.grid().into(), &area, &run_names, "")?;
            area_backed.insert(index);
        } else if run.iter().any(|s| waiving.contains(s.name.as_str())) {
            // A grid step long until its copper groups are read, which
            // grant it their other metal's area or hold it as its own pads
            // need (`copper_groups`).
            constraints.add(&from, &to, tech.grid().into(), &area, &run_names, "")?;
            waived.push(Waived {
                run: index,
                from: from.clone(),
                to: to.clone(),
                overhung,
            });
        } else {
            run_least(
                read,
                pad_sets,
                constraints,
                option_rows,
                &mut least_lengths,
                run,
                (&from, &to),
                overhung,
            )?;
            area_backed.insert(index);
        }
        let head = of(&local_segments, &first.name);
        let tail = of(&local_segments, &last.name);
        let mut joins = BTreeSet::new();
        for s in run {
            joins.insert(of(&read.alias, &s.start).clone());
            joins.insert(of(&read.alias, &s.end).clone());
        }
        physical.push(Footprint {
            x0: if towards == "left" {
                &tail.x0
            } else {
                &head.x0
            }
            .clone(),
            x1: if towards == "right" {
                &tail.x1
            } else {
                &head.x1
            }
            .clone(),
            y0: if towards == "down" {
                &tail.y0
            } else {
                &head.y0
            }
            .clone(),
            y1: if towards == "up" { &tail.y1 } else { &head.y1 }.clone(),
            joins,
            ..head.clone()
        });
    }
    Ok(Runs {
        physical,
        local_segments,
        overhangs,
        waived,
        area_backed,
    })
}

/// What each of `footprints` is joined to of the metal that it may
/// overlap: a landing's pad on its track's layer (`landing_layer`), the
/// track's run, and a run's ends, the run; and the landings refused that
/// the rules keep from their tracks' cuts (`unstacked`).
fn joins(read: &Read, footprints: &mut [Footprint]) -> Result<(), Error> {
    // A landing's pad on its track's layer is the track's metal: joined to
    // the track's run, to its ends, and, through the run, to the other pads
    // on it, wherever along the track the landing stands.
    let mut owned: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in footprints.iter().enumerate() {
        owned.entry(f.owner.as_str()).or_default().push(i);
    }
    let mut joined: Vec<(usize, String)> = Vec::new();
    for (name, track) in read.tracks.iter() {
        let Some(run) = &track.run else {
            continue;
        };
        for &i in owned.get(run[0].name.as_str()).into_iter().flatten() {
            joined.push((i, of(&read.alias, name).clone()));
        }
    }
    for (i, joint) in joined {
        footprints[i].joins.insert(joint);
    }
    // End pads joined by one selected straight conductor are parts of that
    // conductor, even if their minimum-area metal overlaps. The runs that
    // each point ends a segment of, by the run's layer.
    let mut ending: HashMap<(&str, &str), BTreeSet<String>> = HashMap::new();
    for run in &read.runs {
        for s in run {
            for end in [&s.start, &s.end] {
                ending
                    .entry((run[0].layer.as_str(), end.as_str()))
                    .or_default()
                    .insert(format!("$run:{}", run[0].name));
            }
        }
    }
    for f in footprints.iter_mut() {
        let mut joins: BTreeSet<String> = ending
            .get(&(f.layer.as_str(), f.owner.as_str()))
            .cloned()
            .unwrap_or_default();
        if let Some(landing) = read.landings.get(f.owner.as_str())
            && let Some(on) = landing.on.as_option()
            && landing_layer(landing) == Some(f.layer.as_str())
        {
            let track = of(&read.tracks, &landing.name);
            joins.insert(of(&read.alias, &on.first).clone());
            joins.insert(of(&read.alias, &on.second).clone());
            if let Some(run) = &track.run {
                joins.insert(format!("$run:{}", run[0].name));
            }
        }
        if !joins.is_empty() {
            // Joined, the footprint is of no fill's objects (`of`).
            f.joins.extend(joins);
            f.of = Vec::new();
        }
    }
    graph_rows::unstacked(
        read.tech,
        &read.landings,
        &read.tracks,
        footprints,
        &read.alias,
    )?;
    Ok(())
}

/// The least that `b - a` can be by the differences stated so far
/// (`Apart`): exact where a path of them leads from `a`'s variable to
/// `b`'s; unbounded where none does; and contradictory where they hold no
/// placement at all, which the solve then reports as its conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Apart {
    At(i128),
    Unbounded,
    Contradictory,
}

/// How far apart the differences stated so far hold `b` from `a`, at least
/// (`apart`; `Constraints::distance`).
fn apart<S: Solver + Clone>(constraints: &mut Constraints<S>, a: &Expr, b: &Expr) -> Apart {
    match constraints.distance(&a.variable, &b.variable) {
        Ok(Some(found)) => Apart::At(found + b.offset - a.offset),
        Ok(None) => Apart::Unbounded,
        Err(_) => Apart::Contradictory,
    }
}

/// Whether the differences stated so far hold `b` at least `least` past
/// `a` in every placement (`proved_apart`); Err(()) where they hold no
/// placement at all, of which anything holds.
fn proved_apart<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Expr,
    b: &Expr,
    least: i128,
) -> Result<bool, ()> {
    match apart(constraints, a, b) {
        Apart::At(found) => Ok(found >= least),
        Apart::Unbounded => Ok(false),
        Apart::Contradictory => Err(()),
    }
}

/// Whether the differences stated so far hold `f` and `g` overlapping, by
/// a nanometre at least both ways, in every placement (`proved_overlap`):
/// each one's low edges below the other's high ones. Err(()) as
/// `proved_apart`.
fn proved_overlap<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    f: &Footprint,
    g: &Footprint,
) -> Result<bool, ()> {
    for (low, high) in [
        (&f.x0, &g.x1),
        (&g.x0, &f.x1),
        (&f.y0, &g.y1),
        (&g.y0, &f.y1),
    ] {
        if !proved_apart(constraints, low, high, 1)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The name that the separation proof joins a copper group's shapes by
/// (`Footprint.joins`), one of the lowering's own, as `$` begins none of
/// the graph's.
fn copper_token(group: &str) -> String {
    format!("$copper:{group}")
}

/// The edge `side` of a copper group's member `member` on `layer`
/// (`member_edge`): of a segment's own wire (`local_segments`), or of a
/// via's pads there among `footprints`, the outermost where several stand
/// by one variable; refused where a via draws no pad there or its pads
/// stand by different variables, as no edge of the solve's is then theirs.
fn member_edge(
    footprints: &[Footprint],
    local_segments: &Ordered<String, Footprint>,
    group: &str,
    layer: &str,
    member: &str,
    side: CoverSide,
) -> Result<Expr, Error> {
    let pick = |f: &Footprint| -> Expr {
        match side {
            CoverSide::LEFT => f.x0.clone(),
            CoverSide::BOTTOM => f.y0.clone(),
            CoverSide::RIGHT => f.x1.clone(),
            // The reading holds each cover's edges of a known side.
            _ => f.y1.clone(),
        }
    };
    if let Some(wire) = local_segments.get(member) {
        return Ok(pick(wire));
    }
    let low = matches!(side, CoverSide::LEFT | CoverSide::BOTTOM);
    let mut found: Option<Expr> = None;
    for f in footprints
        .iter()
        .filter(|f| f.owner == member && f.layer == layer)
    {
        let edge = pick(f);
        found = Some(match found {
            None => edge,
            Some(held) if held.variable != edge.variable => {
                return Err(Error::Layout(format!(
                    "copper group {group}: {member}'s pads on {layer} stand by different \
                     variables, so no one edge of theirs bounds a cover"
                )));
            }
            Some(held) => {
                let outward = if low {
                    edge.offset < held.offset
                } else {
                    edge.offset > held.offset
                };
                if outward { edge } else { held }
            }
        });
    }
    found.ok_or_else(|| {
        Error::Layout(format!(
            "copper group {group}: {member} draws no pad on {layer}"
        ))
    })
}

/// The area of the union of `shapes` on `layer`, exact (`area_on`).
fn area_on(shapes: &[Shape], layer: &str) -> i128 {
    let rects: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect();
    geometry::union_area(&rects).expect("an area of 128 bits")
}

/// Each copper group of the graph (graph.proto's `CopperGroup`; the
/// reading's `copper_groups_checked`) proved one conductor in every
/// placement and joined as one (`copper_groups`; decisions/routing.md, "A
/// copper group is drawn as one conductor only where the lowering proves
/// it one, ..."): its members' shapes on its layer, a member segment's
/// straight run's and a member via's pads (its options' bounds where the
/// solve chooses its cuts), and its covers, each a footprint of its owner's
/// whose edges are its members' (`member_edge`). Before any is joined, the
/// differences stated so far must hold each cover at least a nanometre
/// across both ways, and the shapes overlapping one another, two by two,
/// into one piece (`proved_overlap`), in every placement: so the group is
/// one conductor whatever the solve and the cut choices make of it, which a
/// pass that states more only keeps. Where the differences hold no
/// placement, the solve reports that, and the group is joined as stated.
/// Its shapes then share one name among their joins (`copper_token`), the
/// runs' segments' own footprints too, so that the separation proof takes
/// them as one conductor and the fills close a gap between two of them
/// (`proofs::one_conductor`, `realization::filled`); the covers join the
/// footprints, which the orders, their completion, the keep-off and the
/// drawing read, and each run that a group's `area_waived` names a segment
/// of (`waived`) is granted its group's area where some other metal of a
/// group that names it meets its layer's minimum area alone: a member run
/// that isn't waived, which meets it with its ends' pads; a member via's
/// pads in every option; native metal that a member stands on
/// (`Read::native_area`); or a cover proved as large. Else it is held as
/// long as its own pads need (`run_least`). Refused, in the group's words,
/// where a proof fails.
#[allow(clippy::too_many_arguments)]
fn copper_groups<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    footprints: &mut Vec<Footprint>,
    local_segments: &mut Ordered<String, Footprint>,
    waived: &[Waived],
    area_backed: &BTreeSet<usize>,
) -> Result<(), Error> {
    if read.graph.copper_groups.is_empty() {
        return Ok(());
    }
    let tech = read.tech;
    // The run that each segment is drawn in, by its place among the runs.
    let mut run_of: HashMap<&str, usize> = HashMap::new();
    for (i, run) in read.runs.iter().enumerate() {
        for s in run {
            run_of.insert(s.name.as_str(), i);
        }
    }
    // The runs that each group grants its other metal's area.
    let mut granted: BTreeSet<usize> = BTreeSet::new();
    for group in &read.graph.copper_groups {
        let (name, layer) = (group.name.as_str(), group.layer.as_str());
        let refused = |why: String| Error::Layout(format!("copper group {name}: {why}"));
        // The members' footprints on the layer, each once, in the
        // members' order: a segment's run's, which its first segment owns,
        // and a via's pads.
        let mut shapes: Vec<usize> = Vec::new();
        for member in &group.members {
            let owned: Vec<usize> = match run_of.get(member.as_str()) {
                Some(&i) => {
                    let owner = read.runs[i][0].name.as_str();
                    footprints
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.owner == owner && f.layer == layer)
                        .map(|(k, _)| k)
                        .collect()
                }
                None => footprints
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.owner == *member && f.layer == layer)
                    .map(|(k, _)| k)
                    .collect(),
            };
            if owned.is_empty() {
                return Err(refused(format!("{member} draws no shape on {layer}")));
            }
            for k in owned {
                if !shapes.contains(&k) {
                    shapes.push(k);
                }
            }
        }
        let token = copper_token(name);
        let mut covers: Vec<Footprint> = Vec::new();
        for (k, cover) in group.covers.iter().enumerate() {
            // The reading holds each edge set, of a member and a side.
            let edge = |field: Option<&CoverEdge>| -> Result<Expr, Error> {
                let edge = field.expect("a cover's edge");
                member_edge(
                    footprints,
                    local_segments,
                    name,
                    layer,
                    &edge.member,
                    edge.side.as_known().expect("a cover edge's side"),
                )
            };
            // Each cover has its own `$copper:<group>:<k>` geometric identity
            // (so it never aliases a choice via's pads or bypasses separation
            // with an unproved `cover.owner`) and carries its declared owner
            // in `of` for extents, orders, sides, keep-off and drawing.
            covers.push(Footprint {
                owner: format!("{token}:{k}"),
                layer: layer.to_string(),
                net: group.net.clone(),
                x0: edge(cover.left.as_option())?,
                y0: edge(cover.bottom.as_option())?,
                x1: edge(cover.right.as_option())?,
                y1: edge(cover.top.as_option())?,
                joins: BTreeSet::from([token.clone()]),
                of: vec![cover.owner.clone()],
            });
        }
        // Each cover at least a nanometre across both ways, and the shapes
        // one piece, in every placement: the first refusal where not, none
        // where so, and anything, Err(()), where no placement holds.
        let unproven = (|| -> Result<Option<Error>, ()> {
            for (k, cover) in covers.iter().enumerate() {
                for (low, high, way) in [
                    (&cover.x0, &cover.x1, "left to right"),
                    (&cover.y0, &cover.y1, "bottom to top"),
                ] {
                    if !proved_apart(constraints, low, high, 1)? {
                        return Ok(Some(refused(format!(
                            "its cover {k}, owned by {}, isn't proved to span {way} in every \
                             placement: its edges, as the solve may place them, may meet or \
                             cross",
                            cover.object()
                        ))));
                    }
                }
            }
            let all: Vec<&Footprint> = shapes
                .iter()
                .map(|&k| &footprints[k])
                .chain(covers.iter())
                .collect();
            let mut reached = vec![false; all.len()];
            reached[0] = true;
            let mut pending = vec![0];
            while let Some(i) = pending.pop() {
                for j in 0..all.len() {
                    if !reached[j] && proved_overlap(constraints, all[i], all[j])? {
                        reached[j] = true;
                        pending.push(j);
                    }
                }
            }
            Ok(reached.iter().position(|r| !r).map(|j| {
                refused(format!(
                    "{}'s shape on {layer} isn't proved to overlap the group's others, nor \
                     through them, in every placement and every way of the vias' cuts, as \
                     one conductor's shapes do",
                    all[j].object()
                ))
            }))
        })();
        if let Ok(Some(refusal)) = unproven {
            return Err(refusal);
        }
        // Joined: the members' shapes, their runs' segments' own and the
        // covers.
        for &k in &shapes {
            footprints[k].joins.insert(token.clone());
        }
        for member in &group.members {
            if let Some(&i) = run_of.get(member.as_str()) {
                for s in &read.runs[i] {
                    local_segments
                        .get_mut(s.name.as_str())
                        .expect("a segment's footprint")
                        .joins
                        .insert(token.clone());
                }
            }
        }
        // The area that the group's metal meets without its waived runs.
        // Only runs with an independent area guarantee (`area_backed`) count,
        // never waived runs.
        let need = i128::from(tech.area(layer)?);
        let mut meets = group.members.iter().any(|m| {
            run_of
                .get(m.as_str())
                .is_some_and(|i| area_backed.contains(i))
        });
        let native = |node: &str| {
            read.native_area
                .contains(&(of(&read.alias, node).clone(), group.layer.clone()))
        };
        for member in &group.members {
            if meets {
                break;
            }
            match run_of.get(member.as_str()) {
                Some(&i) => {
                    meets = read.runs[i]
                        .iter()
                        .any(|s| native(&s.start) || native(&s.end));
                }
                None => {
                    // A via's pads in every way and feasible orientation of its
                    // cuts, where the solve chooses them, else as they stand.
                    let least = match pad_sets.option_orientations.get(member.as_str()) {
                        Some(by_opt) => by_opt.iter().flatten().map(|o| area_on(o, layer)).min(),
                        None => match pad_sets.option_pads.get(member.as_str()) {
                            Some(options) => options.iter().map(|o| area_on(o, layer)).min(),
                            None => match pad_sets.fixed_orient_pads.get(member.as_str()) {
                                Some(orients) => orients.iter().map(|o| area_on(o, layer)).min(),
                                None => {
                                    pad_sets.own.get(member.as_str()).map(|p| area_on(p, layer))
                                }
                            },
                        },
                    };
                    meets = native(member) || least.is_some_and(|a| a >= need);
                }
            }
        }
        for cover in &covers {
            if meets {
                break;
            }
            let across = (
                apart(constraints, &cover.x0, &cover.x1),
                apart(constraints, &cover.y0, &cover.y1),
            );
            if let (Apart::At(w), Apart::At(h)) = across {
                meets = w > 0 && h > 0 && w * h >= need;
            }
        }
        if meets {
            for w in &group.area_waived {
                granted.insert(*run_of.get(w.as_str()).expect("a segment's run"));
            }
        }
        footprints.extend(covers);
    }
    let mut least_lengths: HashMap<RunKey, i128> = HashMap::new();
    for w in waived.iter().filter(|w| !granted.contains(&w.run)) {
        run_least(
            read,
            pad_sets,
            constraints,
            option_rows,
            &mut least_lengths,
            &read.runs[w.run],
            (&w.from, &w.to),
            w.overhung,
        )?;
    }
    Ok(())
}

/// Each wire's far end past a free end of its run (`overhangs`) held within
/// the cell's box and within each cell's edge that a boundary reaches
/// (`overhang_edges`), as the edges hold the nodes' pads (graph_rows.rs's
/// `edges`): the end's square about its point, with its margin from an edge
/// where the cell abuts there (`graph_rows::end_margin`). Only along its
/// run, toward the edge that it stands past its node toward, as across the
/// run the end is the node's, whose pads the edges hold.
fn overhang_edges<S: Solver + Clone>(
    read: &Read,
    overhangs: &[OverhangEnd],
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if overhangs.is_empty() {
        return Ok(());
    }
    let abutting: BTreeSet<&str> = read
        .request
        .placed
        .abutting
        .iter()
        .map(|e| e.name())
        .collect();
    for end in overhangs {
        let side = match (end.axis, end.high) {
            ("x", false) => "left",
            ("x", true) => "right",
            (_, false) => "bottom",
            (_, true) => "top",
        };
        let half = floor_div_wide(end.wide, 2);
        for (edge, whose) in [
            (format!("$box.{side}"), "cell's box's"),
            (format!("${side}"), "cell's"),
        ] {
            let boxed = whose == "cell's box's";
            let held = if boxed {
                constraints.cell_box.contains_key(edge.as_str())
            } else {
                constraints.extent.contains_key(edge.as_str())
            };
            if !held {
                continue;
            }
            let margin = if !boxed && abutting.contains(side) {
                graph_rows::end_margin(read.tech, &end.layer, &end.net, end.wide)?
            } else {
                0
            };
            let reason = format!(
                "{}: its wire's far end past {} within the {whose} {side} edge",
                end.segment, end.node
            );
            let named = names(&[end.segment.as_str()]);
            if end.high {
                constraints.add(&end.variable, &edge, half + margin, &reason, &named, "")?;
            } else {
                constraints.add(&edge, &end.variable, half + margin, &reason, &named, "")?;
            }
        }
    }
    Ok(())
}

/// The window that `name`'s pin holds what lands on it in (its rects about
/// the pin's point, `native`, exact): its terminal shrunk by them, across
/// the rows from the row's offset, which the pin moves with, across the
/// frames from its frame's; `centred` in an axis, at its middle across a
/// rail in it, y where the rail lies across, x where it stands upright
/// (`Rows::rails`), whose size across a conflict says (`rail`). Refused
/// where that middle passes the 64 bits in which the rules take it, before
/// they take it.
fn window(
    tech: &Tech,
    held_rows: &RowsHeld,
    name: &str,
    terminal: &Shape,
    native: &[Region],
    centred: Option<&str>,
    rail: &str,
) -> Result<Vec<Wide>, via_rows::Error> {
    let mut out = Vec::new();
    let pad = native.iter().copied().reduce(|a, b| Region {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    });
    let row = held_rows.pin_rows.get(name).map_or("$zero", String::as_str);
    let frame = held_rows
        .pin_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let t = Region::of(&terminal.rect);
    let shrunk = |edge: i128, by: Option<i128>| edge - by.unwrap_or(0);
    for (axis, mut low, mut high, base) in [
        (
            "x",
            shrunk(t.x0, pad.map(|p| p.x0)),
            shrunk(t.x1, pad.map(|p| p.x1)),
            frame,
        ),
        (
            "y",
            shrunk(t.y0, pad.map(|p| p.y0)),
            shrunk(t.y1, pad.map(|p| p.y1)),
            row,
        ),
    ] {
        let at = i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
        if centred == Some(axis) && low < high {
            // The rules take the middle in 64 bits (`Tech::snap_down`):
            // refused past them, before they take it.
            let middle = floor_div_wide(low + high, 2);
            let Ok(taken) = i64::try_from(middle) else {
                return Err(via_rows::Error::Layout(format!(
                    "{name}: the middle of its native {} pin window, {middle} nm, past the 64 \
                     bits in which the rules take a length",
                    terminal.layer
                )));
            };
            let snapped = tech.snap_down(taken)?;
            low = snapped.into();
            high = snapped.into();
        }
        // Where what lands on the pin is wider than its window, the two
        // contradict whatever else holds: say both sizes.
        let mut why = rail.to_string();
        if low > high
            && let Some(pad) = pad
        {
            let (size, landing, word, more) = if axis == "x" {
                (t.width(), pad.width(), "wide", "wider")
            } else {
                (t.height(), pad.height(), "tall", "taller")
            };
            why += &format!(
                " (the {} that lands on it, {} um {word}, is {more} than the window, {} um)",
                terminal.layer,
                um(landing),
                um(size)
            );
        }
        out.push(Wide::new(
            base,
            &format!("{name}.{axis}"),
            low - at,
            &format!(
                "{name}: native {} pin window lower {axis}{why}",
                terminal.layer
            ),
            &[name],
        ));
        out.push(Wide::new(
            &format!("{name}.{axis}"),
            base,
            at - high,
            &format!(
                "{name}: native {} pin window upper {axis}{why}",
                terminal.layer
            ),
            &[name],
        ));
    }
    Ok(out)
}

/// Each pin's window, which holds what lands on it, by option where the
/// solve chooses the cuts of what lands on it (`pin_windows`). Returns the
/// indices of end-aligned `within` relations already enforced inside
/// multi-orientation nonrectangular site choices so `withins` skips them.
fn windows<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    within: &Ordered<String, Vec<Region>>,
    option_rows: &mut OptionRows,
    dry: bool,
    constraints: &mut Constraints<S>,
) -> Result<BTreeSet<usize>, Error> {
    let (tech, terminals, rails, widened_by) =
        (read.tech, &read.terminals, &read.rails, &read.widened_by);
    // Every pin is a landing window, shrunk by its selected native
    // footprints. An exported pin needs no routing of its own: its point is
    // in its window, whether the export names it first or among its parts.
    // Nor does a pin that an unchosen site's alternative reaches during
    // partial materialization (`sites::materialized(..., false)`).
    let mut exported: BTreeSet<String> = read
        .graph
        .exports
        .iter()
        .flat_map(|e| std::iter::once(&e.segment).chain(&e.parts))
        .cloned()
        .collect();
    for alternative in read.graph.sites.iter().flat_map(|s| &s.alternatives) {
        for s in &alternative.segments {
            exported.extend([s.start.clone(), s.end.clone()]);
        }
        exported.extend(alternative.accesses.iter().map(|a| a.pin.clone()));
        for n in &alternative.nodes {
            if let Some(Kind::Via(v)) = &n.kind
                && let Some(at) = &v.at
            {
                exported.insert(at.clone());
            }
        }
    }
    // How far a rail is across its length, or a non-rail terminal pin's
    // dimensions, where a via of a stated width's arrays lands on it, as a
    // conflict says, as the pin holds the via's pads.
    let mut held: HashMap<String, String> = HashMap::new();
    for n in &read.graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(at) = &via.at else {
            continue;
        };
        let Some(terminal) = terminals.get(at.as_str()) else {
            continue;
        };
        if rails.contains(at) && widened_by.contains_key(via.name.as_str()) {
            let up = read.upright.contains(at);
            let word = if up { "wide" } else { "tall" };
            let across = lowered_rows::across(&terminal.rect, up);
            held.insert(at.clone(), format!(", in a rail {} um {word}", um(across)));
        } else if read.terminal_pins.contains(at) && pad_sets.array_at.contains(at.as_str()) {
            let width = i128::from(terminal.rect.x1) - i128::from(terminal.rect.x0);
            let height = i128::from(terminal.rect.y1) - i128::from(terminal.rect.y0);
            held.insert(
                at.clone(),
                format!(", in a pin {} by {} um", um(width), um(height)),
            );
        }
    }
    let continuation_outward: HashMap<&str, &'static str> = read
        .continuation_anchors
        .iter()
        .map(|a| (a.pin.as_str(), a.outward))
        .collect();
    let window_of =
        |name: &str, terminal: &Shape, pick: &Pick| -> Result<Vec<Wide>, via_rows::Error> {
            let outward = continuation_outward.get(name).copied();
            let mut native: Vec<Region> = pad_sets
                .caps_of(name, pick)
                .iter()
                .filter(|s| s.layer == terminal.layer)
                .map(|s| {
                    let mut r = Region::of(&s.rect);
                    // A continuation segment leaves its anchor pin in `outward`
                    // direction; do not shrink the landing window against the
                    // outward half of the cap so short strips (`w/2 <= d < w`,
                    // including `d = w/2` with inset 0) stay feasible.
                    match outward {
                        Some("right") => r.x1 = r.x1.min(0),
                        Some("left") => r.x0 = r.x0.max(0),
                        Some("up") => r.y1 = r.y1.min(0),
                        Some("down") => r.y0 = r.y0.max(0),
                        _ => {}
                    }
                    r
                })
                .collect();
            native.extend(within.get(name).into_iter().flatten().copied());
            let mut centred = false;
            for v in pad_sets.choice_at.get(name).into_iter().flatten() {
                let (choice, cuts) = pad_sets.chosen_of.get(v.as_str()).expect("a via's choice");
                let Some(k) = picked(pick, &choice.name) else {
                    continue;
                };
                let inner = pad_sets
                    .option_within
                    .get(v.as_str())
                    .expect("a via's squares")[k];
                if let Some(inner) = inner {
                    native.push(inner);
                }
                centred |= rails.contains(name)
                    && !widened_by.contains_key(v.as_str())
                    && !via_choices::axes_of(&choice.options[k], cuts).is_empty();
            }
            let rail = held.get(name).map_or("", String::as_str);
            // Across the rail: in x where it stands upright, else in y.
            let axis = if read.upright.contains(name) {
                "x"
            } else {
                "y"
            };
            let centred = centred.then_some(axis);
            window(tech, held_rows, name, terminal, &native, centred, rail)
        };
    let landings = |name: &str| pad_sets.choices_at(&[name]);
    let has_nonrect = terminals
        .iter()
        .any(|(name, _)| read.nonrectangular_site(name).is_some());
    if !has_nonrect {
        via_rows::pin_windows(
            terminals,
            &landings,
            &pad_sets.caps,
            &exported,
            rails,
            &window_of,
            option_rows,
            constraints,
        )?;
        return Ok(BTreeSet::new());
    }
    let mut rect_terminals: Ordered<String, Shape> = Ordered::new();
    for (name, terminal) in terminals.iter() {
        if read.nonrectangular_site(name).is_none() {
            rect_terminals.insert(name.clone(), terminal.clone());
        }
    }
    via_rows::pin_windows(
        &rect_terminals,
        &landings,
        &pad_sets.caps,
        &exported,
        rails,
        &window_of,
        option_rows,
        constraints,
    )?;
    let mut handled_withins: BTreeSet<usize> = BTreeSet::new();
    for (name, terminal) in terminals.iter() {
        let Some(site) = read.nonrectangular_site(name) else {
            continue;
        };
        nonrectangular_window(
            read,
            held_rows,
            name,
            terminal,
            site,
            continuation_outward.get(name.as_str()).copied(),
            pad_sets,
            within,
            &exported,
            dry,
            &mut handled_withins,
            option_rows,
            constraints,
        )?;
    }
    Ok(handled_withins)
}

fn site_way_label(w: Way) -> &'static str {
    match w {
        Way::X => "two cuts along x",
        Way::Y => "two cuts along y",
        Way::One => "single cut",
    }
}

fn site_budget_error(
    site_desc: &str,
    fp_width: i128,
    fp_height: i128,
    total_rects: usize,
    surviving_or_total_options: usize,
    limit_kind: &str,
    limit: usize,
) -> Error {
    Error::Budget(format!(
        "{site_desc}: nonrectangular site containment budget exhausted for {} um x {} um \
         ({fp_width} x {fp_height} nm) footprint: {total_rects} maximal rectangles \
         ({surviving_or_total_options} options) exceeds {limit_kind} limit of {limit} \
         (cover is never truncated or relaxed to bounding box)",
        um(fp_width),
        um(fp_height),
    ))
}

/// Constrains a single fixed footprint `fp` at nonrectangular pin `name` to lie
/// inside at least one maximal rectangle of `rects`. Emits 4 plain differences
/// when exactly one rectangle survives, or tight outer bounding differences
/// plus a `Constraints::one_of` (`Chooses::SiteRect`) choice when 2 or more
/// survive.
#[allow(clippy::too_many_arguments)]
fn constrain_fixed_footprint<S: Solver + Clone>(
    name: &str,
    layer: &str,
    site_desc: &str,
    rects: &[Rect],
    fp: Region,
    frame: &str,
    frame_at: i128,
    row: &str,
    row_at: i128,
    grid: i128,
    total_options: &mut usize,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if rects.len() > MAX_SITE_MAXIMAL_RECTS {
        return Err(site_budget_error(
            site_desc,
            fp.width(),
            fp.height(),
            rects.len(),
            rects.len(),
            "maximal-rectangle cover",
            MAX_SITE_MAXIMAL_RECTS,
        ));
    }
    let mut surviving: Vec<(i128, i128, i128, i128)> = Vec::new();
    for r in rects {
        if let Some(bounds) = rect_bounds_for_footprint(r, fp, frame_at, row_at, grid) {
            surviving.push(bounds);
        }
    }
    if surviving.is_empty() {
        return Err(Error::Layout(format!(
            "{site_desc}: required {} um x {} um ({} x {} nm) footprint on {layer} fits no \
             maximal rectangle of the nonrectangular site ({} maximal rectangles)",
            um(fp.width()),
            um(fp.height()),
            fp.width(),
            fp.height(),
            rects.len(),
        )));
    }
    let make_diffs = |(low_x, high_x, low_y, high_y): (i128, i128, i128, i128), tag: &str| {
        vec![
            Wide::new(
                frame,
                &format!("{name}.x"),
                low_x - frame_at,
                &format!("{site_desc}: {tag} lower x"),
                &[name],
            ),
            Wide::new(
                &format!("{name}.x"),
                frame,
                frame_at - high_x,
                &format!("{site_desc}: {tag} upper x"),
                &[name],
            ),
            Wide::new(
                row,
                &format!("{name}.y"),
                low_y - row_at,
                &format!("{site_desc}: {tag} lower y"),
                &[name],
            ),
            Wide::new(
                &format!("{name}.y"),
                row,
                row_at - high_y,
                &format!("{site_desc}: {tag} upper y"),
                &[name],
            ),
        ]
    };
    if let [only] = surviving.as_slice() {
        for d in make_diffs(*only, "site containment") {
            add(constraints, &d)?;
        }
        return Ok(());
    }
    *total_options += surviving.len();
    if *total_options > MAX_SITE_CONTAINMENT_OPTIONS {
        return Err(site_budget_error(
            site_desc,
            fp.width(),
            fp.height(),
            rects.len(),
            *total_options,
            "site-containment options",
            MAX_SITE_CONTAINMENT_OPTIONS,
        ));
    }
    let min_lx = surviving.iter().map(|b| b.0).min().expect("surviving");
    let max_hx = surviving.iter().map(|b| b.1).max().expect("surviving");
    let min_ly = surviving.iter().map(|b| b.2).min().expect("surviving");
    let max_hy = surviving.iter().map(|b| b.3).max().expect("surviving");
    for d in make_diffs(
        (min_lx, max_hx, min_ly, max_hy),
        "site containment outer bounds",
    ) {
        add(constraints, &d)?;
    }
    let options: Vec<Vec<Wide>> = surviving
        .iter()
        .enumerate()
        .map(|(j, &b)| make_diffs(b, &format!("site rectangle {}", j + 1)))
        .collect();
    let span = (max_hx - min_lx).max(max_hy - min_ly);
    let big = (span + 2 * grid).max(grid);
    let choice_name = format!(
        "site_rect.{}.{}_{}_{}_{}",
        encoded_key(&[name]),
        fp.x0,
        fp.y0,
        fp.x1,
        fp.y1
    );
    let reason = format!(
        "{site_desc}: {} um x {} um footprint within a maximal rectangle of the site",
        um(fp.width()),
        um(fp.height()),
    );
    constraints.one_of(
        &choice_name,
        Chooses::SiteRect,
        &options,
        &reason,
        &[name.to_string()],
        big,
        None,
    )?;
    Ok(())
}

/// Maximum distance spread across options for any shared `(before, after)`
/// difference pair, used to size `big` for multi-orientation `Constraints::one_of`.
fn max_diff_span(options: &[Vec<Wide>]) -> i128 {
    let mut bounds: Ordered<(&str, &str), (i128, i128)> = Ordered::new();
    for opt in options {
        for d in opt {
            let key = (d.before.as_str(), d.after.as_str());
            let (lo, hi) = bounds
                .get(&key)
                .copied()
                .unwrap_or((d.distance, d.distance));
            bounds.insert(key, (lo.min(d.distance), hi.max(d.distance)));
        }
    }
    bounds
        .iter()
        .map(|(_, &(lo, hi))| hi - lo)
        .max()
        .unwrap_or(0)
}

/// Footprint of placed object `name` moving with its frame and row, matching `extents`.
fn object_footprint(read: &Read, held_rows: &RowsHeld, name: &str) -> Footprint {
    let o = read.objects.get(name).expect("an object's box");
    let rect = o.rect;
    let row = held_rows.object_rows.get(name).filter(|r| !r.is_empty());
    let at = row.map_or(0, |r| {
        held_rows.rows_at.get(r.as_str()).copied().unwrap_or(0)
    });
    let across = held_rows
        .object_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let dx = i128::from(held_rows.rows_at.get(across).copied().unwrap_or(0));
    let at = i128::from(at);
    let up = row.map_or("$zero", String::as_str);
    Footprint {
        owner: name.to_string(),
        layer: String::new(),
        net: String::new(),
        x0: Expr::new(across, i128::from(rect.x0) - dx),
        y0: Expr::new(up, i128::from(rect.y0) - at),
        x1: Expr::new(across, i128::from(rect.x1) - dx),
        y1: Expr::new(up, i128::from(rect.y1) - at),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// Evaluates end-aligned (`End::LEFT` / `End::RIGHT`) `within` differences on
/// `via` for one concrete pad orientation `shapes` when `!dry`, returning
/// `(within_index, within_name, diffs)` triples and marking each handled index.
fn orient_end_withins(
    read: &Read,
    held_rows: &RowsHeld,
    via: &str,
    shapes: &[Shape],
    dry: bool,
    handled: &mut BTreeSet<usize>,
) -> Result<Vec<(usize, String, Vec<Wide>)>, Error> {
    if dry {
        return Ok(Vec::new());
    }
    let held: Vec<Footprint> = shapes
        .iter()
        .map(|s| placing::at(via, via, s, BTreeSet::new()))
        .collect();
    let mut out = Vec::new();
    for (idx, within) in read.graph.withins.iter().enumerate() {
        if within.item != via || within.points {
            continue;
        }
        if !matches!(
            within.end.as_known(),
            Some(WithinEnd::LEFT | WithinEnd::RIGHT)
        ) {
            continue;
        }
        let object = object_footprint(read, held_rows, &within.object);
        let label = routing_ir::within_labelled(within);
        let diffs = graph_rows::within_differences(
            within,
            &held,
            &object,
            &label,
            &read.widened_by,
            read.tech.grid(),
        )?;
        handled.insert(idx);
        out.push((idx, within.name.clone(), diffs));
    }
    Ok(out)
}

/// Exact nonrectangular site containment for pin `name` whose checked child
/// site `site` has a nonrectangular canonical region. Constrains each required
/// rectangular footprint at `name` separately (never collapsing distinct
/// footprints into their bounding box) and lets the solver choose via
/// construction, pad orientation, and landing rectangle jointly without
/// enumerating static pairs.
#[allow(clippy::too_many_arguments)]
fn nonrectangular_window<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    name: &str,
    terminal: &Shape,
    site: &lowered_rows::SiteInfo,
    outward: Option<&str>,
    pad_sets: &Pads,
    within: &Ordered<String, Vec<Region>>,
    exported: &BTreeSet<String>,
    dry: bool,
    handled_withins: &mut BTreeSet<usize>,
    option_rows: &mut OptionRows,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    let pads = pad_sets.caps.get(name).expect("a node's pads");
    if !exported.contains(name) && !pads.iter().any(|s| s.layer == terminal.layer) {
        return Err(Error::Layout(format!(
            "{name}: terminal has no incident segment or via on its layer"
        )));
    }
    let rects = site.region.maximal_rectangles();
    let site_desc = site.describe(name, &terminal.layer);
    let frame = held_rows
        .pin_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let row = held_rows.pin_rows.get(name).map_or("$zero", String::as_str);
    let frame_at = i128::from(held_rows.rows_at.get(frame).copied().unwrap_or(0));
    let row_at = i128::from(held_rows.rows_at.get(row).copied().unwrap_or(0));
    let grid = i128::from(tech.grid());
    let mut total_options: usize = 0;

    let make_edge_diffs = |v: &str, fp_vars: &Footprint, r: &Rect, tag: &str| {
        vec![
            Wide::new(
                frame,
                &fp_vars.x0.variable,
                i128::from(r.x0) - frame_at - fp_vars.x0.offset,
                &format!("{site_desc}: {v} {tag} lower x"),
                &[name, v],
            ),
            Wide::new(
                &fp_vars.x1.variable,
                frame,
                frame_at - i128::from(r.x1) + fp_vars.x1.offset,
                &format!("{site_desc}: {v} {tag} upper x"),
                &[name, v],
            ),
            Wide::new(
                row,
                &fp_vars.y0.variable,
                i128::from(r.y0) - row_at - fp_vars.y0.offset,
                &format!("{site_desc}: {v} {tag} lower y"),
                &[name, v],
            ),
            Wide::new(
                &fp_vars.y1.variable,
                row,
                row_at - i128::from(r.y1) + fp_vars.y1.offset,
                &format!("{site_desc}: {v} {tag} upper y"),
                &[name, v],
            ),
        ]
    };

    // 1. Fixed footprints at this contact (each constrained separately, never
    //    merged into a bounding box; deduplicated only when identical).
    let mut fixed: Vec<Region> = Vec::new();
    let mut push_fixed = |fp: Region| {
        if !fixed.contains(&fp) {
            fixed.push(fp);
        }
    };
    for s in pad_sets
        .fixed_caps(name)
        .filter(|s| s.layer == terminal.layer)
    {
        let mut r = Region::of(&s.rect);
        // A continuation segment leaves its anchor pin in `outward`
        // direction; do not shrink the landing window against the
        // outward half of the cap so short strips (`w/2 <= d < w`,
        // including `d = w/2` with inset 0) stay feasible.
        match outward {
            Some("right") => r.x1 = r.x1.min(0),
            Some("left") => r.x0 = r.x0.max(0),
            Some("up") => r.y1 = r.y1.min(0),
            Some("down") => r.y0 = r.y0.max(0),
            _ => {}
        }
        push_fixed(r);
    }
    for &w in within.get(name).into_iter().flatten() {
        push_fixed(w);
    }

    let mut any_dynamic_on_layer = false;

    // 1b. Non-choice vias with multiple feasible pad orientations on this site:
    //     select `(orientation, maximal_rect)` jointly via `Constraints::one_of`
    //     so both the single-cut pass and draw replay check cleanly with no
    //     transient auxiliary variables.
    for v in pad_sets
        .fixed_orient_at
        .get(name)
        .map_or(&[][..], Vec::as_slice)
    {
        let orients = pad_sets
            .fixed_orient_pads
            .get(v.as_str())
            .expect("fixed orient pads");
        let orient_rows = pad_sets
            .fixed_orient_rows
            .get(v.as_str())
            .expect("fixed orient rows");
        let Some(fp_vars) = pad_sets
            .fixed_orient_fps
            .get(v.as_str())
            .expect("fixed orient footprints")
            .iter()
            .find(|f| f.layer == terminal.layer)
        else {
            continue;
        };
        any_dynamic_on_layer = true;
        let first_box = pad_box_on_layer(&orients[0], &terminal.layer)
            .map(|r| round_out_region(r, grid))
            .expect("pad on pin layer");
        if rects.len() > MAX_SITE_MAXIMAL_RECTS {
            return Err(site_budget_error(
                &site_desc,
                first_box.width(),
                first_box.height(),
                rects.len(),
                rects.len(),
                "maximal-rectangle cover",
                MAX_SITE_MAXIMAL_RECTS,
            ));
        }
        let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
        let mut orient_end: Vec<Vec<Wide>> = Vec::with_capacity(orients.len());
        for shapes in orients {
            let found = orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
            let mut flat = Vec::new();
            for (idx, wname, diffs) in found {
                flat.extend(diffs.iter().cloned());
                by_within
                    .setdefault(idx, || (wname, Vec::new()))
                    .1
                    .push(diffs);
            }
            orient_end.push(flat);
        }
        for (_, (wname, per_orient)) in by_within.iter() {
            for d in via_rows::edge_bounds(per_orient) {
                constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
            }
        }
        let mut surviving_rects: Vec<Rect> = Vec::new();
        let mut options: Vec<Vec<Wide>> = Vec::new();
        for (o, shapes) in orients.iter().enumerate() {
            let fp_grid = round_out_region(
                pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                grid,
            );
            for (j, r) in rects.iter().enumerate() {
                if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some() {
                    if !surviving_rects.contains(r) {
                        surviving_rects.push(*r);
                    }
                    let mut diffs = orient_rows[o].clone();
                    diffs.extend(orient_end[o].iter().cloned());
                    diffs.extend(make_edge_diffs(
                        v,
                        fp_vars,
                        r,
                        &format!("site orientation {} rectangle {}", o + 1, j + 1),
                    ));
                    options.push(diffs);
                }
            }
        }
        if options.is_empty() {
            return Err(Error::Layout(format!(
                "{site_desc}: required {} um x {} um ({} x {} nm) footprint on {} fits no \
                 maximal rectangle of the nonrectangular site ({} maximal rectangles)",
                um(first_box.width()),
                um(first_box.height()),
                first_box.width(),
                first_box.height(),
                terminal.layer,
                rects.len(),
            )));
        }
        if let [only] = options.as_slice() {
            for d in only {
                add(constraints, d)?;
            }
        } else {
            total_options += options.len();
            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                return Err(site_budget_error(
                    &site_desc,
                    first_box.width(),
                    first_box.height(),
                    rects.len(),
                    total_options,
                    "site-containment options",
                    MAX_SITE_CONTAINMENT_OPTIONS,
                ));
            }
            let outer = Rect::bounding(surviving_rects.iter().copied()).expect("surviving rects");
            for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                add(constraints, &d)?;
            }
            let outer_span = (i128::from(outer.x1) - i128::from(outer.x0))
                .max(i128::from(outer.y1) - i128::from(outer.y0));
            let big = (outer_span.max(max_diff_span(&options)) + 2 * grid).max(grid);
            let reason = format!(
                "{site_desc}: {v} pad orientation and placement within a maximal rectangle of \
                 the site"
            );
            constraints.one_of(
                &format!("site_pad.{}", encoded_key(&[name, v])),
                Chooses::SiteRect,
                &options,
                &reason,
                &[name.to_string(), v.clone()],
                big,
                None,
            )?;
        }
    }

    // 2. Choice vias landing at this contact.
    let choice_vias = pad_sets.choice_at.get(name).map_or(&[][..], Vec::as_slice);
    for v in choice_vias {
        let (choice, _) = pad_sets.chosen_of.get(v.as_str()).expect("a via's choice");
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(v.as_str()) {
            let Some(fp_vars) = pad_sets
                .choice_fps
                .get(v.as_str())
                .expect("choice footprints")
                .iter()
                .find(|f| f.layer == terminal.layer)
            else {
                continue;
            };
            any_dynamic_on_layer = true;
            let orient_rows = pad_sets
                .option_orient_rows
                .get(v.as_str())
                .expect("option orient rows");
            let first_box = pad_box_on_layer(&by_opt_orients[0][0], &terminal.layer)
                .map(|r| round_out_region(r, grid))
                .expect("pad on pin layer");
            if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                return Err(site_budget_error(
                    &site_desc,
                    first_box.width(),
                    first_box.height(),
                    rects.len(),
                    rects.len(),
                    "maximal-rectangle cover",
                    MAX_SITE_MAXIMAL_RECTS,
                ));
            }
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(by_opt_orients.len());
            for orients_k in by_opt_orients {
                let mut per_k = Vec::with_capacity(orients_k.len());
                for shapes in orients_k {
                    let found =
                        orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                    let mut flat = Vec::new();
                    for (idx, wname, diffs) in found {
                        flat.extend(diffs.iter().cloned());
                        by_within
                            .setdefault(idx, || (wname, Vec::new()))
                            .1
                            .push(diffs);
                    }
                    per_k.push(flat);
                }
                orient_end.push(per_k);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            if choice.options.len() == 1 {
                let orients = &by_opt_orients[0];
                let mut surviving_rects: Vec<Rect> = Vec::new();
                let mut options: Vec<Vec<Wide>> = Vec::new();
                for (o, shapes) in orients.iter().enumerate() {
                    let fp_grid = round_out_region(
                        pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                        grid,
                    );
                    for (j, r) in rects.iter().enumerate() {
                        if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some() {
                            if !surviving_rects.contains(r) {
                                surviving_rects.push(*r);
                            }
                            let mut diffs = if orients.len() > 1 {
                                orient_rows[0][o].clone()
                            } else {
                                Vec::new()
                            };
                            diffs.extend(orient_end[0][o].iter().cloned());
                            diffs.extend(make_edge_diffs(
                                v,
                                fp_vars,
                                r,
                                &format!("site orientation {} rectangle {}", o + 1, j + 1),
                            ));
                            options.push(diffs);
                        }
                    }
                }
                if options.is_empty() {
                    let raw =
                        pad_box_on_layer(&orients[0], &terminal.layer).expect("pad on pin layer");
                    let w_label = site_way_label(way(&choice.options[0]));
                    option_rows.drop(
                        &vec![(choice.name.clone(), 0)],
                        &format!(
                            "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                             maximal rectangle of the nonrectangular site",
                            um(raw.width()),
                            um(raw.height()),
                            raw.width(),
                            raw.height(),
                        ),
                    );
                } else if let [only] = options.as_slice() {
                    for d in only {
                        add(constraints, d)?;
                    }
                } else {
                    total_options += options.len();
                    if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                        return Err(site_budget_error(
                            &site_desc,
                            first_box.width(),
                            first_box.height(),
                            rects.len(),
                            total_options,
                            "site-containment options",
                            MAX_SITE_CONTAINMENT_OPTIONS,
                        ));
                    }
                    let outer =
                        Rect::bounding(surviving_rects.iter().copied()).expect("surviving rects");
                    for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                        add(constraints, &d)?;
                    }
                    let outer_span = (i128::from(outer.x1) - i128::from(outer.x0))
                        .max(i128::from(outer.y1) - i128::from(outer.y0));
                    let big = (outer_span.max(max_diff_span(&options)) + 2 * grid).max(grid);
                    let reason = format!(
                        "{site_desc}: {v} pad orientation and placement within a maximal \
                         rectangle of the site"
                    );
                    constraints.one_of(
                        &format!("site_pad.{}", encoded_key(&[name, v])),
                        Chooses::SiteRect,
                        &options,
                        &reason,
                        &[name.to_string(), v.clone()],
                        big,
                        None,
                    )?;
                }
            } else {
                let mut usable_opts: Vec<usize> = Vec::new();
                let mut all_surviving_rects: Vec<Rect> = Vec::new();
                for (k, orients_k) in by_opt_orients.iter().enumerate() {
                    let mut k_rects: Vec<Rect> = Vec::new();
                    let mut combos: Vec<Vec<Wide>> = Vec::new();
                    for (o, shapes) in orients_k.iter().enumerate() {
                        let fp_grid = round_out_region(
                            pad_box_on_layer(shapes, &terminal.layer).expect("pad on pin layer"),
                            grid,
                        );
                        for (j, r) in rects.iter().enumerate() {
                            if rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid)
                                .is_some()
                            {
                                if !k_rects.contains(r) {
                                    k_rects.push(*r);
                                }
                                let mut diffs = if orients_k.len() > 1 {
                                    orient_rows[k][o].clone()
                                } else {
                                    Vec::new()
                                };
                                diffs.extend(orient_end[k][o].iter().cloned());
                                diffs.extend(make_edge_diffs(
                                    v,
                                    fp_vars,
                                    r,
                                    &format!("site orientation {} rectangle {}", o + 1, j + 1),
                                ));
                                combos.push(diffs);
                            }
                        }
                    }
                    if combos.is_empty() {
                        let raw = pad_box_on_layer(&orients_k[0], &terminal.layer)
                            .expect("pad on pin layer");
                        let w_label = site_way_label(way(&choice.options[k]));
                        option_rows.drop(
                            &vec![(choice.name.clone(), k)],
                            &format!(
                                "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                                 maximal rectangle of the nonrectangular site",
                                um(raw.width()),
                                um(raw.height()),
                                raw.width(),
                                raw.height(),
                            ),
                        );
                    } else if !choice.left_out.contains(&way(&choice.options[k]))
                        && !option_rows
                            .dropped
                            .get(choice.name.as_str())
                            .is_some_and(|d| d.contains_key(&k))
                    {
                        usable_opts.push(k);
                        for &r in &k_rects {
                            if !all_surviving_rects.contains(&r) {
                                all_surviving_rects.push(r);
                            }
                        }
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else {
                            total_options += combos.len();
                            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                                return Err(site_budget_error(
                                    &site_desc,
                                    first_box.width(),
                                    first_box.height(),
                                    rects.len(),
                                    total_options,
                                    "site-containment options",
                                    MAX_SITE_CONTAINMENT_OPTIONS,
                                ));
                            }
                            let outer_k =
                                Rect::bounding(k_rects.iter().copied()).expect("surviving rects");
                            option_rows.of(&vec![(choice.name.clone(), k)]).extend(
                                make_edge_diffs(
                                    v,
                                    fp_vars,
                                    &outer_k,
                                    "site containment outer bounds",
                                ),
                            );
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!("site_pad.{}.{k}", encoded_key(&[name, v])),
                                options: combos,
                                reason: format!(
                                    "{site_desc}: {v} pad orientation and placement within a \
                                     maximal rectangle of the site"
                                ),
                                names: vec![name.to_string(), v.clone()],
                            });
                        }
                    }
                }
                if usable_opts.is_empty() {
                    if let Some(b) = site.region.bounds() {
                        for d in [
                            Wide::new(
                                frame,
                                &format!("{name}.x"),
                                i128::from(b.x0) - frame_at,
                                &format!("{site_desc}: site outer lower x"),
                                &[name],
                            ),
                            Wide::new(
                                &format!("{name}.x"),
                                frame,
                                frame_at - i128::from(b.x1),
                                &format!("{site_desc}: site outer upper x"),
                                &[name],
                            ),
                            Wide::new(
                                row,
                                &format!("{name}.y"),
                                i128::from(b.y0) - row_at,
                                &format!("{site_desc}: site outer lower y"),
                                &[name],
                            ),
                            Wide::new(
                                &format!("{name}.y"),
                                row,
                                row_at - i128::from(b.y1),
                                &format!("{site_desc}: site outer upper y"),
                                &[name],
                            ),
                        ] {
                            add(constraints, &d)?;
                        }
                    }
                } else {
                    let outer = Rect::bounding(all_surviving_rects.iter().copied())
                        .expect("surviving rects");
                    for d in make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds") {
                        add(constraints, &d)?;
                    }
                }
            }
        } else {
            let opt_pads = pad_sets
                .option_pads
                .get(v.as_str())
                .expect("a via's pads by option");
            let layer_pads_by_opt: Vec<Vec<Region>> = opt_pads
                .iter()
                .map(|shapes| {
                    shapes
                        .iter()
                        .filter(|s| s.layer == terminal.layer)
                        .map(|s| Region::of(&s.rect))
                        .collect()
                })
                .collect();
            if layer_pads_by_opt.iter().any(|p| !p.is_empty()) {
                any_dynamic_on_layer = true;
                if layer_pads_by_opt.iter().all(|p| *p == layer_pads_by_opt[0]) {
                    // Identical across all cut options (including single-option draw pass):
                    // treat each pad as a fixed footprint.
                    for &fp in &layer_pads_by_opt[0] {
                        push_fixed(fp);
                    }
                } else {
                    // Pad edges vary across cut options: fix pad edges via `$pad.*`
                    // (`choice_fps`) and constrain those edges to fit one surviving
                    // maximal rectangle so construction and position are chosen jointly.
                    let opt_boxes: Vec<Region> = layer_pads_by_opt
                        .iter()
                        .map(|ps| {
                            let raw = ps
                                .iter()
                                .copied()
                                .reduce(|a, b| Region {
                                    x0: a.x0.min(b.x0),
                                    y0: a.y0.min(b.y0),
                                    x1: a.x1.max(b.x1),
                                    y1: a.y1.max(b.y1),
                                })
                                .expect("pad on pin layer");
                            round_out_region(raw, grid)
                        })
                        .collect();
                    if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                        return Err(site_budget_error(
                            &site_desc,
                            opt_boxes[0].width(),
                            opt_boxes[0].height(),
                            rects.len(),
                            rects.len(),
                            "maximal-rectangle cover",
                            MAX_SITE_MAXIMAL_RECTS,
                        ));
                    }
                    let mut usable_opts: Vec<usize> = Vec::new();
                    for (k, &fp_grid) in opt_boxes.iter().enumerate() {
                        let fits_any = rects.iter().any(|r| {
                            rect_bounds_for_footprint(r, fp_grid, frame_at, row_at, grid).is_some()
                        });
                        if !fits_any {
                            let raw = layer_pads_by_opt[k]
                                .iter()
                                .copied()
                                .reduce(|a, b| Region {
                                    x0: a.x0.min(b.x0),
                                    y0: a.y0.min(b.y0),
                                    x1: a.x1.max(b.x1),
                                    y1: a.y1.max(b.y1),
                                })
                                .expect("pad on pin layer");
                            let w_label = site_way_label(way(&choice.options[k]));
                            option_rows.drop(
                                &vec![(choice.name.clone(), k)],
                                &format!(
                                    "{site_desc}: {w_label} ({} um x {} um / {} x {} nm) fits no \
                                     maximal rectangle of the nonrectangular site",
                                    um(raw.width()),
                                    um(raw.height()),
                                    raw.width(),
                                    raw.height(),
                                ),
                            );
                        } else if !choice.left_out.contains(&way(&choice.options[k]))
                            && !option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            usable_opts.push(k);
                        }
                    }
                    if usable_opts.is_empty() {
                        // Every option of this choice was dropped via `option_rows.drop`
                        // above; keep `(name.x, name.y)` anchored to the site's bounds
                        // during discovery before `choose_cuts` reports the refusal.
                        if let Some(b) = site.region.bounds() {
                            for d in [
                                Wide::new(
                                    frame,
                                    &format!("{name}.x"),
                                    i128::from(b.x0) - frame_at,
                                    &format!("{site_desc}: site outer lower x"),
                                    &[name],
                                ),
                                Wide::new(
                                    &format!("{name}.x"),
                                    frame,
                                    frame_at - i128::from(b.x1),
                                    &format!("{site_desc}: site outer upper x"),
                                    &[name],
                                ),
                                Wide::new(
                                    row,
                                    &format!("{name}.y"),
                                    i128::from(b.y0) - row_at,
                                    &format!("{site_desc}: site outer lower y"),
                                    &[name],
                                ),
                                Wide::new(
                                    &format!("{name}.y"),
                                    row,
                                    row_at - i128::from(b.y1),
                                    &format!("{site_desc}: site outer upper y"),
                                    &[name],
                                ),
                            ] {
                                add(constraints, &d)?;
                            }
                        }
                    } else {
                        let surviving_rects: Vec<Rect> = rects
                            .iter()
                            .copied()
                            .filter(|r| {
                                usable_opts.iter().any(|&k| {
                                    rect_bounds_for_footprint(
                                        r,
                                        opt_boxes[k],
                                        frame_at,
                                        row_at,
                                        grid,
                                    )
                                    .is_some()
                                })
                            })
                            .collect();
                        let fp_vars = pad_sets
                            .choice_fps
                            .get(v.as_str())
                            .expect("choice footprints")
                            .iter()
                            .find(|f| f.layer == terminal.layer)
                            .expect("choice footprint on pin layer");
                        if let [only] = surviving_rects.as_slice() {
                            for d in make_edge_diffs(v, fp_vars, only, "site containment") {
                                add(constraints, &d)?;
                            }
                        } else if surviving_rects.len() >= 2 {
                            total_options += surviving_rects.len();
                            if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                                return Err(site_budget_error(
                                    &site_desc,
                                    opt_boxes[usable_opts[0]].width(),
                                    opt_boxes[usable_opts[0]].height(),
                                    rects.len(),
                                    total_options,
                                    "site-containment options",
                                    MAX_SITE_CONTAINMENT_OPTIONS,
                                ));
                            }
                            let outer = Rect::bounding(surviving_rects.iter().copied())
                                .expect("surviving rects");
                            for d in
                                make_edge_diffs(v, fp_vars, &outer, "site containment outer bounds")
                            {
                                add(constraints, &d)?;
                            }
                            let options: Vec<Vec<Wide>> = surviving_rects
                                .iter()
                                .enumerate()
                                .map(|(j, r)| {
                                    make_edge_diffs(
                                        v,
                                        fp_vars,
                                        r,
                                        &format!("site rectangle {}", j + 1),
                                    )
                                })
                                .collect();
                            let span = (i128::from(outer.x1) - i128::from(outer.x0))
                                .max(i128::from(outer.y1) - i128::from(outer.y0));
                            let big = (span + 2 * grid).max(grid);
                            let reason = format!(
                                "{site_desc}: {v} pad within a maximal rectangle of the site"
                            );
                            constraints.one_of(
                                &format!("site_pad.{}", encoded_key(&[name, v])),
                                Chooses::SiteRect,
                                &options,
                                &reason,
                                &[name.to_string(), v.clone()],
                                big,
                                None,
                            )?;
                        }
                    }
                }
            }
        }

        // 3. Optional matched-device cut enclosure footprints (`option_within`)
        //    guarded by the cut-choice option that introduces them.
        let opt_within = pad_sets
            .option_within
            .get(v.as_str())
            .expect("a via's squares");
        if choice.options.len() == 1 {
            if let Some(sq) = opt_within[0] {
                push_fixed(sq);
            }
        } else {
            for (k, maybe_sq) in opt_within.iter().enumerate() {
                let Some(sq) = *maybe_sq else {
                    continue;
                };
                if rects.len() > MAX_SITE_MAXIMAL_RECTS {
                    return Err(site_budget_error(
                        &site_desc,
                        sq.width(),
                        sq.height(),
                        rects.len(),
                        rects.len(),
                        "maximal-rectangle cover",
                        MAX_SITE_MAXIMAL_RECTS,
                    ));
                }
                let surviving: Vec<(i128, i128, i128, i128)> = rects
                    .iter()
                    .filter_map(|r| rect_bounds_for_footprint(r, sq, frame_at, row_at, grid))
                    .collect();
                if surviving.is_empty() {
                    let w_label = site_way_label(way(&choice.options[k]));
                    option_rows.drop(
                        &vec![(choice.name.clone(), k)],
                        &format!(
                            "{site_desc}: matched via {w_label} enclosure ({} um x {} um / \
                             {} x {} nm) fits no maximal rectangle of the nonrectangular site",
                            um(sq.width()),
                            um(sq.height()),
                            sq.width(),
                            sq.height(),
                        ),
                    );
                    continue;
                }
                let make_sq_diffs = |(low_x, high_x, low_y, high_y): (i128, i128, i128, i128),
                                     tag: &str| {
                    vec![
                        Wide::new(
                            frame,
                            &format!("{name}.x"),
                            low_x - frame_at,
                            &format!("{site_desc}: {v} {tag} lower x"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            &format!("{name}.x"),
                            frame,
                            frame_at - high_x,
                            &format!("{site_desc}: {v} {tag} upper x"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            row,
                            &format!("{name}.y"),
                            low_y - row_at,
                            &format!("{site_desc}: {v} {tag} lower y"),
                            &[name, v.as_str()],
                        ),
                        Wide::new(
                            &format!("{name}.y"),
                            row,
                            row_at - high_y,
                            &format!("{site_desc}: {v} {tag} upper y"),
                            &[name, v.as_str()],
                        ),
                    ]
                };
                if let [only] = surviving.as_slice() {
                    option_rows
                        .of(&vec![(choice.name.clone(), k)])
                        .extend(make_sq_diffs(*only, "matched site containment"));
                } else {
                    total_options += surviving.len();
                    if total_options > MAX_SITE_CONTAINMENT_OPTIONS {
                        return Err(site_budget_error(
                            &site_desc,
                            sq.width(),
                            sq.height(),
                            rects.len(),
                            total_options,
                            "site-containment options",
                            MAX_SITE_CONTAINMENT_OPTIONS,
                        ));
                    }
                    let min_lx = surviving.iter().map(|b| b.0).min().expect("surviving");
                    let max_hx = surviving.iter().map(|b| b.1).max().expect("surviving");
                    let min_ly = surviving.iter().map(|b| b.2).min().expect("surviving");
                    let max_hy = surviving.iter().map(|b| b.3).max().expect("surviving");
                    option_rows
                        .of(&vec![(choice.name.clone(), k)])
                        .extend(make_sq_diffs(
                            (min_lx, max_hx, min_ly, max_hy),
                            "matched site containment outer bounds",
                        ));
                    let options: Vec<Vec<Wide>> = surviving
                        .iter()
                        .enumerate()
                        .map(|(j, &b)| {
                            make_sq_diffs(b, &format!("matched site rectangle {}", j + 1))
                        })
                        .collect();
                    option_rows.site_choices.push(GuardedSiteChoice {
                        pick: vec![(choice.name.clone(), k)],
                        guard: None,
                        name: format!("site_within.{}.{k}", encoded_key(&[name, v])),
                        options,
                        reason: format!(
                            "{site_desc}: {v} matched enclosure ({} um x {} um) within a maximal \
                             rectangle of the site",
                            um(sq.width()),
                            um(sq.height()),
                        ),
                        names: vec![name.to_string(), v.clone()],
                    });
                }
            }
        }
    }

    if fixed.is_empty() && !any_dynamic_on_layer {
        // Exported pin with no incident segment/via on its layer: still keep
        // the contact point inside the exact nonrectangular site region.
        fixed.push(Region {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        });
    }
    for fp in fixed {
        constrain_fixed_footprint(
            name,
            &terminal.layer,
            &site_desc,
            &rects,
            fp,
            frame,
            frame_at,
            row,
            row_at,
            grid,
            &mut total_options,
            constraints,
        )?;
    }
    Ok(())
}

/// Each node where `anchors` holds it, across the rows from its pin's
/// row's offset, across the frames from its frame's, together with transverse
/// alignment and coinciding-bridge checks for opposing continuation anchors.
fn anchored_nodes<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    for (node, axis, value, reason) in graph_rows::anchors(&read.continuation_anchors) {
        let variable = format!("{node}.{axis}");
        // A wire that continues a strip or rail starts at the strip's middle
        // across (moving with its row or frame) and inset along its end.
        let bases = if axis == "y" {
            &held_rows.pin_rows
        } else {
            &held_rows.pin_frames
        };
        let base = bases.get(node.as_str()).map_or("$zero", String::as_str);
        let value = value - i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
        let named = names(&[&node]);
        constraints.add(base, &variable, value, &reason, &named, "")?;
        constraints.add(&variable, base, -value, &reason, &named, "")?;
    }
    if !read.continuation_anchors.is_empty() {
        let fixed = row_places::fixed_bases(held_rows.placed, &held_rows.free_rows)
            .map_err(Error::Layout)?;
        let by_pin: HashMap<&str, &proofs::ContinuationAnchor> = read
            .continuation_anchors
            .iter()
            .map(|a| (a.pin.as_str(), a))
            .collect();
        let mut checked_pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for a in &read.continuation_anchors {
            let Some((other_pin, seg_count)) = &a.meets_pin else {
                continue;
            };
            let Some(&b) = by_pin.get(other_pin.as_str()) else {
                continue;
            };
            let pair_key = if a.pin <= b.pin {
                (a.pin.clone(), b.pin.clone())
            } else {
                (b.pin.clone(), a.pin.clone())
            };
            if !checked_pairs.insert(pair_key) {
                continue;
            }
            // Canonical ordering of offers for order-independent diagnostics.
            let (first, second) = if (&a.offer_label, &a.pin) <= (&b.offer_label, &b.pin) {
                (a, b)
            } else {
                (b, a)
            };
            let (ax, ay, _) = graph_rows::anchor_point(first);
            let (bx, by, _) = graph_rows::anchor_point(second);

            // 1. Transverse alignment across shared continuation path.
            let (transverse_axis, at, bt, span_a, span_b) = if first.upright {
                (
                    "x",
                    ax,
                    bx,
                    (first.strip.x0, first.strip.x1),
                    (second.strip.x0, second.strip.x1),
                )
            } else {
                (
                    "y",
                    ay,
                    by,
                    (first.strip.y0, first.strip.y1),
                    (second.strip.y0, second.strip.y1),
                )
            };
            let t_bases = if transverse_axis == "y" {
                &held_rows.pin_rows
            } else {
                &held_rows.pin_frames
            };
            let base_a = t_bases
                .get(first.pin.as_str())
                .map_or("$zero", String::as_str);
            let base_b = t_bases
                .get(second.pin.as_str())
                .map_or("$zero", String::as_str);
            let off_a = i128::from(held_rows.rows_at.get(base_a).copied().unwrap_or(0));
            let off_b = i128::from(held_rows.rows_at.get(base_b).copied().unwrap_or(0));
            let a_in_base = at - off_a;
            let b_in_base = bt - off_b;
            if let Some(fixed_delta) = fixed.fixed_delta(transverse_axis, base_a, base_b) {
                let actual_diff = (b_in_base + fixed_delta) - a_in_base;
                if actual_diff != 0 {
                    return Err(Error::Layout(format!(
                        "shared continuation path between {} (terminal {}, {transverse_axis} = \
                         [{} um, {} um]) and {} (terminal {}, {transverse_axis} = [{} um, {} um]) \
                         cannot align: their relative {transverse_axis} positions are fixed and \
                         differ by {} um",
                        first.offer_label,
                        first.pin,
                        um(i128::from(span_a.0)),
                        um(i128::from(span_a.1)),
                        second.offer_label,
                        second.pin,
                        um(i128::from(span_b.0)),
                        um(i128::from(span_b.1)),
                        um(actual_diff.abs())
                    )));
                }
            } else {
                let reason = format!(
                    "continuations of {} ({}) and {} ({}) align on {transverse_axis}",
                    first.offer_label, first.pin, second.offer_label, second.pin
                );
                let named = names(&[&first.pin, &second.pin]);
                let rhs = a_in_base - b_in_base;
                constraints.add(base_a, base_b, rhs, &reason, &named, "")?;
                constraints.add(base_b, base_a, -rhs, &reason, &named, "")?;
            }

            // 2. Longitudinal coinciding / too-short explicit bridge check when fixed.
            let (low_end, high_end) = if matches!(a.outward, "right" | "up") {
                (a, b)
            } else {
                (b, a)
            };
            let (lx, ly, _) = graph_rows::anchor_point(low_end);
            let (hx, hy, _) = graph_rows::anchor_point(high_end);
            let (long_axis, lo_coord, hi_coord) = if low_end.upright {
                ("y", ly, hy)
            } else {
                ("x", lx, hx)
            };
            let l_bases = if long_axis == "y" {
                &held_rows.pin_rows
            } else {
                &held_rows.pin_frames
            };
            let base_lo = l_bases
                .get(low_end.pin.as_str())
                .map_or("$zero", String::as_str);
            let base_hi = l_bases
                .get(high_end.pin.as_str())
                .map_or("$zero", String::as_str);
            let off_lo = i128::from(held_rows.rows_at.get(base_lo).copied().unwrap_or(0));
            let off_hi = i128::from(held_rows.rows_at.get(base_hi).copied().unwrap_or(0));
            if let Some(fixed_delta) = fixed.fixed_delta(long_axis, base_lo, base_hi) {
                let delta = ((hi_coord - off_hi) + fixed_delta) - (lo_coord - off_lo);
                let grid = i128::from(read.tech.grid());
                let min_len = i128::try_from(*seg_count).unwrap_or(1) * grid;
                if delta == 0 {
                    return Err(Error::Layout(format!(
                        "explicit continuation bridge between {} (terminal {}) and {} (terminal \
                         {}): both continuation anchors coincide at {long_axis} = {} um (strip \
                         depth equals half width); join the abutting ends directly at the seam \
                         without an explicit bridge segment, or leave a gap of at least one grid \
                         step ({} nm)",
                        first.offer_label,
                        first.pin,
                        second.offer_label,
                        second.pin,
                        um(lo_coord),
                        read.tech.grid()
                    )));
                }
                if delta < min_len {
                    return Err(Error::Layout(format!(
                        "explicit continuation bridge between {} (terminal {}, anchor {long_axis} \
                         = {} um) and {} (terminal {}, anchor {long_axis} = {} um) has fixed \
                         anchor separation {} um, less than the minimum positive bridge length \
                         ({} nm)",
                        low_end.offer_label,
                        low_end.pin,
                        um(lo_coord),
                        high_end.offer_label,
                        high_end.pin,
                        um(hi_coord),
                        um(delta),
                        min_len
                    )));
                }
            }
        }
    }
    Ok(())
}

/// A room of an end pad as the cell's edge holds it (`at_the_edge`): the
/// pad that G13 would draw, without what the room keeps for a line of
/// another net's that G13 widens toward it (`via_rows::widening`), as no
/// line widens beyond the edge.
fn at_the_edge(tech: &Tech, room: Shape) -> Result<Shape, Error> {
    let by = via_rows::widening(tech, &room.layer)?;
    let by = i64::try_from(by).expect("a widening within the rules' 64 bits");
    let r = room.rect;
    Ok(Shape::new(
        &room.layer,
        Rect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by),
        &room.net,
    ))
}

/// The cell's edges, beyond every node's pads, by option where the solve
/// chooses them (`edges`).
fn cell_edges<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    boxed: bool,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    // The cell's edges hold each choice's pads at each node where its
    // option holds, an edge being a max of the pads, and always as far as
    // the least of each group's reach, which any way does, read by the
    // groups that the vias form without statements, each alone
    // (`free_groups`).
    let mut by_option: Ordered<String, Vec<Pick>> = Ordered::new();
    for (node, _) in pad_sets.choice_at.iter() {
        let picks = pad_sets
            .choices_at(&[node.as_str()])
            .iter()
            .flat_map(|c| (0..c.options.len()).map(move |k| vec![(c.name.clone(), k)]))
            .collect();
        by_option.insert(node.clone(), picks);
    }
    let mut least: Ordered<String, Vec<Vec<Pick>>> = Ordered::new();
    for (node, _) in pad_sets.choice_at.iter() {
        let groups = via_rows::free_groups(&pad_sets.choices_at(&[node.as_str()]), node)?;
        least.insert(
            node.clone(),
            groups.into_iter().map(|(_, picks)| picks).collect(),
        );
    }
    let mut flat: Ordered<String, Vec<Pick>> = Ordered::new();
    for (n, picks) in by_option.iter() {
        let mut all = picks.clone();
        all.extend(of(&least, n).iter().flatten().cloned());
        flat.insert(n.clone(), all);
    }
    let mut edge_rows: HashMap<String, Vec<Vec<Wide>>> = flat
        .iter()
        .map(|(n, picks)| (n.clone(), vec![Vec::new(); picks.len()]))
        .collect();
    // Each node's pads with the rooms of its vias' end pads, which the
    // edges hold as the pads (decisions/routing.md, "The lowering
    // keeps the room of the end pad ..."). When a via keeps its pad
    // orientation open on a nonrectangular site's layer, exclude that pad
    // from the fixed-offset edge bounds below and bound its symbolic
    // `$pad.*` edges directly against the active cell edges instead.
    let caps_without_orient = |node: &str, pick: Option<&Pick>| -> Vec<Shape> {
        let mut out: Vec<Shape> = pad_sets.fixed_caps(node).cloned().collect();
        let layers = pad_sets.layers.get(node).expect("a node's metals");
        for v in pad_sets.fixed_orient_at.get(node).into_iter().flatten() {
            let orient_layers = pad_sets.orient_layers.get(v.as_str());
            let shapes = &pad_sets
                .fixed_orient_pads
                .get(v.as_str())
                .expect("fixed orient pads")[0];
            out.extend(
                shapes
                    .iter()
                    .filter(|s| {
                        (node == v || layers.contains(&s.layer))
                            && !orient_layers.is_some_and(|ls| ls.contains(&s.layer))
                    })
                    .cloned(),
            );
        }
        for v in pad_sets.choice_at.get(node).into_iter().flatten() {
            let orient_layers = pad_sets.orient_layers.get(v.as_str());
            let choice = &pad_sets
                .chosen_of
                .get(v.as_str())
                .expect("a via's choice")
                .0;
            let k = match pick {
                Some(pick) => match picked(pick, &choice.name) {
                    Some(k) => k,
                    None => continue,
                },
                None => 0,
            };
            let option = &pad_sets
                .option_pads
                .get(v.as_str())
                .expect("a via's pads by option")[k];
            out.extend(
                option
                    .iter()
                    .filter(|s| {
                        (node == v || layers.contains(&s.layer))
                            && !orient_layers.is_some_and(|ls| ls.contains(&s.layer))
                    })
                    .cloned(),
            );
        }
        out
    };
    let mut options: Ordered<String, Vec<Vec<Shape>>> = Ordered::new();
    for (n, picks) in flat.iter() {
        options.insert(
            n.clone(),
            picks
                .iter()
                .map(|pick| -> Result<Vec<Shape>, Error> {
                    let mut caps = if pad_sets.orient_layers.is_empty() {
                        pad_sets.caps_of(n, pick)
                    } else {
                        caps_without_orient(n, Some(pick))
                    };
                    for room in pad_sets.rooms_at(n, Some(pick)) {
                        caps.push(at_the_edge(read.tech, room)?);
                    }
                    Ok(caps)
                })
                .collect::<Result<Vec<_>, Error>>()?,
        );
    }
    let mut caps = if pad_sets.orient_layers.is_empty() {
        pad_sets.caps.clone()
    } else {
        let mut filtered: Ordered<String, Vec<Shape>> = Ordered::new();
        for (node, _) in pad_sets.caps.iter() {
            filtered.insert(node.clone(), caps_without_orient(node, None));
        }
        filtered
    };
    for (node, _) in pad_sets.room_at.iter() {
        let rooms = pad_sets.rooms_at(node, None);
        if !rooms.is_empty() {
            let held = caps.get_mut(node.as_str()).expect("a node's pads");
            for room in rooms {
                held.push(at_the_edge(read.tech, room)?);
            }
        }
    }
    let mut edge_option = |node: &str, i: usize, difference: Wide| {
        edge_rows.get_mut(node).expect("a node's options' rows")[i].push(difference);
    };
    let boundaries: Vec<_> = read.boundaries.iter().map(|(_, b)| b).collect();
    graph_rows::edges(
        read.request,
        constraints,
        &caps,
        &boundaries,
        held_rows.placed,
        Some(&held_rows.rows_at),
        Some(&options),
        Some(&mut edge_option),
        boxed,
        read.tech,
    )?;
    if !pad_sets.orient_layers.is_empty() {
        let abutting: BTreeSet<&str> = read
            .request
            .placed
            .abutting
            .iter()
            .map(|e| e.name())
            .collect();
        for (v, layers) in pad_sets.orient_layers.iter() {
            for layer in layers {
                let Some(fp) = pad_sets
                    .choice_fps
                    .get(v.as_str())
                    .or_else(|| pad_sets.fixed_orient_fps.get(v.as_str()))
                    .and_then(|fps| fps.iter().find(|f| f.layer == *layer))
                else {
                    continue;
                };
                let margin = if !abutting.is_empty() {
                    let mut widest: i128 = 0;
                    if let Some(by_opt) = pad_sets.option_orientations.get(v.as_str()) {
                        for s in by_opt
                            .iter()
                            .flatten()
                            .flatten()
                            .filter(|s| s.layer == *layer)
                        {
                            let w = (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                                .min(i128::from(s.rect.y1) - i128::from(s.rect.y0));
                            widest = widest.max(w);
                        }
                    } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v.as_str()) {
                        for s in orients.iter().flatten().filter(|s| s.layer == *layer) {
                            let w = (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                                .min(i128::from(s.rect.y1) - i128::from(s.rect.y0));
                            widest = widest.max(w);
                        }
                    }
                    if widest > 0 {
                        graph_rows::end_margin(read.tech, layer, &fp.net, widest)?
                    } else {
                        0
                    }
                } else {
                    0
                };
                for (side, axis, outward) in [
                    ("left", "x", false),
                    ("right", "x", true),
                    ("bottom", "y", false),
                    ("top", "y", true),
                ] {
                    for (edge, is_box) in
                        [(format!("$box.{side}"), true), (format!("${side}"), false)]
                    {
                        let held = if is_box {
                            constraints.cell_box.contains_key(edge.as_str())
                        } else {
                            constraints.extent.contains_key(edge.as_str())
                        };
                        if !held {
                            continue;
                        }
                        let keep_margin = if !is_box && abutting.contains(side) {
                            margin
                        } else {
                            0
                        };
                        let whose = if is_box { "cell's box's" } else { "cell's" };
                        let reason = format!("{v} within the {whose} {side} edge");
                        let named = names(&[v.as_str()]);
                        if outward {
                            let expr = if axis == "x" { &fp.x1 } else { &fp.y1 };
                            constraints.add(
                                &expr.variable,
                                &edge,
                                expr.offset + keep_margin,
                                &reason,
                                &named,
                                "",
                            )?;
                        } else {
                            let expr = if axis == "x" { &fp.x0 } else { &fp.y0 };
                            constraints.add(
                                &edge,
                                &expr.variable,
                                -expr.offset + keep_margin,
                                &reason,
                                &named,
                                "",
                            )?;
                        }
                    }
                }
            }
        }
    }
    for (node, picks) in by_option.iter() {
        let rows = edge_rows
            .get(node.as_str())
            .expect("a node's options' rows");
        let mut at = picks.len();
        for group in of(&least, node) {
            let free = &rows[at..at + group.len()];
            at += group.len();
            for difference in via_rows::edge_bounds(free) {
                add(constraints, &difference)?;
            }
        }
        for (pick, differences) in picks.iter().zip(rows) {
            option_rows.of(pick).extend(differences.iter().cloned());
        }
    }
    Ok(())
}

/// The footprints of each node, segment and object, which the orders keep
/// apart (`OrderSpaces`): a node's pads, then its wires' caps, the pads first,
/// as a meeting reads them (`graph_rows::order_differences`), a segment's own
/// and its ends', and
/// an object's box, which moves with its row and frame; and each segment's
/// own, which an order of its items' own shapes keeps apart
/// (`SpatialOrder.own`).
type Extents = (
    Ordered<String, Vec<Footprint>>,
    Ordered<String, Vec<Footprint>>,
);

fn extents(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    footprints: &[Footprint],
    local_segments: &Ordered<String, Footprint>,
) -> Extents {
    let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
    for n in &read.names {
        extents.insert(n.clone(), Vec::new());
    }
    let routed = footprints
        .iter()
        .filter(|f| !local_segments.contains_key(f.owner.as_str()))
        .chain(local_segments.iter().map(|(_, f)| f));
    for f in routed {
        // A routed footprint belongs to a checked node or segment, each
        // initialized in `extents` from `read.names` above.
        let owner = f.object();
        extents
            .get_mut(owner)
            .unwrap_or_else(|| panic!("footprint owner {owner} is absent from the checked graph"))
            .push(f.clone());
    }
    for n in &read.graph.nodes {
        let name = proofs::name(n);
        let joins = BTreeSet::from([of(&read.alias, name).clone()]);
        let mut found: Vec<Footprint> = pad_sets
            .fixed_caps(name)
            .map(|s| placing::at(name, name, s, joins.clone()))
            .collect();
        for v in pad_sets.fixed_orient_at.get(name).into_iter().flatten() {
            let layers = read.layers.get(name).expect("a node's metals");
            for f in of(&pad_sets.fixed_orient_fps, v) {
                if name == v {
                    found.push(f.clone());
                } else if layers.contains(&f.layer) {
                    found.push(Footprint {
                        owner: name.to_string(),
                        ..f.clone()
                    });
                }
            }
        }
        for v in pad_sets.choice_at.get(name).into_iter().flatten() {
            let layers = read.layers.get(name).expect("a node's metals");
            for f in of(&pad_sets.choice_fps, v) {
                if name == v {
                    found.push(f.clone());
                } else if layers.contains(&f.layer) {
                    found.push(Footprint {
                        owner: name.to_string(),
                        ..f.clone()
                    });
                }
            }
        }
        extents
            .get_mut(name)
            .expect("a node's extents")
            .extend(found);
    }
    let mut own: Ordered<String, Vec<Footprint>> = Ordered::new();
    for s in &read.graph.segments {
        own.insert(s.name.clone(), of(&extents, &s.name).clone());
    }
    for s in &read.graph.segments {
        let mut ends = of(&extents, &s.start).clone();
        ends.extend(of(&extents, &s.end).iter().cloned());
        extents
            .get_mut(s.name.as_str())
            .expect("a segment's extents")
            .extend(ends);
    }
    for (name, o) in read.objects.iter() {
        // Across the rows, from the offset of the row that the object is
        // of; across the frames, from its frame's.
        let rect = o.rect;
        let row = held_rows
            .object_rows
            .get(name.as_str())
            .filter(|r| !r.is_empty());
        let at = row.map_or(0, |r| {
            held_rows.rows_at.get(r.as_str()).copied().unwrap_or(0)
        });
        let across = held_rows
            .object_frames
            .get(name.as_str())
            .map_or("$zero", String::as_str);
        let dx = i128::from(held_rows.rows_at.get(across).copied().unwrap_or(0));
        let at = i128::from(at);
        let up = row.map_or("$zero", String::as_str);
        extents.insert(
            name.clone(),
            vec![Footprint {
                owner: name.clone(),
                layer: String::new(),
                net: String::new(),
                x0: Expr::new(across, i128::from(rect.x0) - dx),
                y0: Expr::new(up, i128::from(rect.y0) - at),
                x1: Expr::new(across, i128::from(rect.x1) - dx),
                y1: Expr::new(up, i128::from(rect.y1) - at),
                joins: BTreeSet::new(),
                of: Vec::new(),
            }],
        );
    }
    (extents, own)
}

/// The rooms of the end pads of each node and segment, which the orders
/// keep apart from other nets' shapes as they keep the items' footprints
/// (`room_extents`; `graph_rows::OrderSpaces`): a via's at the via, and
/// those on the metals that its pin or junction reaches there too, as its
/// pads are; and a segment's ends', as its extents hold its ends' pads.
/// None of an object's.
fn room_extents(read: &Read, pad_sets: &Pads) -> Ordered<String, Vec<Footprint>> {
    let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
    if pad_sets.end_rooms.is_empty() {
        return rooms;
    }
    for n in &read.graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(found) = pad_sets.end_rooms.get(via.name.as_str()) else {
            continue;
        };
        rooms
            .setdefault(via.name.clone(), Vec::new)
            .extend(found.iter().cloned());
        if let Some(at) = &via.at {
            let layers = read.layers.get(at.as_str()).expect("a node's metals");
            let held: Vec<Footprint> = found
                .iter()
                .filter(|f| layers.contains(&f.layer))
                .map(|f| Footprint {
                    owner: at.clone(),
                    ..f.clone()
                })
                .collect();
            if !held.is_empty() {
                rooms.setdefault(at.clone(), Vec::new).extend(held);
            }
        }
    }
    for s in &read.graph.segments {
        let mut ends: Vec<Footprint> = Vec::new();
        for node in [&s.start, &s.end] {
            ends.extend(rooms.get(node.as_str()).into_iter().flatten().cloned());
        }
        if !ends.is_empty() {
            rooms.insert(s.name.clone(), ends);
        }
    }
    rooms
}

/// The graph's withins, each held in the one solve as the graph's orders
/// are, before them, each difference naming its item and its object, and
/// its within by its name as its source, as a correspondence's rows do, so
/// that a conflict says which within it holds. They are the IR's, which
/// every pass's assembly states, in the discovery problem too, so that the
/// orders' candidates, the keep-off and the arrays' selection read them, as
/// they read the graph's orders; no statement changes them. Each pass
/// states them so that its problem holds every layout that a later pass's
/// does, as a via's pads, and with them a flush end's place, depend on its
/// room for its cuts, which the passes learn in turn
/// (decisions/routing.md, "A column written within a band's ends
/// is held there by the IR's own relation, ..."):
///
/// - a within by its points (`Within.points`), a via's or a junction's
///   point or a segment's two ends' points, alike in every pass, the
///   discovery problem's too, as a point depends on no room
///   (`graph_rows::within_point_differences`);
/// - a segment's wire, its own footprint (`own`), which no room changes,
///   exactly in every pass (`graph_rows::within_differences`);
/// - a via in the single-cut pass (`dry`), which draws every via at one
///   cut before it knows which take two, by its point alone
///   (`graph_rows::within_point_differences`);
/// - a via whose cuts the pass chooses, by each option's own pads, exact,
///   which hold where it takes that option (`option_rows`), and by the
///   least that any of its options asks (`via_rows::edge_bounds`), which
///   holds whichever it takes, in the discovery problem too: its every
///   room's, whatever statements give it, as the pass reads every room
///   (`every_way`); with one option, the draw pass's, its pads exactly;
/// - any other via, whose pads the pass draws as they stay, exactly.
///
/// A via's held shapes are its own pads and cuts (`Pads::own`,
/// `option_pads`) about its point, never what else stands at its node. A
/// within by its points holds no shape, so none of the shapes' forms reads
/// it: it states no option's rows and no bound of the options'
/// (`via_rows::edge_bounds`), and the reading has refused one at an end or
/// on layers (`proofs::checked`).
#[allow(clippy::too_many_arguments)]
fn withins<S: Solver + Clone>(
    read: &Read,
    extents: &Ordered<String, Vec<Footprint>>,
    own: &Ordered<String, Vec<Footprint>>,
    pad_sets: &Pads,
    handled_withins: &BTreeSet<usize>,
    option_rows: &mut OptionRows,
    dry: bool,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    for (idx, within) in read.graph.withins.iter().enumerate() {
        if handled_withins.contains(&idx) {
            continue;
        }
        // The reading's check holds the item a via or a segment, or by
        // its points a junction too, and the object one of the
        // placement's (`proofs::checked`): a segment's own footprint is in
        // `own`, a via's pads in `pad_sets`, and an object's box in
        // `extents`.
        let object = extents
            .get(within.object.as_str())
            .and_then(|f| f.first())
            .expect("an object's box");
        let label = routing_ir::within_labelled(within);
        let item = within.item.as_str();
        let exact = |shapes: &[Shape]| -> Result<Vec<Wide>, Error> {
            let held: Vec<Footprint> = shapes
                .iter()
                .map(|s| placing::at(item, item, s, BTreeSet::new()))
                .collect();
            Ok(graph_rows::within_differences(
                within,
                &held,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?)
        };
        let stated: Vec<Wide> = if within.points {
            // A node's x, a via's or a junction's, is `<node>.x`; a
            // segment's ends are two nodes, held equal across a vertical
            // segment and apart along a horizontal one, so both stand
            // within.
            let points = match read.graph.segments.iter().find(|s| s.name == item) {
                Some(s) => vec![format!("{}.x", s.start), format!("{}.x", s.end)],
                None => vec![format!("{item}.x")],
            };
            graph_rows::within_point_differences(within, &points, object, &label, false)
        } else if let Some(wire) = own.get(item) {
            graph_rows::within_differences(
                within,
                wire,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if !dry && pad_sets.option_orientations.contains_key(item) {
            let fps = pad_sets
                .choice_fps
                .get(item)
                .expect("a choice via's footprints");
            graph_rows::within_differences(
                within,
                fps,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if !dry && pad_sets.fixed_orient_fps.contains_key(item) {
            let fps = pad_sets
                .fixed_orient_fps
                .get(item)
                .expect("a multi-orientation via's footprints");
            graph_rows::within_differences(
                within,
                fps,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if let Some((choice, _)) = pad_sets.chosen_of.get(item)
            && (!dry || choice.options.len() == 1)
        {
            let options = pad_sets
                .option_pads
                .get(item)
                .expect("a via's pads by option");
            let mut by_option: Vec<Vec<Wide>> = Vec::new();
            for pads in options {
                by_option.push(exact(pads)?);
            }
            if let [only] = by_option.as_slice() {
                only.clone()
            } else {
                let bounds = via_rows::edge_bounds(&by_option);
                for (k, rows) in by_option.into_iter().enumerate() {
                    option_rows.of(&vec![(choice.name.clone(), k)]).extend(rows);
                }
                bounds
            }
        } else if dry {
            graph_rows::within_point_differences(
                within,
                &[format!("{item}.x")],
                object,
                &label,
                true,
            )
        } else {
            exact(pad_sets.own.get(item).expect("a via's own pads"))?
        };
        for d in stated {
            constraints.add(
                &d.before,
                &d.after,
                d.distance,
                &d.reason,
                &d.names,
                &within.name,
            )?;
        }
    }
    Ok(())
}

/// The graph's distances, each held in the one solve as a within by its
/// points is, after the withins and before the orders, its two differences
/// naming its two items, and its distance by its name as their source, so
/// that a conflict says which distance it holds
/// (`graph_rows::distance_differences`). An item's point is a via's, a
/// junction's or a pin's, `<node>.x`, or `<node>.y` across y
/// (`Distance.across_y`), a pin's where the graph's segments meet it, which
/// its window holds within its terminal on both axes, from its row's offset
/// up and down (`windows`), or a segment's start's, which its end shares, as
/// the run holds them equal: a vertical one's x, a horizontal one's y; the
/// reading has refused any other item (`proofs::checked`). A point depends
/// on no room for a via's cuts, so every pass states them alike, the
/// discovery problem's and the single-cut pass's too, and so the orders'
/// candidates, the keep-off and the arrays' selection read them, as they
/// read a within's; no statement changes them. Across y the points of two
/// rows' things, or of two frames', are differences of the rows' offsets,
/// which are the solve's variables where the gaps are free, as every
/// relation of theirs is, so a distance across y bounds the gaps with no
/// code of its own, in the room's solve too, which takes these rows
/// (decisions/routing.md, "Two items of the graph are held at most a
/// distance apart, across x or across y, by the IR's own relation, ...").
fn distances<S: Solver + Clone>(
    read: &Read,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    for distance in &read.graph.distances {
        let axis = if distance.across_y { "y" } else { "x" };
        let point = |item: &str| match read.graph.segments.iter().find(|s| s.name == item) {
            Some(s) => format!("{}.{axis}", s.start),
            None => format!("{item}.{axis}"),
        };
        let label = routing_ir::distance_labelled(distance);
        let (first, second) = (point(&distance.first), point(&distance.second));
        for d in
            graph_rows::distance_differences(distance, &first, &second, &label, read.tech.grid())
        {
            constraints.add(
                &d.before,
                &d.after,
                d.distance,
                &d.reason,
                &d.names,
                &distance.name,
            )?;
        }
    }
    Ok(())
}

/// The least length along it of a pin piece on `layer`, `wide` across it,
/// that holds the pad on `layer` of a via of one cut from the conductor
/// next above, as a parent lands on the pin (`pin_length`): the pad's
/// shorter side where the piece is as wide as its longer, which the pad
/// then fits either way round, else its longer side where the piece is as
/// wide as its shorter, the pad along the piece, as the lowering lays a
/// parent's pad on a child's pin where only so it fits (`fits_pin`); with
/// the cut and the conductor above, by their names. None where the piece
/// is narrower than the pad either way, which no parent's via lands on
/// whatever its length, or where no conductor stands above `layer`.
fn pin_length(
    tech: &Tech,
    layer: &str,
    wide: i128,
) -> Result<Option<(i128, String, String)>, Error> {
    let conductors = tech.conductors();
    let Some(above) = conductors
        .iter()
        .position(|c| *c == layer)
        .and_then(|i| conductors.get(i + 1))
    else {
        return Ok(None);
    };
    let cut = &tech.pdk().layout.cuts[tech.cut_between(layer, above)?].name;
    let pad = primitives::via_pad(
        tech,
        layer,
        cut,
        primitives::default_horizontal(tech, layer),
    )?;
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    let (w, h) = (span(pad.x0, pad.x1), span(pad.y0, pad.y1));
    let (short, long) = (w.min(h), w.max(h));
    let length = if long <= wide {
        short
    } else if short <= wide {
        long
    } else {
        return Ok(None);
    };
    Ok(Some((length, cut.clone(), (*above).to_string())))
}

/// Each exported pin piece held at least as long along it as the pad of a
/// via from the conductor next above, wherever the piece is wide enough to
/// hold that pad across (`pin_length`), so that a parent lands on it: one
/// difference between the piece's two ends along it, the pad's length less
/// the piece's width, as its wire stands half its width past each end. The
/// piece is the export's segment, or with `run` the straight run that it is
/// in, one width; an export of a terminal alone is the rows', which the
/// lowering draws none of; one with `parts`, a rail's, is held whole
/// (`rail_pin_length`). Each piece's own width
/// says whether it holds the pad, so that two pins that a correspondence
/// pairs are held alike. It depends on no room for a via's cuts, so every
/// pass states it alike, the discovery problem's, the single-cut pass's
/// and the drawing request's, whose check holds its row as any other's; no
/// statement changes it, and the expansion and Stick's check read none of
/// it (decisions/routing.md, "A block whose pins a parent lands on draws
/// its pin columns a via's pad wide, ..."). Where its wire stands past a
/// free end of its run (`overhangs`), the piece is held from that far end,
/// as the pin is drawn to it.
fn pin_lengths<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    local_segments: &Ordered<String, Footprint>,
    overhangs: &[OverhangEnd],
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    // The far end past a segment's low or high end, by the segment.
    let far = |segment: &str, high: bool| -> Option<&str> {
        overhangs
            .iter()
            .find(|e| e.segment == segment && e.high == high)
            .map(|e| e.variable.as_str())
    };
    let tech = read.tech;
    // An export's parts are a rail's, a pin of it among them, or a
    // straight run's segments in turn, none a pin (`check_parts`).
    let railed = |e: &&graph_rust_proto::ledare::routing::Export| {
        std::iter::once(&e.segment)
            .chain(&e.parts)
            .any(|m| read.terminals.contains_key(m.as_str()))
    };
    for export in read
        .graph
        .exports
        .iter()
        .filter(|e| !e.parts.is_empty())
        .filter(railed)
    {
        rail_pin_length(read, held_rows, local_segments, export, constraints)?;
    }
    for export in read
        .graph
        .exports
        .iter()
        .filter(|e| e.parts.is_empty() || !railed(e))
    {
        let Some(segment) = read
            .graph
            .segments
            .iter()
            .find(|s| s.name == export.segment)
        else {
            continue;
        };
        // The runs hold every segment; one that none holds is a bug.
        let run = || {
            read.runs
                .iter()
                .find(|r| r.iter().any(|s| s.name == export.segment))
                .expect("a run of every segment")
        };
        let piece: Vec<&Segment> = if export.run {
            run().iter().collect()
        } else if !export.parts.is_empty() {
            // The parts' straight run's segments that they name, in turn
            // along it, as the reading holds them.
            run()
                .iter()
                .filter(|s| s.name == export.segment || export.parts.contains(&s.name))
                .collect()
        } else {
            vec![segment]
        };
        let (first, last) = (piece[0], piece[piece.len() - 1]);
        let wide = placing::wide(tech, first.width, &first.layer)?;
        let Some((length, cut, above)) = pin_length(tech, &first.layer, wide)? else {
            continue;
        };
        let along = if horizontal(first) { "x" } else { "y" };
        let (before, after) = if matches!(direction(first), "right" | "up") {
            (&first.start, &last.end)
        } else {
            (&last.end, &first.start)
        };
        let names: Vec<String> = piece.iter().map(|s| s.name.clone()).collect();
        let reason = format!(
            "pin of {}, {}: {} um long at least, the {cut} pad from {above} that its {} um \
             of {} hold across",
            export.net,
            names.join(", "),
            um(length),
            um(wide),
            first.layer
        );
        let from =
            far(&first.name, false).map_or_else(|| format!("{before}.{along}"), String::from);
        let to = far(&last.name, true).map_or_else(|| format!("{after}.{along}"), String::from);
        constraints.add(&from, &to, length - wide, &reason, &names, "")?;
    }
    Ok(())
}

/// An export with `parts`, a rail's pin and the segments that continue it,
/// held as one pin a pad long along the rail wherever the rail is a pad
/// wide across (`pin_length`): the rectangle that its members cover, from
/// its outer end on one side of the rail to its outer end on the other, as
/// the drawing makes one pin of it (`one_rectangle`). An outer end is the
/// far edge of a member segment that goes that way and that no member goes
/// on from, as a segment that continues the rail runs from its end or from
/// the end of the one before, outward; on a side where none goes, the
/// rail's own end, which moves with the rail's frame along x and with its
/// row along y, as the continuations' anchors do (`anchored_nodes`). A
/// difference for each pair of outer ends, of which there is one on each
/// side unless two members go the same way from different ends, when each
/// is held so. A rail that no segment continues is the rows' alone, which
/// the lowering draws none of, and takes none.
fn rail_pin_length<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    local_segments: &Ordered<String, Footprint>,
    export: &graph_rust_proto::ledare::routing::Export,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    let members: Vec<&str> = std::iter::once(export.segment.as_str())
        .chain(export.parts.iter().map(String::as_str))
        .collect();
    let segments: Vec<&Segment> = members
        .iter()
        .filter_map(|m| read.graph.segments.iter().find(|s| s.name == *m))
        .collect();
    // The reading holds a pin of the rail among the members, and every
    // member of one rail, so the first pin's rectangle is the rail's.
    let Some((pin, rail)) = members
        .iter()
        .find_map(|m| read.terminals.get(*m).map(|t| (*m, t)))
    else {
        return Ok(());
    };
    let Some(first) = segments.first() else {
        return Ok(());
    };
    let along_x = horizontal(first);
    let r = rail.rect;
    let (low, high, across) = if along_x {
        (r.x0, r.x1, i128::from(r.y1) - i128::from(r.y0))
    } else {
        (r.y0, r.y1, i128::from(r.x1) - i128::from(r.x0))
    };
    let Some((length, cut, above)) = pin_length(tech, &rail.layer, across)? else {
        return Ok(());
    };
    // The rail's end as a row of the solve: an offset from its frame's x or
    // its row's y, or from 0 where neither moves.
    let bases = if along_x {
        &held_rows.pin_frames
    } else {
        &held_rows.pin_rows
    };
    let base = bases.get(pin).map_or("$zero", String::as_str);
    let at = i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
    let rail_end = |edge: i64| Expr::new(base, i128::from(edge) - at);
    // Derive each side's outer end strictly from the resolved continuation
    // anchors leaving this rail (independent of each segment's authored
    // start-to-end orientation or intermediate via aliases), falling back to
    // the rail's own end when no member extends on that side.
    let rail_source = match of(&read.nodes, pin).kind.as_ref() {
        Some(Kind::Pin(p)) => p.source.as_str(),
        _ => return Ok(()),
    };
    let member_set: BTreeSet<&str> = segments.iter().map(|s| s.name.as_str()).collect();
    let mut lows: Vec<Expr> = Vec::new();
    let mut highs: Vec<Expr> = Vec::new();
    for anchor in &read.continuation_anchors {
        if anchor.source != rail_source {
            continue;
        }
        let Some(outermost) = anchor
            .path_segments
            .iter()
            .rev()
            .find(|s| member_set.contains(s.as_str()))
        else {
            continue;
        };
        let f = of(local_segments, outermost);
        match anchor.outward {
            "left" => lows.push(f.x0.clone()),
            "down" => lows.push(f.y0.clone()),
            "right" => highs.push(f.x1.clone()),
            _ => highs.push(f.y1.clone()),
        }
    }
    if lows.is_empty() {
        lows.push(rail_end(low));
    }
    if highs.is_empty() {
        highs.push(rail_end(high));
    }
    let names: Vec<String> = members.iter().map(|m| m.to_string()).collect();
    let reason = format!(
        "pin of {}, {}: {} um long at least, the {cut} pad from {above} that its {} um of {} \
         hold across",
        export.net,
        names.join(", "),
        um(length),
        um(across),
        rail.layer
    );
    for l in &lows {
        for h in &highs {
            constraints.add(
                &l.variable,
                &h.variable,
                length + l.offset - h.offset,
                &reason,
                &names,
                "",
            )?;
        }
    }
    Ok(())
}

/// The graph's orders (`graph_orders`), its correspondences, with the
/// wires' far ends past the runs' free ends (`overhangs`), and its
/// reaching ends' pulls, which break the solve's ties after the cell's
/// edges; the space that a layerless object keeps, what the orders keep
/// apart by, and the orders that the layout states of those that a picture
/// leaves open (`held_orders`).
#[allow(clippy::too_many_arguments)]
fn orders<'a, S: Solver + Clone>(
    read: &'a Read,
    held_rows: &RowsHeld,
    constraints: &mut Constraints<S>,
    extents: Ordered<String, Vec<Footprint>>,
    own: Ordered<String, Vec<Footprint>>,
    rooms: Ordered<String, Vec<Footprint>>,
    overhangs: &[OverhangEnd],
    clustered: Option<&Clusters>,
    choices: &[CutChoice],
    completing: bool,
) -> Result<(OrderSpaces<'a>, Vec<SpatialOrder>), Error> {
    let tech = read.tech;
    // The space that a layerless object keeps from everything, as the
    // layout draws two nets' shapes apart (`Tech::drawn_space`).
    let mut default_space: Option<i64> = None;
    for s in &read.graph.segments {
        let space = tech.drawn_space(&s.layer, None, LeastRows::default())?;
        default_space = Some(default_space.map_or(space, |most| most.max(space)));
    }
    let default_space = default_space.unwrap_or(tech.grid());
    // The arrays' rule, held by the rooms that the pass takes.
    let clusters = clustered.cloned().unwrap_or_default().held(choices);
    // The routing's pieces of metal as the graph joins them, on the layers
    // whose decks hold a wide piece wide whole.
    // A segment joins the nodes at its ends on its layer; a via at a pin or
    // a junction (`Via.at`) is that point's metal on each of its layers, as
    // a stub that ends at the junction ends at the via; a track landing
    // (`Via.on`) joins its track's ends on its track's layer (`landing_layer`);
    // and a copper group joins its members and covers on its layer.
    let aliased: Vec<(&str, &str, &str)> = read
        .alias
        .iter()
        .filter(|(node, point)| node != point)
        .flat_map(|(node, point)| {
            read.layers
                .get(node.as_str())
                .into_iter()
                .flatten()
                .map(move |layer| (node.as_str(), point.as_str(), layer.as_str()))
        })
        .collect();
    let landing_joins: Vec<(&str, &str, &str, &str)> = read
        .landings
        .iter()
        .filter_map(|(name, landing)| {
            let layer = landing_layer(landing)?;
            let track = of(&read.tracks, name);
            Some((
                name.as_str(),
                track.ends.0.as_str(),
                track.ends.1.as_str(),
                layer,
            ))
        })
        .collect();
    let copper_cover_owners: Vec<(String, &str, &str)> = read
        .graph
        .copper_groups
        .iter()
        .flat_map(|group| {
            let token = copper_token(&group.name);
            let first = group.members[0].as_str();
            let layer = group.layer.as_str();
            (0..group.covers.len()).map(move |k| (format!("{token}:{k}"), first, layer))
        })
        .collect();
    let copper_member_joins = read.graph.copper_groups.iter().flat_map(|group| {
        let first = group.members[0].as_str();
        let layer = group.layer.as_str();
        group
            .members
            .iter()
            .skip(1)
            .map(move |member| (first, member.as_str(), member.as_str(), layer))
    });
    let widths = PieceWidths::new(
        tech,
        read.graph
            .segments
            .iter()
            .map(|s| {
                (
                    s.name.as_str(),
                    s.start.as_str(),
                    s.end.as_str(),
                    s.layer.as_str(),
                )
            })
            .chain(
                aliased
                    .iter()
                    .map(|&(node, point, layer)| (node, node, point, layer)),
            )
            .chain(landing_joins.iter().copied())
            .chain(copper_member_joins)
            .chain(
                copper_cover_owners
                    .iter()
                    .map(|(cover, first, layer)| (cover.as_str(), *first, *first, *layer)),
            ),
        extents.iter().flat_map(|(_, fs)| fs.iter()),
    )?;
    let order_spaces = OrderSpaces {
        tech,
        extents,
        own,
        rooms,
        widened_by: &read.widened_by,
        objects: &read.objects,
        default_space,
        spaced: &read.spaced,
        clustered: clusters,
        gaps: RefCell::new(HashMap::new()),
        wide: RefCell::new(HashMap::new()),
        widths,
    };
    let stated_held = open_orders::held_orders(read.request, &read.graph, completing);
    graph_rows::graph_orders(constraints, &read.graph, &order_spaces, &stated_held)?;
    graph_rows::correspondences(
        constraints,
        &read.graph,
        &read.nodes,
        &read.terminals,
        &read.pin_sites,
        &held_rows.pin_rows,
        &held_rows.pin_frames,
        &held_rows.rows_at,
        overhangs,
    )?;
    let pulls = graph_rows::reach(constraints, &read.graph, &read.reaching);
    // The solve's own variables break its ties before the graph's
    // coordinates: the cell's edges, by side, then the pulls' distances as
    // reach adds them.
    let mut ties: Vec<String> = ["bottom", "left", "right", "top"]
        .iter()
        .map(|side| format!("${side}"))
        .collect();
    ties.extend(pulls);
    ties.append(&mut constraints.ties);
    constraints.ties = ties;
    let accesses = &read.graph.accesses;
    let unique: BTreeSet<&str> = accesses.iter().map(|a| a.name.as_str()).collect();
    if unique.len() != accesses.len()
        || accesses
            .iter()
            .any(|a| a.name.is_empty() || a.name.starts_with('$'))
    {
        return Err(Error::Layout("native accesses need unique names".into()));
    }
    Ok((order_spaces, stated_held))
}

/// Builds disjunctive containment-or-clearance options keeping an `access()`
/// landing via's `terminal_layer` pad `vp` either wholly inside one maximal
/// rectangle of checked child site `site` or strictly clear of `site` on
/// `side` (zero interior overlap), so the via never partially overhangs a
/// checked child site boundary.
#[allow(clippy::too_many_arguments)]
fn access_landing_options(
    access: &graph_rust_proto::ledare::routing::NativeAccess,
    side: AccessSide,
    site: &lowered_rows::SiteInfo,
    terminal_layer: &str,
    vp: Rect,
    frame: &str,
    frame_at: i128,
    row: &str,
    row_at: i128,
    grid: i128,
) -> Vec<Vec<Wide>> {
    let mut options: Vec<Vec<Wide>> = Vec::new();
    let Some(bounds) = site.region.bounds() else {
        return options;
    };
    let vx = format!("{}.x", access.landing);
    let vy = format!("{}.y", access.landing);
    let site_desc = site.describe(&access.pin, terminal_layer);
    let names = [
        access.name.as_str(),
        access.pin.as_str(),
        access.landing.as_str(),
    ];
    let fp = Region::of(&vp);
    let ceil_div = |n: i128| -floor_div_wide(-n, grid);

    // 1. Landing pad wholly inside one maximal rectangle of the site.
    for (j, r) in site.region.maximal_rectangles().iter().enumerate() {
        if let Some((lx, hx, ly, hy)) = rect_bounds_for_footprint(r, fp, frame_at, row_at, grid) {
            let tag = format!("{} landing inside site rectangle {}", access.landing, j + 1);
            options.push(vec![
                Wide::new(
                    frame,
                    &vx,
                    lx - frame_at,
                    &format!("{site_desc}: {tag} lower x"),
                    &names,
                ),
                Wide::new(
                    &vx,
                    frame,
                    frame_at - hx,
                    &format!("{site_desc}: {tag} upper x"),
                    &names,
                ),
                Wide::new(
                    row,
                    &vy,
                    ly - row_at,
                    &format!("{site_desc}: {tag} lower y"),
                    &names,
                ),
                Wide::new(
                    &vy,
                    row,
                    row_at - hy,
                    &format!("{site_desc}: {tag} upper y"),
                    &names,
                ),
            ]);
        }
    }

    // 2. Landing pad escaped strictly clear of `site.region` on `side`:
    //    compute the exact maximal empty rectangles of `R^2 \ site.region`
    //    using a 1 nm sentinel box around `bounds` (edges touching the sentinel
    //    remain unbounded). This uniformly covers escaping strictly clear of
    //    the entire site, stepped corners, C-shape cavities, and ring holes.
    if !matches!(side, AccessSide::DOWN | AccessSide::UP) {
        return options;
    }
    let outer = Rect::new(
        bounds.x0.saturating_sub(1),
        bounds.y0.saturating_sub(1),
        bounds.x1.saturating_add(1),
        bounds.y1.saturating_add(1),
    );
    let complement = site.region.complement_in(&outer);
    for r in complement.maximal_rectangles() {
        let lo_x = (r.x0 > outer.x0).then_some(r.x0);
        let hi_x = (r.x1 < outer.x1).then_some(r.x1);
        let lo_y = (r.y0 > outer.y0).then_some(r.y0);
        let hi_y = (r.y1 < outer.y1).then_some(r.y1);
        let matches_side = match side {
            AccessSide::DOWN => hi_y.is_some(),
            AccessSide::UP => lo_y.is_some(),
            _ => false,
        };
        if !matches_side
            || !lo_x.is_none_or(|x| x < bounds.x1)
            || !hi_x.is_none_or(|x| x > bounds.x0)
        {
            continue;
        }
        if let (Some(lx0), Some(hx1)) = (lo_x, hi_x) {
            let dx_lo = ceil_div(i128::from(lx0) - fp.x0 - frame_at);
            let dx_hi = ceil_div(frame_at - (i128::from(hx1) - fp.x1));
            if dx_lo + dx_hi > 0 {
                continue;
            }
        }
        if let (Some(ly0), Some(hy1)) = (lo_y, hi_y) {
            let dy_lo = ceil_div(i128::from(ly0) - fp.y0 - row_at);
            let dy_hi = ceil_div(row_at - (i128::from(hy1) - fp.y1));
            if dy_lo + dy_hi > 0 {
                continue;
            }
        }
        let mut edges = Vec::new();
        if let Some(lx0) = lo_x {
            edges.push(Wide::new(
                frame,
                &vx,
                i128::from(lx0) - fp.x0 - frame_at,
                &format!("{site_desc}: {} landing clear lower x", access.landing),
                &names,
            ));
        }
        if let Some(hx1) = hi_x {
            edges.push(Wide::new(
                &vx,
                frame,
                frame_at - (i128::from(hx1) - fp.x1),
                &format!("{site_desc}: {} landing clear upper x", access.landing),
                &names,
            ));
        }
        if let Some(ly0) = lo_y {
            edges.push(Wide::new(
                row,
                &vy,
                (i128::from(ly0) - fp.y0) - row_at,
                &format!("{site_desc}: {} landing clear above {ly0}", access.landing),
                &names,
            ));
        }
        if let Some(hy1) = hi_y {
            edges.push(Wide::new(
                &vy,
                row,
                row_at - (i128::from(hy1) - fp.y1),
                &format!("{site_desc}: {} landing clear below {hy1}", access.landing),
                &names,
            ));
        }
        options.push(edges);
    }
    options
}

/// Per-orientation end-aligned `within` differences collected for
/// multi-orientation `access()` landing vias before [`withins`] runs, so
/// [`withins`] skips them (avoiding mixed-variable panics) and
/// [`access_landing_site_containment`] attaches each orientation's exact rows.
#[derive(Default)]
struct AccessOrientEndWithins {
    fixed: Ordered<String, Vec<Vec<Wide>>>,
    choice: Ordered<String, Vec<Vec<Vec<Wide>>>>,
}

fn collect_access_orient_end_withins<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    dry: bool,
    handled_withins: &mut BTreeSet<usize>,
    constraints: &mut Constraints<S>,
) -> Result<AccessOrientEndWithins, Error> {
    let mut collected = AccessOrientEndWithins::default();
    if dry || read.graph.accesses.is_empty() || read.pin_sites.is_empty() {
        return Ok(collected);
    }
    for access in &read.graph.accesses {
        if !read.pin_sites.contains_key(access.pin.as_str()) {
            continue;
        }
        let v = access.landing.as_str();
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(v) {
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(by_opt_orients.len());
            for orients_k in by_opt_orients {
                let mut per_k = Vec::with_capacity(orients_k.len());
                for shapes in orients_k {
                    let found =
                        orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                    let mut flat = Vec::new();
                    for (idx, wname, diffs) in found {
                        flat.extend(diffs.iter().cloned());
                        by_within
                            .setdefault(idx, || (wname, Vec::new()))
                            .1
                            .push(diffs);
                    }
                    per_k.push(flat);
                }
                orient_end.push(per_k);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            collected.choice.insert(v.to_string(), orient_end);
        } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v) {
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Wide>> = Vec::with_capacity(orients.len());
            for shapes in orients {
                let found = orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                let mut flat = Vec::new();
                for (idx, wname, diffs) in found {
                    flat.extend(diffs.iter().cloned());
                    by_within
                        .setdefault(idx, || (wname, Vec::new()))
                        .1
                        .push(diffs);
                }
                orient_end.push(flat);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            collected.fixed.insert(v.to_string(), orient_end);
        }
    }
    Ok(collected)
}

/// Constrains every `access()` landing via on a checked child site so its
/// pin-layer pad either lands wholly inside a maximal rectangle of that site
/// or escapes strictly clear of the site on `access.side`, preventing partial
/// via-pad overhang against checked child site boundaries. For multi-orientation
/// access landing vias, jointly binds the via's `$pad.*` orientation rows with
/// its landing/escape position so every feasible pad orientation is considered
/// and always pinned to one concrete orientation even when escaping clear.
fn access_landing_site_containment<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    access_end_withins: &AccessOrientEndWithins,
    option_rows: &mut OptionRows,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if read.graph.accesses.is_empty() || read.pin_sites.is_empty() {
        return Ok(());
    }
    let grid = i128::from(read.tech.grid());
    let base_big = placing::big(&read.base_shapes);
    for access in &read.graph.accesses {
        let Some(site) = read.pin_sites.get(access.pin.as_str()) else {
            continue;
        };
        let Some(terminal) = read.terminals.get(access.pin.as_str()) else {
            continue;
        };
        let Some(side @ (AccessSide::UP | AccessSide::DOWN)) = access.side.as_known() else {
            continue;
        };
        let Some(bounds) = site.region.bounds() else {
            continue;
        };
        let v = access.landing.as_str();
        let frame = held_rows
            .pin_frames
            .get(access.pin.as_str())
            .map_or("$zero", String::as_str);
        let row = held_rows
            .pin_rows
            .get(access.pin.as_str())
            .map_or("$zero", String::as_str);
        let frame_at = i128::from(held_rows.rows_at.get(frame).copied().unwrap_or(0));
        let row_at = i128::from(held_rows.rows_at.get(row).copied().unwrap_or(0));
        let vy = format!("{v}.y");
        let site_desc = site.describe(&access.pin, &terminal.layer);
        let reason = format!(
            "{site_desc}: {v} access landing wholly inside site or strictly clear on escape"
        );
        let names = vec![access.name.clone(), access.pin.clone(), v.to_string()];

        let is_already_clear =
            |constraints: &mut Constraints<S>, vp: Rect| -> Result<bool, Error> {
                match side {
                    AccessSide::DOWN => Ok(constraints.holds(
                        &vy,
                        row,
                        row_at - (i128::from(bounds.y0) - i128::from(vp.y1)),
                    )?),
                    AccessSide::UP => Ok(constraints.holds(
                        row,
                        &vy,
                        (i128::from(bounds.y1) - i128::from(vp.y0)) - row_at,
                    )?),
                    _ => Ok(false),
                }
            };

        let orient_combos = |constraints: &mut Constraints<S>,
                             orients: &[Vec<Shape>],
                             orient_rows: &[Vec<Wide>],
                             end_rows: Option<&[Vec<Wide>]>,
                             bind_orient: bool|
         -> Result<Vec<Vec<Wide>>, Error> {
            let mut all_combos: Vec<Vec<Wide>> = Vec::new();
            for (o, shapes) in orients.iter().enumerate() {
                let Some(vp) = pad_box_on_layer(shapes, &terminal.layer).and_then(|r| r.rect())
                else {
                    continue;
                };
                let prefix_len = if bind_orient { orient_rows[o].len() } else { 0 }
                    + end_rows.map_or(0, |e| e[o].len());
                let land_combos = if is_already_clear(constraints, vp)? {
                    if prefix_len == 0 {
                        continue;
                    }
                    vec![Vec::new()]
                } else {
                    access_landing_options(
                        access,
                        side,
                        site,
                        &terminal.layer,
                        vp,
                        frame,
                        frame_at,
                        row,
                        row_at,
                        grid,
                    )
                };
                for land in land_combos {
                    let mut diffs = Vec::with_capacity(prefix_len + land.len());
                    if bind_orient {
                        diffs.extend(orient_rows[o].iter().cloned());
                    }
                    if let Some(end) = end_rows {
                        diffs.extend(end[o].iter().cloned());
                    }
                    diffs.extend(land);
                    all_combos.push(diffs);
                }
            }
            Ok(all_combos)
        };

        if let Some((choice, _)) = pad_sets.chosen_of.get(v) {
            if let Some(by_opt_orients) = pad_sets.option_orientations.get(v) {
                let orient_rows = pad_sets
                    .option_orient_rows
                    .get(v)
                    .expect("option orient rows");
                let end_rows = access_end_withins.choice.get(v);
                if choice.options.len() == 1 {
                    let orients = &by_opt_orients[0];
                    let combos = orient_combos(
                        constraints,
                        orients,
                        &orient_rows[0],
                        end_rows.map(|e| e[0].as_slice()),
                        orients.len() > 1,
                    )?;
                    if let [only] = combos.as_slice() {
                        for d in only {
                            add(constraints, d)?;
                        }
                    } else if !combos.is_empty() {
                        let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                        constraints.one_of(
                            &format!("access_site.{}", encoded_key(&[&access.name, v])),
                            Chooses::SiteRect,
                            &combos,
                            &reason,
                            &names,
                            big,
                            None,
                        )?;
                    }
                } else {
                    for (k, orients_k) in by_opt_orients.iter().enumerate() {
                        if choice.left_out.contains(&way(&choice.options[k]))
                            || option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            continue;
                        }
                        let combos = orient_combos(
                            constraints,
                            orients_k,
                            &orient_rows[k],
                            end_rows.map(|e| e[k].as_slice()),
                            orients_k.len() > 1,
                        )?;
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else if !combos.is_empty() {
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!(
                                    "access_site.{}.{k}",
                                    encoded_key(&[&access.name, v])
                                ),
                                options: combos,
                                reason: reason.clone(),
                                names: names.clone(),
                            });
                        }
                    }
                }
            } else if let Some(opt_pads) = pad_sets.option_pads.get(v) {
                if choice.options.len() == 1 {
                    let Some(vp) =
                        pad_box_on_layer(&opt_pads[0], &terminal.layer).and_then(|r| r.rect())
                    else {
                        continue;
                    };
                    if is_already_clear(constraints, vp)? {
                        continue;
                    }
                    let combos = access_landing_options(
                        access,
                        side,
                        site,
                        &terminal.layer,
                        vp,
                        frame,
                        frame_at,
                        row,
                        row_at,
                        grid,
                    );
                    if let [only] = combos.as_slice() {
                        for d in only {
                            add(constraints, d)?;
                        }
                    } else if !combos.is_empty() {
                        let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                        constraints.one_of(
                            &format!("access_site.{}", encoded_key(&[&access.name, v])),
                            Chooses::SiteRect,
                            &combos,
                            &reason,
                            &names,
                            big,
                            None,
                        )?;
                    }
                } else {
                    for (k, shapes) in opt_pads.iter().enumerate() {
                        if choice.left_out.contains(&way(&choice.options[k]))
                            || option_rows
                                .dropped
                                .get(choice.name.as_str())
                                .is_some_and(|d| d.contains_key(&k))
                        {
                            continue;
                        }
                        let Some(vp) =
                            pad_box_on_layer(shapes, &terminal.layer).and_then(|r| r.rect())
                        else {
                            continue;
                        };
                        if is_already_clear(constraints, vp)? {
                            continue;
                        }
                        let combos = access_landing_options(
                            access,
                            side,
                            site,
                            &terminal.layer,
                            vp,
                            frame,
                            frame_at,
                            row,
                            row_at,
                            grid,
                        );
                        if let [only] = combos.as_slice() {
                            option_rows
                                .of(&vec![(choice.name.clone(), k)])
                                .extend(only.iter().cloned());
                        } else if !combos.is_empty() {
                            option_rows.site_choices.push(GuardedSiteChoice {
                                pick: vec![(choice.name.clone(), k)],
                                guard: None,
                                name: format!(
                                    "access_site.{}.{k}",
                                    encoded_key(&[&access.name, v])
                                ),
                                options: combos,
                                reason: reason.clone(),
                                names: names.clone(),
                            });
                        }
                    }
                }
            }
        } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v) {
            let orient_rows = pad_sets
                .fixed_orient_rows
                .get(v)
                .expect("fixed orient rows");
            let end_rows = access_end_withins.fixed.get(v).map(Vec::as_slice);
            let combos = orient_combos(constraints, orients, orient_rows, end_rows, true)?;
            if let [only] = combos.as_slice() {
                for d in only {
                    add(constraints, d)?;
                }
            } else if !combos.is_empty() {
                let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                constraints.one_of(
                    &format!("access_site.{}", encoded_key(&[&access.name, v])),
                    Chooses::SiteRect,
                    &combos,
                    &reason,
                    &names,
                    big,
                    None,
                )?;
            }
        } else if let Some(own_shapes) = pad_sets.own.get(v) {
            let Some(vp) = pad_box_on_layer(own_shapes, &terminal.layer).and_then(|r| r.rect())
            else {
                continue;
            };
            if is_already_clear(constraints, vp)? {
                continue;
            }
            let combos = access_landing_options(
                access,
                side,
                site,
                &terminal.layer,
                vp,
                frame,
                frame_at,
                row,
                row_at,
                grid,
            );
            if let [only] = combos.as_slice() {
                for d in only {
                    add(constraints, d)?;
                }
            } else if !combos.is_empty() {
                let big = base_big.max(max_diff_span(&combos) + 2 * grid).max(grid);
                constraints.one_of(
                    &format!("access_site.{}", encoded_key(&[&access.name, v])),
                    Chooses::SiteRect,
                    &combos,
                    &reason,
                    &names,
                    big,
                    None,
                )?;
            }
        }
    }
    Ok(())
}

/// The accesses whose cuts the solve chooses, with their choices; and what
/// the accesses' bounds by native metal in their lanes read
/// (`graph_rows::Lanes`).
fn accesses_bounded<'a>(
    read: &'a Read,
    held_rows: &'a RowsHeld,
    pad_sets: &Pads,
) -> (Ordered<String, Vec<CutChoice>>, Lanes<'a>) {
    // What is drawn before the routing, by layer, in its order.
    let mut drawn_by_layer: Ordered<String, Vec<Shape>> = Ordered::new();
    for shape in &read.base_shapes {
        drawn_by_layer
            .setdefault(shape.layer.clone(), Vec::new)
            .push(shape.clone());
    }
    // The accesses whose landing, or the vias of whose envelope, the solve
    // chooses the cuts of, with every such choice: their bounds are by
    // option (`site_picks`).
    let mut access_choice: Ordered<String, Vec<CutChoice>> = Ordered::new();
    for access in &read.graph.accesses {
        let mut at: Vec<&str> = vec![&access.landing, &access.pin];
        at.extend(access.envelope.iter().map(String::as_str));
        let found = pad_sets.choices_at(&at);
        if !found.is_empty() {
            access_choice.insert(access.name.clone(), found);
        }
    }
    // Multi-orientation pad alternatives on nonrectangular access pins,
    // matching `nonrectangular_window`'s grid-rounded `$pad.*` boxes so
    // `access_lane` sees all orientations that the solver may pick at a pin.
    let grid = i128::from(read.tech.grid());
    let mut pin_orient_alts: Ordered<(String, Rect), Vec<Rect>> = Ordered::new();
    for access in &read.graph.accesses {
        let pin = &access.pin;
        let Some(term) = read.terminals.get(pin.as_str()) else {
            continue;
        };
        if read.nonrectangular_site(pin).is_none() {
            continue;
        }
        let fixed_rects: Vec<Rect> = pad_sets
            .fixed_caps(pin)
            .filter(|s| s.layer == term.layer)
            .map(|s| s.rect)
            .collect();
        let mut record = |orients: &[Vec<Shape>]| {
            if orients.len() <= 1 {
                return;
            }
            let Some(raw0) = pad_box_on_layer(&orients[0], &term.layer).and_then(|r| r.rect())
            else {
                return;
            };
            if fixed_rects.contains(&raw0) {
                return;
            }
            let mut alts: Vec<Rect> = Vec::with_capacity(orients.len());
            for shapes in orients {
                if let Some(rounded) = pad_box_on_layer(shapes, &term.layer)
                    .map(|r| round_out_region(r, grid))
                    .and_then(|r| r.rect())
                    && !alts.contains(&rounded)
                {
                    alts.push(rounded);
                }
            }
            if alts.len() > 1 {
                pin_orient_alts.insert((pin.clone(), raw0), alts);
            }
        };
        for v in pad_sets
            .fixed_orient_at
            .get(pin.as_str())
            .map_or(&[][..], Vec::as_slice)
        {
            if pad_sets
                .orient_layers
                .get(v.as_str())
                .is_some_and(|ls| ls.contains(&term.layer))
                && let Some(orients) = pad_sets.fixed_orient_pads.get(v.as_str())
            {
                record(orients);
            }
        }
        for v in pad_sets
            .choice_at
            .get(pin.as_str())
            .map_or(&[][..], Vec::as_slice)
        {
            if pad_sets
                .orient_layers
                .get(v.as_str())
                .is_some_and(|ls| ls.contains(&term.layer))
                && let Some(by_opt) = pad_sets.option_orientations.get(v.as_str())
            {
                for orients_k in by_opt {
                    record(orients_k);
                }
            }
        }
    }
    // The shapes and pins as placed, which the accesses' bounds read, for
    // the room too, after the single-cut pass moves them with its rows.
    // For multi-orientation `access()` landing vias, include all feasible
    // orientations on `orient_layers` so lane obstacle clearance covers every
    // orientation the solver may select.
    let mut lane_caps = pad_sets.caps.clone();
    for access in &read.graph.accesses {
        let v = access.landing.as_str();
        if let Some(layers) = pad_sets.orient_layers.get(v)
            && let Some(orients) = pad_sets.fixed_orient_pads.get(v)
            && orients.len() > 1
            && let Some(entry) = lane_caps.get_mut(v)
        {
            for shapes in &orients[1..] {
                entry.extend(shapes.iter().filter(|s| layers.contains(&s.layer)).cloned());
            }
        }
    }
    let lanes = Lanes {
        tech: read.tech,
        graph: &read.graph,
        nodes: &read.nodes,
        caps: lane_caps,
        access_choice: access_choice.clone(),
        placed_shapes: &read.base_shapes,
        placed_terminals: read.terminals.clone(),
        pin_sites: read.pin_sites.clone(),
        pin_orient_alts,
        drawn_by_layer,
        spaced: &read.spaced,
        shape_rows: &held_rows.shape_rows,
        shape_tops: &held_rows.shape_tops,
        shape_frames: &held_rows.shape_frames,
        pin_frames: &held_rows.pin_frames,
        pin_rows: &held_rows.pin_rows,
        rows_at: &held_rows.rows_at,
    };
    (access_choice, lanes)
}

/// The variables that a lowering's Constraints pin (`assembled`): each
/// row's and frame's offset that the solve doesn't decide, at its value, in
/// the rows' order, as `rows_at` keeps them.
pub fn pinned(held_rows: &RowsHeld) -> Vec<(String, i64)> {
    held_rows
        .rows_at
        .iter()
        .filter(|(k, _)| !held_rows.free_rows.contains(k))
        .map(|(k, &v)| (k.clone(), v))
        .collect()
}

/// The graph's relations in the one solve, with the footprints and the
/// pads that they place (`Assembled`), in the graph's order; its stated
/// orders held as a pass that completes the graph's open orders holds them,
/// where `completing` (`held_orders`) (`assembled`). It sets in `read` why
/// a via's or a wire's end's pads are as wide as they are
/// (`widened_by`), and the landings' pads that meet their pins' native area
/// (`native_area`), before what it gives borrows `read`. In the single-cut
/// pass (`dry`), which draws every via at one cut before it knows which
/// take two, a within holds a via by its point (`withins`). In the draw
/// pass, the vias' rooms of their end pads are those that the decide pass
/// read (`held_rooms`, each via's about its point, by the via's name), not
/// read again (`end_rooms`). Where `boxed`, every pass but the single-cut
/// pass, the cell's box joins the edges (graph_rows.rs's `edges`). Its
/// Constraints solve by `solver`.
#[allow(clippy::too_many_arguments)]
pub fn assembled<'a, 'r, S: Solver + Clone>(
    read: &'a mut Read<'r>,
    held_rows: &'a RowsHeld<'_>,
    pins: &Ordered<String, Shape>,
    choices: &[CutChoice],
    clustered: Option<&Clusters>,
    completing: bool,
    dry: bool,
    boxed: bool,
    held_rooms: Option<&[(String, Shape)]>,
    solver: S,
) -> Result<Assembled<'a, 'r, S>, Error> {
    let tech = read.tech;
    let pinned = pinned(held_rows);
    let given: Vec<(&str, i64)> = pinned.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let mut constraints = Constraints::new(tech.grid(), &given, solver);
    // Ties in the metric solve's objective go by the graph's order, which a
    // picture gives in reading order and authored code as it adds things:
    // the same whatever the objects are called.
    constraints.ties = read
        .graph
        .nodes
        .iter()
        .flat_map(|n| ["x", "y"].map(|axis| format!("{}.{axis}", proofs::name(n))))
        .collect();
    let mut footprints: Vec<Footprint> = Vec::new();
    let (mut pad_sets, padded, mut option_rows) = pads(read, pins, choices)?;
    let vias: Vec<Via> = read
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.as_ref().clone()),
            _ => None,
        })
        .collect();
    for n in &vias {
        let (pads, sized, stated_regions) = via_pads(read, &mut pad_sets, n, &padded)?;
        pad_sets.own.insert(n.name.clone(), pads.clone());
        via_placed(
            read,
            &mut pad_sets,
            n,
            pads,
            sized,
            &stated_regions,
            &mut constraints,
            &mut footprints,
            &mut option_rows,
        )?;
    }
    // The rooms of the end pads, once every via's pads are known, as a
    // wire's room reads the pads of the vias that it leads to.
    let held_rooms = held_rooms.map(|rooms| {
        let mut by: Ordered<String, Vec<Shape>> = Ordered::new();
        for (via, shape) in rooms {
            by.setdefault(via.clone(), Vec::new).push(shape.clone());
        }
        by
    });
    for n in &vias {
        let pads = of(&pad_sets.own, &n.name).clone();
        let chosen = pad_sets.chosen_of.get(n.name.as_str()).cloned();
        end_rooms(
            read,
            &mut pad_sets,
            n,
            &pads,
            chosen.as_ref().map(|(c, _)| c),
            held_rooms.as_ref(),
            &mut constraints,
            &mut option_rows,
        )?;
    }
    crossed_stacks(read, &pad_sets, &vias, &mut option_rows)?;
    ends_widened(read);
    segment_footprints(read, &mut pad_sets, &mut constraints, &mut footprints)?;
    let Runs {
        physical: mut footprints,
        mut local_segments,
        overhangs,
        waived,
        area_backed,
    } = run_footprints(
        read,
        &pad_sets,
        &mut constraints,
        &footprints,
        &mut option_rows,
    )?;
    joins(read, &mut footprints)?;
    let mut handled_withins = windows(
        read,
        held_rows,
        &pad_sets,
        &padded.within,
        &mut option_rows,
        dry,
        &mut constraints,
    )?;
    let access_end_withins = collect_access_orient_end_withins(
        read,
        held_rows,
        &pad_sets,
        dry,
        &mut handled_withins,
        &mut constraints,
    )?;
    anchored_nodes(read, held_rows, &mut constraints)?;
    cell_edges(
        read,
        held_rows,
        &pad_sets,
        boxed,
        &mut constraints,
        &mut option_rows,
    )?;
    overhang_edges(read, &overhangs, &mut constraints)?;
    // Once the graph's own relations are stated, by which the groups'
    // shapes are proved one.
    copper_groups(
        read,
        &pad_sets,
        &mut constraints,
        &mut option_rows,
        &mut footprints,
        &mut local_segments,
        &waived,
        &area_backed,
    )?;
    let (extents, own) = extents(read, held_rows, &pad_sets, &footprints, &local_segments);
    let rooms = room_extents(read, &pad_sets);
    withins(
        read,
        &extents,
        &own,
        &pad_sets,
        &handled_withins,
        &mut option_rows,
        dry,
        &mut constraints,
    )?;
    distances(read, &mut constraints)?;
    pin_lengths(
        read,
        held_rows,
        &local_segments,
        &overhangs,
        &mut constraints,
    )?;
    // What follows reads `read` alone, as what it gives borrows it.
    let read: &'a Read<'r> = read;
    let (order_spaces, stated_held) = orders(
        read,
        held_rows,
        &mut constraints,
        extents,
        own,
        rooms,
        &overhangs,
        clustered,
        choices,
        completing,
    )?;
    graph_rows::bound_lines::constrain(
        &mut constraints,
        &read.request.placed.bound_lines,
        &read.graph,
        &read.nodes,
        &local_segments,
        &read.terminals,
        read.request.placed.native_rows.as_ref(),
        &held_rows.pin_rows,
        &held_rows.pin_frames,
        &held_rows.rows_at,
        tech.grid(),
    )?;
    access_landing_site_containment(
        read,
        held_rows,
        &pad_sets,
        &access_end_withins,
        &mut option_rows,
        &mut constraints,
    )?;
    let (access_choice, lanes) = accesses_bounded(read, held_rows, &pad_sets);
    // Before the solve and any fill, so that what the proof takes as one
    // conductor is what the fills and the candidates do.
    // The accesses all narrowed, as a site's are, so that the completion tells
    // what a landing is joined to by its net alone.
    let every_access: BTreeSet<String> =
        read.graph.accesses.iter().map(|a| a.name.clone()).collect();
    let joints = proofs::native_joints_with_sites(
        tech,
        &read.graph,
        &read.terminals,
        &read.pin_sites,
        &footprints,
        &read.base_shapes,
        &read.site_accesses,
    )?;
    let own_joints = proofs::native_joints_with_sites(
        tech,
        &read.graph,
        &read.terminals,
        &read.pin_sites,
        &footprints,
        &read.base_shapes,
        &every_access,
    )?;
    let object_joints = proofs::object_joints_with_sites(
        &read.graph,
        &read.terminals,
        Some(&read.pin_sites),
        &read.base_shapes,
        &read.objects,
    );
    Ok(Assembled {
        read,
        constraints,
        pinned,
        footprints,
        local_segments,
        pad_sets,
        option_rows,
        around: padded.around,
        order_spaces,
        stated_held,
        access_choice,
        lanes,
        joints,
        own_joints,
        object_joints,
    })
}

#[cfg(test)]
#[path = "graph_footprints_tests.rs"]
mod tests;
