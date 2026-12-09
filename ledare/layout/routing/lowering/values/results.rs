// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's results as values: a decision (`Decision`) and what it
//! carries, the arrays' rule's selection (`Clusters`, `Before`), a choice
//! of vias' cuts (`CutChoice`), the shapes that cross a matched band
//! (`Crossing`, `Band`) and what the discovery problem found (`Discovery`,
//! `Found`, `Candidates`), the pairs among the candidates whose every
//! relation the differences rule out (`RuledOut`, `Ruled`, `ruled_pair`),
//! with an option's way and a choice's every way
//! (`way`, `CutChoice::every_way`), which the drawing reads of a choice; a
//! lowering solved with every via one cut, before it draws (`FirstPass`);
//! the room between native rows that a failed request's constraints need
//! (`Room`, `RowGap`, `FrameGap`, `Undetermined`); and what a request drew
//! (`Drawn`), with an access's bound (`AccessBound`), which a decision
//! carries as the decide pass read it with the rooms of the end pads
//! (`DecidedBounds`, `LandingBound`), the statements that
//! it kept (`Kept`), its objective's levels (`Objective`) and its decide
//! pass's two at that pass's point (`DecidedLevels`), the CP-SAT
//! work of its passes (`Work`, `PassWork`, of the crate `work`'s `Spent`),
//! each pass by its kind (`work::Pass`), as what a pass's discovery found
//! names it, and each open choice's value as it drew it (`Choices`,
//! `RoomTaken`, `RoomVia`, `RoomMode`, `OrderTaken`, `SideTaken`,
//! `GapTaken`, `FrameGapTaken`). The caller's side holds the records that a result
//! carries alike (results.py, metric.py, failures.py, graph.py). An order
//! is graph.proto's `SpatialOrder`, as the lowering reads the graph's
//! messages. Its mappings keep their order of
//! insertion (`exact::Ordered`), which their messages keep, and its sets
//! are sorted: nothing reads their order. The crate `messages` decodes each
//! from its message (lowering.proto's `Decision`, `Room` and `Drawn`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use conflicts::Conflict;
use exact::Ordered;
use graph_rust_proto::ledare::routing::SpatialOrder;
// A gap as the rows state it, which a drawing's report of a gap holds
// (`GapTaken`, `FrameGapTaken`), for its readers to name.
pub use placed::Gap;
use placing::Footprint;
use shapes::{Edge, NamedCut, Shape};
use statements::{Ordered as Order, Relation, SameMetal, Spaced, Widened};
use work::{Pass, Spent};

/// The way of a via's cuts that a choice's option takes: two along x or
/// along y, or one cut, which results.py's records held as None.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    X,
    Y,
    One,
}

impl Way {
    /// Every way, in the order in which `every_way` lists them.
    pub const ALL: [Way; 3] = [Way::X, Way::Y, Way::One];

    /// The way as Python's repr writes it: 'x', 'y' or None.
    pub fn repr(self) -> &'static str {
        match self {
            Way::X => "'x'",
            Way::Y => "'y'",
            Way::One => "None",
        }
    }
}

/// The cuts drawn before the routing that the arrays' rule holds a via
/// apart from on a layer (`Before`): those that the placed objects of
/// `holders` hold, by name, "existing geometry" for those that none does;
/// and whether some of them stand nearer than the array's space among their
/// own (`crowded`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Before {
    pub holders: BTreeSet<String>,
    pub crowded: bool,
}

/// The arrays' rule as the one solve holds it (`Clusters`): the pairs of
/// vias, by cut layer, that it holds apart; each such layer's array's space
/// and a grid step past its reach (`gaps`), the latter exact, in i128,
/// which a pass refuses past 64 bits only once the orders that read it are
/// stated (`array_rule::gaps_held`); the vias whose own cuts on a layer
/// stand nearer than the array's space, by via and layer (`tight`); and the
/// vias that it holds apart from cuts drawn before the routing, by via and
/// layer (`before`), which the placed objects that hold those cuts name.
#[derive(Clone, Debug, Default)]
pub struct Clusters {
    pub pairs: BTreeSet<(String, BTreeSet<String>)>,
    pub gaps: Ordered<String, (i64, i128)>,
    pub tight: BTreeSet<(String, String)>,
    pub before: Ordered<(String, String), Before>,
}

