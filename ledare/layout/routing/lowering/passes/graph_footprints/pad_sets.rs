// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pads at each node and of each via's choice of its cuts (`Pads`), as
//! the assembly fills them, and what a solve's coordinates and chosen
//! options make of them; and what the vias' pads read beside the graph
//! (`Padded`).

use std::collections::{BTreeSet, HashMap};

use devices::primitives::Around;
use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Via;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use placing::{Coordinates, Footprint, Region, Wide};
use reading::Read;
use results::{CutChoice, Way};
use shapes::Shape;
use via_rows::{OptionRows, Pick};

use super::site_fit::{pad_box_on_layer, round_out_region};
use super::{Error, of};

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
    pub(super) array_at: BTreeSet<String>,
}

/// A placed via whose pads the solve runs either way (`Pads::turning`), by
/// option of its cuts, one where it chooses none of them, and then by way:
/// its pads (`ways`) and the rows that put its pads' edges there (`rows`); and
/// its footprints, whose edges those are (`fps`).
pub(super) struct Turning<'a> {
    pub(super) ways: &'a [Vec<Vec<Shape>>],
    pub(super) rows: &'a [Vec<Vec<Wide>>],
    pub(super) fps: &'a [Footprint],
}

impl Pads {
    /// `shape` among `node`'s pads, last; `chosen` where it is a pad of a
    /// via whose cuts the solve chooses, and `fixed_orient` where it is a pad
    /// of a non-choice via whose pad orientation on its pin's layer is kept
    /// open across a nonrectangular site.
    pub(super) fn push(&mut self, node: &str, shape: Shape, chosen: bool) {
        self.push_marked(node, shape, chosen, false);
    }

    pub(super) fn push_marked(
        &mut self,
        node: &str,
        shape: Shape,
        chosen: bool,
        fixed_orient: bool,
    ) {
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
    pub(super) fn fixed_caps(&self, node: &str) -> impl Iterator<Item = &Shape> {
        let pads = self.caps.get(node).expect("a node's pads");
        pads.iter()
            .enumerate()
            .filter(move |&(i, _)| !self.of_choice(node, i) && !self.of_fixed_orient(node, i))
            .map(|(_, s)| s)
    }

    /// `via`, whose pads may run either way at its pin or the pin that it
    /// lands an access from, as the solve chooses it; None of another via.
    pub(super) fn turning(&self, via: &str) -> Option<Turning<'_>> {
        if let Some(ways) = self.option_orientations.get(via) {
            return Some(Turning {
                ways,
                rows: self
                    .option_orient_rows
                    .get(via)
                    .expect("option orient rows"),
                fps: self.choice_fps.get(via).expect("choice footprints"),
            });
        }
        let ways = self.fixed_orient_pads.get(via)?;
        let rows = self.fixed_orient_rows.get(via).expect("fixed orient rows");
        Some(Turning {
            ways: std::slice::from_ref(ways),
            rows: std::slice::from_ref(rows),
            fps: self
                .fixed_orient_fps
                .get(via)
                .expect("fixed orient footprints"),
        })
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

/// Via `n` among the vias that `at` holds at each node: at the via and at its
/// pin or junction.
pub(super) fn stands_at(at: &mut Ordered<String, Vec<String>>, n: &Via) {
    for node in std::iter::once(&n.name).chain(&n.at) {
        at.setdefault(node.clone(), Vec::new).push(n.name.clone());
    }
}

/// `pick`'s option of the choice `name`, None where it names none.
pub(super) fn picked(pick: &Pick, name: &str) -> Option<usize> {
    pick.iter().find(|(n, _)| n == name).map(|&(_, k)| k)
}

/// What `pads` gives besides the pads: the access landings that a small
/// native gate pad sizes, by the pin's layer; the first vias above a
/// matched device's metal, with how far their first cut's pads enclose it,
/// and the squares that it keeps within each pin (`matched_vias`); and the
/// metals that each net's width leaves out.
pub(super) struct Padded {
    pub(super) sized_landings: Ordered<String, String>,
    pub(super) around: Ordered<String, Around>,
    pub(super) within: Ordered<String, Vec<Region>>,
    pub(super) left_out: HashMap<String, Vec<String>>,
}

/// The pads at each node, none yet, and of the vias of `choices` (`Pads`);
/// what `Padded` holds; and each choice's options' rows, none yet.
pub(super) fn pads(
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
