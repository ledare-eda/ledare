//! The lowering's decision as values, in Rust (proposals/
//! lowering_in_rust.md, step 5): results.py's `Decision` and what it
//! carries, the arrays' rule's selection (`Clusters`, `Before`), a choice of
//! vias' cuts (`CutChoice`), the shapes that cross a matched band
//! (`Crossing`, `Band`) and what the discovery problem found (`Discovery`,
//! `Found`, `Candidates`); with via_choices.py's `way` and `every_way`,
//! which the drawing reads of a choice. An order is graph.proto's
//! `SpatialOrder`, as the Rust lowering reads the graph's messages. Its
//! mappings keep their order of insertion, as the Python's do
//! (`exact::Ordered`), and its sets are sorted, which the Python's
//! frozensets are not: nothing reads their order. The crate `messages`
//! decodes a decision from its message (lowering.proto's `Decision`).

use std::collections::BTreeSet;

use exact::Ordered;
use graph_rust_proto::ledare::routing::SpatialOrder;
use placing::Footprint;

/// The way of a via's cuts that a choice's option takes: two along x or
/// along y, or one cut (the Python's None).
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
/// and a grid step past its reach (`gaps`); the vias whose own cuts on a
/// layer stand nearer than the array's space, by via and layer (`tight`);
/// and the vias that it holds apart from cuts drawn before the routing, by
/// via and layer (`before`), which the placed objects that hold those cuts
/// name.
#[derive(Clone, Debug, Default)]
pub struct Clusters {
    pub pairs: BTreeSet<(String, BTreeSet<String>)>,
    pub gaps: Ordered<String, (i64, i64)>,
    pub tight: BTreeSet<(String, String)>,
    pub before: Ordered<(String, String), Before>,
}

impl Clusters {
    /// The gap that the rule holds between `a` and `b`, two cuts of
    /// different vias on one layer, or 0 (`gap`): the array's space where
    /// both keep it among their own cuts, else a grid step past the reach,
    /// `tight` held at a room of two here too. Panics where the layer of a
    /// pair that it holds has no gaps, where the Python raises KeyError,
    /// which the decoding refuses.
    pub fn gap(&self, a: &Footprint, b: &Footprint, tight: &BTreeSet<(String, String)>) -> i64 {
        if a.layer != b.layer || a.owner == b.owner {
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
        space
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
    ) -> i64 {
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
        space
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

    fn layer_gaps(&self, layer: &str) -> (i64, i64) {
        *self
            .gaps
            .get(&layer.to_string())
            .unwrap_or_else(|| panic!("no gaps of layer {layer}, a KeyError in the Python"))
    }
}

/// Vias whose cuts the solve chooses together (`CutChoice`), named after
/// its first via: each via with the cuts of its stack that a connection has
/// alone at it; the options, each a way of those cuts, by cut, alike at
/// each cut; the axis that the vias' wires all run along, None where they
/// run along both or none; the axis of the line that their cuts stand on
/// where the PDK asks for end pads at them; the ways that the solve never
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
    /// The choice as the decide pass takes it (via_choices.py's
    /// `every_way`): its options every way of its first option's cuts, two
    /// along x, two along y and one, and those that its own don't hold left
    /// out. Panics where it has no option or an option no cut, where the
    /// Python raises IndexError, which the decoding refuses.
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

/// The way that an option of a choice of cuts takes (via_choices.py's
/// `way`): its first cut's, alike at each cut. Panics where it has no cut,
/// as `every_way` does.
pub fn way(option: &[(String, Way)]) -> Way {
    option[0].1
}

/// A band of the gates of a statement of matching (`Band`): the statement,
/// by its text; the variable that its gates move with in y, a row's offset,
/// `$zero` where none, and their bottom and top above it; and the variable
/// that they move with in x, a frame's offset, `$zero` where none.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Band {
    pub statement: String,
    pub row: String,
    pub y0: i64,
    pub y1: i64,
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

/// The orders' candidates of a pass that completes the orders that the
/// graph leaves open (`Candidates`): those of one relation, forced, and
/// those of more, each with its relations, as found.
pub type Candidates = (Vec<SpatialOrder>, Vec<Vec<SpatialOrder>>);

/// What one pass of a lowering found in its discovery problem (`Found`):
/// the arrays' rule's selection, None in a pass that selects none; and the
/// orders' candidates, None in a pass that completes no order.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub clusters: Option<Clusters>,
    pub candidates: Option<Candidates>,
}

impl Found {
    /// Whether it found nothing, as the Python's `Found()` is.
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
/// by name; each row's offset and each frame's across, by variable; the
/// gaps between the rows there, top to bottom; the orders that it took of
/// those that a picture leaves open; the gaps between frames side by side,
/// left to right; the vias that the arrays' rule holds apart; the shapes
/// that cross a matched band under equal coverage; the single-cut pass's
/// choices of vias' cuts, the vias whose cut a connection has alone, with
/// those cuts (`targets`), and those that statements of single cuts name
/// (`stated`); and what the two passes' discovery problems found.
#[derive(Clone, Debug)]
pub struct Decision {
    pub chosen: Ordered<String, i64>,
    pub offsets: Ordered<String, i64>,
    pub gaps: Vec<i64>,
    pub orders: Vec<SpatialOrder>,
    pub apart: Vec<i64>,
    pub clusters: Clusters,
    pub crossings: BTreeSet<Crossing>,
    pub choices: Vec<CutChoice>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
    pub discovery: Discovery,
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