impl Clusters {
    /// The gap that the rule holds between `a` and `b`, two cuts of
    /// different vias on one layer, or 0 (`gap`): the array's space where
    /// both keep it among their own cuts, else a grid step past the reach,
    /// `tight` held at a room of two here too. Panics where the layer of a
    /// pair that it holds has no gaps, which the decoding refuses.
    pub fn gap(&self, a: &Footprint, b: &Footprint, tight: &BTreeSet<(String, String)>) -> i128 {
        if self.pairs.is_empty() || a.layer != b.layer || a.owner == b.owner {
            return 0;
        }
        let vias = BTreeSet::from([a.owner.clone(), b.owner.clone()]);
        if !self.pairs.contains(&(a.layer.clone(), vias)) {
            return 0;
        }
        let (space, past) = self.layer_gaps(&a.layer);
        let held = [
            (a.owner.clone(), a.layer.clone()),
            (b.owner.clone(), b.layer.clone()),
        ];
        if held
            .iter()
            .any(|t| self.tight.contains(t) || tight.contains(t))
        {
            return past;
        }
        space.into()
    }

    /// The gap that the rule holds between `a`, a cut of a via of the
    /// routing's, and `b`, a cut drawn before the routing on its layer or
    /// the extent of a placed object, of no layer, which may hold such
    /// cuts, or 0 (`before_gap`): where it holds the via apart from the cuts
    /// that `b`'s holder holds, the array's space where both they and the
    /// via keep it among their own cuts, else a grid step past the reach,
    /// `tight` held at a room of two here too. Panics as `gap` does.
    pub fn before_gap(
        &self,
        a: &Footprint,
        b: &Footprint,
        tight: &BTreeSet<(String, String)>,
    ) -> i128 {
        if self.before.is_empty() {
            return 0;
        }
        let own = (a.owner.clone(), a.layer.clone());
        let held = match self.before.get(&own) {
            Some(held) => held,
            None => return 0,
        };
        if (b.layer != a.layer && !b.layer.is_empty()) || !held.holders.contains(&b.owner) {
            return 0;
        }
        let (space, past) = self.layer_gaps(&a.layer);
        if held.crowded || self.tight.contains(&own) || tight.contains(&own) {
            return past;
        }
        space.into()
    }

    /// Builds a borrowed, zero-allocation lookup index over this immutable
    /// [`Clusters`] for tight pair loops (`order_candidates`, `near_sides`,
    /// `proofs::lacks`).
    pub fn index(&self) -> ClustersIndex<'_> {
        let mut pair_layers: Vec<&str> = Vec::new();
        let mut pairs: HashSet<(&str, &str, &str)> = HashSet::with_capacity(self.pairs.len());
        for (layer, vias) in &self.pairs {
            let mut it = vias.iter();
            if let (Some(first), Some(second), None) = (it.next(), it.next(), it.next()) {
                if !pair_layers.contains(&layer.as_str()) {
                    pair_layers.push(layer.as_str());
                }
                pairs.insert((layer.as_str(), first.as_str(), second.as_str()));
            }
        }
        let mut before_layers: Vec<&str> = Vec::new();
        let mut before: HashMap<(&str, &str), &Before> = HashMap::with_capacity(self.before.len());
        for ((owner, layer), held) in self.before.iter() {
            if !before_layers.contains(&layer.as_str()) {
                before_layers.push(layer.as_str());
            }
            before.insert((owner.as_str(), layer.as_str()), held);
        }
        let tight: HashSet<(&str, &str)> = self
            .tight
            .iter()
            .map(|(o, l)| (o.as_str(), l.as_str()))
            .collect();
        ClustersIndex {
            clusters: self,
            pair_layers,
            pairs,
            before_layers,
            before,
            tight,
        }
    }

    /// The rule where each of `choices` with one option takes it (`held`):
    /// the vias that it holds at a room of two tight on the cuts of its
    /// room.
    pub fn held(&self, choices: &[CutChoice]) -> Clusters {
        let mut held = self.clone();
        for c in choices.iter().filter(|c| c.options.len() == 1) {
            for (via, cuts) in &c.members {
                for (cut, way) in &c.options[0] {
                    if *way != Way::One && cuts.contains(cut) {
                        held.tight.insert((via.clone(), cut.clone()));
                    }
                }
            }
        }
        held
    }

    fn layer_gaps(&self, layer: &str) -> (i64, i128) {
        // Discovery adds gaps with each held layer; message conversion
        // refuses a supplied pair or before-entry without its layer's gaps.
        *self
            .gaps
            .get(layer)
            .unwrap_or_else(|| panic!("the arrays' rule has no gaps for layer {layer}"))
    }
}

/// Borrowed zero-allocation lookup index over an immutable [`Clusters`].
pub struct ClustersIndex<'a> {
    clusters: &'a Clusters,
    pair_layers: Vec<&'a str>,
    pairs: HashSet<(&'a str, &'a str, &'a str)>,
    before_layers: Vec<&'a str>,
    before: HashMap<(&'a str, &'a str), &'a Before>,
    tight: HashSet<(&'a str, &'a str)>,
}

impl ClustersIndex<'_> {
    /// Zero-allocation equivalent of [`Clusters::gap`] with at most one extra
    /// `(owner, layer)` treated as tight.
    #[inline]
    pub fn gap(&self, a: &Footprint, b: &Footprint, extra_tight: Option<(&str, &str)>) -> i128 {
        if self.pair_layers.is_empty()
            || a.layer != b.layer
            || a.owner == b.owner
            || !self.pair_layers.contains(&a.layer.as_str())
        {
            return 0;
        }
        let (first, second) = if a.owner < b.owner {
            (a.owner.as_str(), b.owner.as_str())
        } else {
            (b.owner.as_str(), a.owner.as_str())
        };
        if !self.pairs.contains(&(a.layer.as_str(), first, second)) {
            return 0;
        }
        let (space, past) = self.clusters.layer_gaps(&a.layer);
        let pair_a = (a.owner.as_str(), a.layer.as_str());
        let pair_b = (b.owner.as_str(), b.layer.as_str());
        if self.tight.contains(&pair_a)
            || self.tight.contains(&pair_b)
            || extra_tight == Some(pair_a)
            || extra_tight == Some(pair_b)
        {
            return past;
        }
        space.into()
    }

    /// Zero-allocation equivalent of [`Clusters::before_gap`] with at most one
    /// extra `(owner, layer)` treated as tight.
    #[inline]
    pub fn before_gap(
        &self,
        a: &Footprint,
        b: &Footprint,
        extra_tight: Option<(&str, &str)>,
    ) -> i128 {
        if self.before_layers.is_empty() || !self.before_layers.contains(&a.layer.as_str()) {
            return 0;
        }
        let own = (a.owner.as_str(), a.layer.as_str());
        let Some(held) = self.before.get(&own) else {
            return 0;
        };
        if (b.layer != a.layer && !b.layer.is_empty()) || !held.holders.contains(&b.owner) {
            return 0;
        }
        let (space, past) = self.clusters.layer_gaps(&a.layer);
        if held.crowded || self.tight.contains(&own) || extra_tight == Some(own) {
            return past;
        }
        space.into()
    }
}

/// Vias whose cuts the solve chooses together (`CutChoice`), named after
/// its first via: each via with the cuts of its stack that a connection has
/// alone at it; the options, each a way of those cuts, by cut, alike at
/// each cut; the axis that the vias' wires all run along, None where they
/// run along both or none; the axis of the line that their cuts stand on
/// where the PDK asks for end pads at them, each the IR's, whether a
/// statement gives the room or not, of a via that a statement of single
/// cuts names its group's wires' axis; the ways that the solve never
/// takes; and the group that its vias form without statements (`free`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutChoice {
    pub name: String,
    pub members: Vec<(String, BTreeSet<String>)>,
    pub options: Vec<Vec<(String, Way)>>,
    pub axis: Option<String>,
    pub line: Option<String>,
    pub left_out: BTreeSet<Way>,
    pub free: String,
}

impl CutChoice {
    /// The choice as the decide pass takes it: its options every way of its
    /// first option's cuts, two along x, two along y and one, and those that
    /// its own don't hold left out. Panics where it has no option or an
    /// option no cut, which the decoding refuses.
    pub fn every_way(&self) -> CutChoice {
        let cuts: Vec<&String> = self.options[0].iter().map(|(cut, _)| cut).collect();
        let ways: BTreeSet<Way> = self.options.iter().map(|o| way(o)).collect();
        CutChoice {
            options: Way::ALL
                .iter()
                .map(|w| cuts.iter().map(|cut| ((*cut).clone(), *w)).collect())
                .collect(),
            left_out: Way::ALL.into_iter().filter(|w| !ways.contains(w)).collect(),
            ..self.clone()
        }
    }
}

/// The way that an option of a choice of cuts takes: its first cut's,
/// alike at each cut. Panics where it has no cut, as `every_way` does.
pub fn way(option: &[(String, Way)]) -> Way {
    option[0].1
}

/// A band of the gates of a statement of matching (`Band`): the statement,
/// by its text; the variable that its gates move with in y, a row's offset,
/// `$zero` where none, and their bottom and top above it, exact, in i128:
/// a gate's edge of 64 bits less its row's offset passes 64 bits, which a
/// message refuses (`band_unheld`); and the variable that they move with in
/// x, a frame's offset, `$zero` where none.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Band {
    pub statement: String,
    pub row: String,
    pub y0: i128,
    pub y1: i128,
    pub frame: String,
}

/// A shape's crossing of a band of a statement of equal coverage
/// (`Crossing`): its owner, its layer and the band.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Crossing {
    pub owner: String,
    pub layer: String,
    pub band: Band,
}

/// Why the first of `crossings`, in a message's order (their own), can't
/// be held by its message (lowering.proto's `Band`): its band's bottom or
/// top past the 64 bits in which the message holds it (`band_unheld`); none
/// where each fits. The lowering holds a band exact, as it holds a crossing
/// between its passes, and refuses one only where a message would take it:
/// a decision (`passes::decision`) and a ConstraintError's crossings
/// (`passes::failed`).
pub fn band_unheld<'a>(crossings: impl IntoIterator<Item = &'a Crossing>) -> Option<String> {
    let mut sorted: Vec<&Crossing> = crossings.into_iter().collect();
    sorted.sort();
    sorted.into_iter().find_map(|c| {
        let b = &c.band;
        let fits = |v: i128| i64::try_from(v).is_ok();
        (!(fits(b.y0) && fits(b.y1))).then(|| {
            format!(
                "{}: the band that {} ({}) crosses, {} to {} nm from {}, past the 64 bits in \
                 which its message holds it",
                b.statement, c.owner, c.layer, b.y0, b.y1, b.row
            )
        })
    })
}

/// The orders' candidates of a pass that completes the orders that the
/// graph leaves open (`Candidates`): those of one relation, forced, and
/// those of more, each with its relations, as found; and those whose every
/// relation the differences rule out before the solve, which no completed
/// order can keep apart, in the graph's order (`ruled_out`), without the
/// rows that rule them out, which the proof finds of a pair that it lacks
/// (`RuledOutPair`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidates {
    pub forced: Vec<SpatialOrder>,
    pub pairs: Vec<Vec<SpatialOrder>>,
    pub ruled_out: Vec<RuledOutPair>,
}

/// A pair of objects whose every relation the differences rule out before
/// the solve, as the candidates report it (`RuledOutPair`,
/// open_orders.rs's `open_orders`): its two objects as the candidates read
/// them, a straight run of several segments by its first, as the proof
/// names its footprint, the earlier in the graph's order first; and each
/// relation that the completion offers, in that order. The rows that rule
/// each relation out are found only where the proof lacks the pair
/// (`RuledOut`, passes.rs's `explained`): most such pairs the proof holds
/// apart, as an array's neighbours, whose boxes no order keeps apart
/// (decisions/routing.md, "Every layout completes its orders in the
/// lowering's solve, ...").
#[derive(Clone, Debug, PartialEq)]
pub struct RuledOutPair {
    pub items: Vec<String>,
    pub relations: Vec<SpatialOrder>,
}

/// A relation that the differences rule out before the solve (`Ruled`):
/// the order, and the rows that rule it out (`conflict`), its difference
/// that can't hold first and then the longest path of differences back,
/// each taken once, adding up to 0 >= its excess, which is positive.
#[derive(Clone, Debug, PartialEq)]
pub struct Ruled {
    pub order: SpatialOrder,
    pub conflict: Conflict,
}

/// A pair of objects whose every relation the differences rule out before
/// the solve, as a proof that lacks it reports it (`RuledOut`): the
/// candidates' pair (`RuledOutPair`), each relation with the rows that rule
/// it out on all the layers that it names together, as the decide pass's
/// completion finds them where the proof asks (passes.rs's `explained`). A completed order can't keep the two apart, but an order of
/// fewer layers may, and the separation proof may still: it reads each
/// pair of their shapes, where an order holds all of an object's shapes on
/// its layers together, and the solve's other rows, where the differences
/// are only some of them (decisions/routing.md, "Every
/// layout completes its orders in the lowering's solve, ...").
#[derive(Clone, Debug, PartialEq)]
pub struct RuledOut {
    pub items: Vec<String>,
    pub relations: Vec<Ruled>,
}

/// The pair of `ruled` whose two objects are `first` and `second`, either
/// way round, as the proof names the objects of two shapes that it lacks
/// apart (`ruled_pair`); None where none is.
pub fn ruled_pair<'a>(
    ruled: &'a [RuledOutPair],
    first: &str,
    second: &str,
) -> Option<&'a RuledOutPair> {
    ruled.iter().find(|r| match &r.items[..] {
        [a, b] => (a == first && b == second) || (a == second && b == first),
        _ => false,
    })
}

/// What one pass of a lowering found in its discovery problem (`Found`):
/// the arrays' rule's selection, None in a pass that selects none; the
/// orders' candidates, None in a pass that completes no order; and the
/// pass that found them (`pass`), by which a reader matches what it found
/// to the work that it spent (`Work`).
#[derive(Clone, Debug)]
pub struct Found {
    pub clusters: Option<Clusters>,
    pub candidates: Option<Candidates>,
    pub pass: Pass,
}

impl Found {
    /// What `pass` found before it found anything (`of`).
    pub fn of(pass: Pass) -> Found {
        Found {
            clusters: None,
            candidates: None,
            pass,
        }
    }

    /// Whether it found nothing, whichever pass it is of.
    pub fn is_empty(&self) -> bool {
        self.clusters.is_none() && self.candidates.is_none()
    }
}

/// What a lowering found in its discovery problem (`Discovery`): the groups
/// of vias whose cuts its solve chooses together, each a choice of its
/// single-cut pass's, its vias sorted, in the order found; and what each
/// pass found that found anything, in their order.
#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub groups: Vec<Vec<String>>,
    pub passes: Vec<Found>,
}

impl Discovery {
    /// This discovery with `found` after its passes, but each that found
    /// nothing (`then`).
    pub fn then(&self, found: &[Found]) -> Discovery {
        let mut passes = self.passes.clone();
        passes.extend(found.iter().filter(|f| !f.is_empty()).cloned());
        Discovery {
            groups: self.groups.clone(),
            passes,
        }
    }
}

/// What a lowering's first request decided where its solve put the native
/// rows elsewhere than they stand (`Decision`), which the drawing request
/// draws by: the option that the solve chose of each choice of vias' cuts,
/// by name; the offset of each row whose offset it decides, by the row's
/// name, and across, of each such frame, by the frame's name, so that the
/// decision names the client's rows and frames, not the lowering's
/// variables; the gaps between the rows there, top to bottom; the orders
/// that it took of those that a picture leaves open; the gaps between
/// frames side by side, left to right; the vias that the arrays' rule holds
/// apart; the shapes that cross a matched band under equal coverage; the
/// single-cut pass's choices of vias' cuts, the vias whose cut a connection
/// has alone, with those cuts (`targets`), and those that statements of
/// single cuts name (`stated`); what the two passes' discovery problems
/// found; the CP-SAT work of the two passes, which the drawing request
/// reports before its own; the decide pass's levels of the objective at its
/// point, which the drawing request reports beside its own; the bounds
/// that the decide pass read before its solve, which the drawing request
/// holds as it read them (`DecidedBounds`); the sides that the decide
/// pass's solve took of the pads that their rooms bring near other shapes,
/// which the drawing request holds (`SideDecided`); and the decide pass's
/// point (`point`): the value of each coordinate of its solve, in nm, by
/// its variable's name, sorted, but the rows' and the frames' offsets and
/// the rows' span's, which the offsets and the gaps give, and the binaries
/// and the solve's own variables that place a coordinate, which the
/// coordinates determine. The drawing request draws that point, checking it
/// against every row of its model, and solves nothing
/// (docs/proposals/done/lowering_objective.md, "The drawing request draws the
/// decided point"). Of a graph with sites, the alternative that the first
/// request chose of each site, by the site's name, in the sites' order
/// (`site_choices`), every other value being of the graph that those make
/// (`sites::materialize`), which the drawing request draws; none of a graph
/// without sites.
#[derive(Clone, Debug)]
pub struct Decision {
    pub chosen: Ordered<String, i64>,
    pub row_offsets: Ordered<String, i64>,
    pub frame_offsets: Ordered<String, i64>,
    pub gaps: Vec<i64>,
    pub orders: Vec<SpatialOrder>,
    pub apart: Vec<i64>,
    pub clusters: Clusters,
    pub crossings: BTreeSet<Crossing>,
    pub choices: Vec<CutChoice>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
    pub discovery: Discovery,
    pub work: Work,
    pub levels: DecidedLevels,
    pub bounds: DecidedBounds,
    pub sides: Vec<SideDecided>,
    pub point: Ordered<String, i64>,
    pub site_choices: Ordered<String, String>,
}

/// The bounds that a decide pass read before its solve, at the options
/// that it took, which the draw pass holds as the decide pass read them,
/// rather than reading them again on the rows as placed, where its proofs
/// and its choices' one option would read them otherwise
/// (`DecidedBounds`; docs/proposals/done/lowering_objective.md, "One
/// derivation"): each bound of an access's landing by native metal in its
/// lane (`landings`, `LandingBound`), in the order read, and each via's
/// rooms of its end pads about its point, by the via's name (`rooms`), in
/// the graph's order, each read with the routing that the via's wires lead
/// to at every option of its cuts (decisions/routing.md, "The lowering
/// keeps the room of the end pad ...").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecidedBounds {
    pub landings: Vec<LandingBound>,
    pub rooms: Vec<(String, Shape)>,
}

/// A bound of an access's landing by native metal in its lane as a decide
/// pass read it (`LandingBound`): the bound (`AccessBound`), where the
/// decide pass read it, on the rows as its request placed them; the
/// variable that its obstacle moves with in y, a row's offset (`row`), and
/// in x, a frame's offset (`frame`), each `$zero` where none, as a band's
/// are (`Band`); and their values where it read it (`row_offset`,
/// `frame_offset`), 0 of `$zero`, so that the draw pass holds it moved by
/// as much as those offsets move on the rows as placed again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandingBound {
    pub bound: AccessBound,
    pub row: String,
    pub row_offset: i64,
    pub frame: String,
    pub frame_offset: i64,
}

/// A lowering solved with every via one cut, before it draws (`FirstPass`,
/// the single-cut pass's, `passes::single_cut`): the shapes that it would
/// draw, each with its owner, whose cuts give each via's room
/// (`via_choices::room_targets`); and each node's net, by name, which
/// passes over the vias on the nets that statements keep single whole
/// (`room_targets`) and holds the vias that a statement names to its nets
/// (`via_choices::stated_vias`). It holds only what those two read.
#[derive(Clone, Debug, Default)]
pub struct FirstPass {
    pub drawn: Vec<(String, Shape)>,
    pub nets: Ordered<String, String>,
}

/// The gap between two neighbouring native rows, from the lower one's top
/// to the upper one's bottom, in nm (metric.py's `RowGap`): as placed, the
/// least at which a lowering's constraints can hold, whether the layout lets
/// a lowering widen it, and the frame of the two rows, where frames stand
/// side by side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowGap {
    pub upper: String,
    pub lower: String,
    pub placed: i64,
    pub least: i64,
    pub free: bool,
    pub frame: String,
}

/// The gap between two neighbouring frames side by side, from the left
/// one's envelope to the right one's, in nm (metric.py's `FrameGap`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameGap {
    pub left: String,
    pub right: String,
    pub placed: i64,
    pub least: i64,
    pub free: bool,
}

/// Why a room's solve couldn't determine its gaps (failures.py's
/// `Undetermined`): it is unanchored, nothing anchoring `names`; or, with
/// None, its least gaps depend on the metric solver's box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undetermined {
    pub names: Option<Vec<String>>,
}

/// The room between native rows that a lowering's constraints need, where
/// they can't hold as the rows are placed (metric.py's `Room`): the least
/// gaps at which they can, top to bottom, None where no gaps can make them
/// hold or the solve couldn't determine them; what the room is for, where
/// it isn't the constraints that the error lists; where no gaps make them
/// hold, some that can't whatever the gaps; the gaps between frames side by
/// side, left to right; whether frames stand side by side; and why the
/// solve couldn't determine the gaps, where it couldn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub gaps: Option<Vec<RowGap>>,
    pub of: String,
    pub conflict: Option<Conflict>,
    pub frames: Vec<FrameGap>,
    pub framed: bool,
    pub undetermined: Option<Undetermined>,
}

impl Room {
    /// Whether the room widens only gaps that the layout lets a lowering
    /// widen, and some (`widens`).
    pub fn widens(&self) -> bool {
        let every = self
            .gaps
            .iter()
            .flatten()
            .map(|g| (g.least > g.placed, g.free))
            .chain(self.frames.iter().map(|g| (g.least > g.placed, g.free)));
        let wider: Vec<bool> = every
            .filter(|(wider, _)| *wider)
            .map(|(_, free)| free)
            .collect();
        !wider.is_empty() && wider.into_iter().all(|free| free)
    }
}

/// The side of its obstacle that an access's landing keeps to (graph.py's
/// `AccessBound.side`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundSide {
    Above,
    Below,
}

/// The bound of a native access's landing by the obstacle that it keeps
/// clear of (graph.py's `AccessBound`): the access, the obstacle, its side
/// and the limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessBound {
    pub access: String,
    pub obstacle: Shape,
    pub side: BoundSide,
    pub limit: i64,
}

/// A statement that a drawing kept, which its caller applies to the layout
/// (`Drawn.kept`): a spacing, a width or a statement of the same metal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    Spaced(Spaced),
    Widened(Widened),
    SameMetal(SameMetal),
}

/// The CP-SAT work of one pass (`PassWork`): what each kind of call that
/// it made spent, each kind once, in `Call`'s order (`work::spend`), and
/// its units in all, each call's added in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct PassWork {
    pub pass: Pass,
    pub spent: Vec<Spent>,
    pub units: f64,
}

/// The CP-SAT work of a request's passes (`Work`), in the order that they
/// ran, and their units in all, each pass's added in that order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub passes: Vec<PassWork>,
    pub units: f64,
}

impl Work {
    /// The work of `passes`, in the order that they ran, their units in
    /// all each pass's added in that order (`of`).
    pub fn of(passes: Vec<PassWork>) -> Work {
        let units = passes.iter().fold(0.0, |all, p| all + p.units);
        Work { passes, units }
    }
}

/// The lowering's objective's levels at what a request drew (`Objective`),
/// each as decisions/routing.md defines it ("The lowering's
/// objective is lexicographic: ..."): the connections that the vias' rooms
/// make by one cut, but those that statements of single cuts name; the cuts
/// of rooms of two that stand across the line that they land on; of each
/// bound that a passive row keeps beyond its neighbour which the gaps'
/// floors don't hold, the outermost's first, the rows between it as far
/// apart as they stand, in nm (`row_places::between`), none where no such
/// bound is given; the lengths' terms, the cell's box's height and width, None where the
/// request has no box, and the wire length, in nm; the reach of the cell's
/// bounded edges, in nm; and the choices of vias' rooms other than their
/// preferred options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objective {
    pub connections_by_one_cut: i64,
    pub line_ends: i64,
    pub rows_between: Vec<i64>,
    pub box_height: Option<i64>,
    pub box_width: Option<i64>,
    pub wire_length: i64,
    pub bounded_edges: i64,
    pub choices_not_preferred: i64,
}

/// A decide pass's levels of the objective at its own point
/// (`DecidedLevels`), each as `Objective` defines it: the wire length and
/// the reach of the cell's bounded edges, in nm. The draw pass is to draw
/// what the decide pass decided, so a drawing's two are meant to be these
/// (docs/proposals/done/lowering_objective.md, "Step 1 in detail").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecidedLevels {
    pub wire_length: i64,
    pub bounded_edges: i64,
}

/// What narrowed a choice of vias' rooms before the solve (`RoomMode`), by
/// how many of the three ways its options take (`RoomMode::of`): none,
/// every way, the default (`cut_choices("auto")`); the heuristic mode, two
/// (`cut_choices("heuristic")`); or one, as a statement narrows it
/// (`two_cuts`, `single_cuts`'s `at`) and as a drawing request's decision
/// may offer it with no statement (`RoomTaken.stated` tells them apart).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomMode {
    Auto,
    Heuristic,
    Stated,
}

impl RoomMode {
    /// The mode of `choice` as the decide pass and the draw pass hold it,
    /// every way of its cuts, those that its own options don't take left
    /// out (`CutChoice::every_way`): its ways are those that its left-out
    /// ways leave of the three, as the draw pass holds it at the one option
    /// that the decide pass chose, whatever that option.
    pub fn of(choice: &CutChoice) -> RoomMode {
        match Way::ALL.len() - choice.left_out.len() {
            3 => RoomMode::Auto,
            2 => RoomMode::Heuristic,
            _ => RoomMode::Stated,
        }
    }
}

/// A via of a room (`RoomVia`): its name, its net and the cuts of its
/// stack that a connection has alone at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomVia {
    pub via: String,
    pub net: String,
    pub cuts: BTreeSet<String>,
}

/// The room that a choice of vias' cuts took (`RoomTaken`): the choice by
/// its name, the vias that it drew in its order, a via that two choices
/// name in the later's room, as the drawing draws it, the way that the
/// solve took, what narrowed its ways before the solve, by how many ways
/// its options take (`RoomMode`), the group that its vias form without
/// statements, which differs from its name where a statement of single
/// cuts split the group (`CutChoice.free`), and whether the first request's
/// statements give it, naming each of its vias (`stated`): its mode counts
/// options, of which a drawing request's decision may offer one with no
/// statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomTaken {
    pub choice: String,
    pub vias: Vec<RoomVia>,
    pub way: Way,
    pub mode: RoomMode,
    pub free: String,
    pub stated: bool,
}

/// An order that a drawing took of those that the graph leaves open
/// (`OrderTaken`), as `order` states it; whether its pair was among the
/// candidates of two or more relations of the last pass that completed
/// the orders (`open`); and whether a statement of an order gives it, its
/// pair, its side and its layers alike (`stated`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderTaken {
    pub order: Order,
    pub open: bool,
    pub stated: bool,
}

/// The side of an item's shapes that a via's pads on a layer stand on,
/// which the decide pass's solve chose among two sides or more, where the
/// via's room brings a pad near a shape of the item (`SideTaken`,
/// `SideDecided`, sides.rs's `NearPair`), keyed by the via, the pads' layer
/// and the item: a node or a segment of the graph's, a straight run of
/// several segments by its first, or, for shapes drawn before the routing,
/// the native object that holds them, `graph_order::UNHELD` for those that
/// none holds, and, where that holds several shapes there, the shape by
/// its place among them (`shape`, as `statements::Sided` names it); and the
/// side, as `side` states it, the via `relation` the item's shape, the one
/// that the solve's choice holds, which a statement of the side pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideTaken {
    pub via: String,
    pub layer: String,
    pub other: String,
    pub relation: Relation,
    pub shape: Option<i64>,
}

/// A side that the decide pass's solve took of the pads that a via's room
/// brings near a shape (`SideDecided`, `assembly::sides_decided`), keyed
/// and stated as a drawing reports one (`side`), which the draw pass holds
/// as it holds a statement of the side, so that the side is chosen once,
/// with the rooms, the orders and the gaps, and the draw pass chooses none
/// (docs/proposals/done/lowering_objective.md, step 3); and whether the solve
/// chose it among two sides or more (`open`), which the drawing reports,
/// rather than the differences leaving it one, which no statement need
/// pin, as a decide pass is left that one again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideDecided {
    pub side: SideTaken,
    pub open: bool,
}

/// The gap between two neighbouring native rows as a drawing stands them
/// (`GapTaken`): the upper row and the lower, by name; their frame as the
/// rows name it, "" where placement placed one frame, and where a request
/// gives no frames any one name, which names no declared frame; the gap
/// between their envelopes, in nm; and the gap as the first request's rows
/// state it between the same two rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GapTaken {
    pub upper: String,
    pub lower: String,
    pub frame: String,
    pub nm: i64,
    pub stated: Gap,
}

/// The gap between two neighbouring frames side by side as a drawing
/// stands them (`FrameGapTaken`): the left frame and the right, by name;
/// the gap between their envelopes, in nm; and the gap as the first
/// request's rows state it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameGapTaken {
    pub left: String,
    pub right: String,
    pub nm: i64,
    pub stated: Gap,
}

/// Each open choice's value as a request drew it, by the graph's and the
/// rows' names (`Choices`, proposals/done/lowering.md, step 6): the rooms of the
/// vias' cuts that drew a via, in the order of the choices; the orders that
/// the solve stated or chose of those that the graph leaves open, in its
/// order; the sides that the solve chose of the pads that their rooms
/// bring near other shapes, each key once, in the graph's order of the
/// pads and the shapes; the gaps
/// between the native rows, each frame's in turn, top to bottom, and
/// between frames side by side, left to right; and the alternative that the
/// lowering chose of each of its graph's sites, by the site's name, in the
/// sites' order, none of a graph without sites.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub rooms: Vec<RoomTaken>,
    pub orders: Vec<OrderTaken>,
    pub sides: Vec<SideTaken>,
    pub gaps: Vec<GapTaken>,
    pub frame_gaps: Vec<FrameGapTaken>,
    pub sites: Vec<(String, String)>,
}

impl Choices {
    /// The way of each via's cuts that the drawing took, by via, sorted: the
    /// way of the room that drew it, each via in one room as a drawing
    /// reports them, the later where a report that a message brings names
    /// one in two.
    pub fn ways(&self) -> BTreeMap<&str, Way> {
        self.rooms
            .iter()
            .flat_map(|r| r.vias.iter().map(move |v| (v.via.as_str(), r.way)))
            .collect()
    }
}

/// What a request of the lowering drew, as plain values (results.py's
/// `Drawn`): each point, by node; each shape, with its owner; how many
/// constraints the solve held; the straight runs; the accesses' bounds;
/// the orders that a picture leaves open, as the solve stated or chose
/// them; the exports' pins, by net; the wires that it ended at the cell's
/// edge, and those that may meet a neighbour's; the spacings, widths and
/// statements of the same metal that it kept; why it kept vias at one cut;
/// the vias that statements of single or of two cuts name that its graph
/// held, with the cuts that the single ones drew; the statements of orders
/// whose two objects it held; what its discovery problem found; its
/// objective's levels at what it drew, and its decide pass's two at that
/// pass's point, None where nothing was open and the decide pass drew; its
/// decide pass's point of each node, by name, as `points` gives its own,
/// which it draws, empty where nothing was open and the
/// decide pass drew (`decided_points`); the CP-SAT work of the passes that
/// drew it; and each open choice's value as it drew it, the way of each
/// via's cuts and the orders that it took among them.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub points: Vec<(String, i64, i64)>,
    pub shapes: Vec<(String, Shape)>,
    pub constraints: i64,
    pub runs: Vec<(String, Vec<String>)>,
    pub access_bounds: Vec<AccessBound>,
    pub orders: Vec<SpatialOrder>,
    pub pins: Vec<(String, Shape)>,
    pub to_edges: Vec<(String, Edge, Shape)>,
    pub meeting: Vec<(Edge, Shape)>,
    pub kept: Vec<Kept>,
    pub cuts_kept: Vec<(String, String)>,
    pub vias_found: BTreeSet<String>,
    pub named_cuts: Vec<NamedCut>,
    /// The cuts that its vias drew alone on their cut layers, each with its
    /// via, sorted by via and layer (`via_choices::drew`), which the cell
    /// records so that the redundant cuts' check names a single cut's via.
    pub single_vias: Vec<NamedCut>,
    pub orders_found: Vec<Order>,
    /// The rooms of the end pads that it kept, each with its via, which it
    /// draws none of (decisions/routing.md, "The lowering keeps
    /// the room of the end pad ...").
    pub end_rooms: Vec<(String, Shape)>,
    pub discovery: Discovery,
    pub objective: Objective,
    pub decided: Option<DecidedLevels>,
    pub decided_points: Vec<(String, i64, i64)>,
    pub work: Work,
    pub choices: Choices,
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
