// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The current in each wire and cut of a cell, at each of its block's
//! states and over each of its activities' periods (measure.py's
//! `measure_entering`), found by the crate (proposals/done/layout_in_rust.md,
//! step 16g): what enters each net's regions split over its network, at
//! every set of resistances and every exit, the worst kept wire by wire and
//! figure by figure (worst.rs), the figures over a period (figures.rs); and
//! what the network can't carry as drawn, current into metal that no pin
//! leads out of, or into diffusion that no contact joins to metal. Each
//! net's network stays the crate's.
//!
//! Its arithmetic is the Python's, in its order, where NumPy's and SciPy's
//! are known: a sum is NumPy's (`signoff_numpy::sum`), a cross-section's
//! current SciPy's product of its sparse matrices, in their order
//! (`Readout`), and the potentials the solve's own (solve.rs), as solving.py
//! called it. What enters each node, a matrix product that NumPy left to
//! BLAS, is summed in the regions' order (`product`), as BLAS's order, of
//! the kernel that it picks for the processor, can't be matched: exact
//! where one region feeds a node, as on every block, and within an ulp of
//! BLAS's where several do, as overlapping capacitor plates may, within
//! Decided 8's tolerance of the Python's (decisions/signoff.md, "The
//! tolerance that a port starts from"). On the blocks every figure,
//! finding and name is the same.
//!
//! The parts that the poly checks' measuring shares, a crate of its own
//! (poly.rs), are public: where the currents enter, a net's pieces and
//! their exits, a piece solved, what is kept of its rows, their units, its
//! wires and its conductances.

use std::collections::{HashMap, HashSet};

use electromigration_report_rust_proto::ledare::{LayerCurrent, NetCurrent, WireCurrent};
use geometry::Rect;
use signoff_numpy::sum;
use tech::{Resistances, Reversing, Tech};

pub use crate::diagonal_groups::MOST_GROUPING_STEPS;
use crate::diagonal_groups::{DiagSeg, group_diagonals};
use crate::exact::next_up_pos;
use crate::figures::{FIGURES, Period, over_periods, period_carried};
use crate::mesh::{Axis, Span};
use crate::solve::{self, Factored};
use crate::worst::{self, Kept, Matrix, Named, Names};
use crate::{
    Amount, Cell, Exit, Index, LayerSections, Network, NetworkBudgets, Raised, Rules, Section,
    Sets, each_network_with_budgets, map_index_error,
};

/// A current smaller than this, in amperes, 1 pA, is none (entering.py's
/// `FLOOR`).
pub const FLOOR: f64 = 1e-12;

/// How far the currents into a part of a net's metal that has no pin, or
/// into diffusion that no contact joins to metal, may be from adding up to
/// nothing, as a fraction of their sizes: a numerical check that the
/// simulated currents balance, within the simulator's tolerance on
/// Kirchhoff's current law, so that none is left where nothing carries it
/// out; not a design limit (decisions/signoff.md, "Each net's current
/// is split over a mesh of its drawn metal ...").
pub const KCL_TOLERANCE: f64 = 1e-3;

/// The names of the figures of a wire's current (figures.py's `FIGURES`).
const FIGURE_NAMES: [&str; FIGURES] = ["average", "bidirectional", "each direction", "rms"];

/// The sets of resistances, in the order the check takes them, and their
/// names (tech.py's `RESISTANCES`).
pub const RESISTANCES: [(Resistances, &str); 3] = [
    (Resistances::Typical, "typical"),
    (Resistances::High, "high"),
    (Resistances::Low, "low"),
];

/// What enters a cell's regions at a DC state or over an activity's period
/// (entering.py's `Entering`), at a condition: by region, in the order
/// first entered, each region's current one value at a DC state, or one
/// at each of `times`; the sizes of the currents that make it up, by
/// region; and what the floor left out of it, by region.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entering {
    pub state: String,
    pub condition: String,
    pub times: Option<Vec<f64>>,
    pub amperes: Vec<(i64, Vec<f64>)>,
    pub gross: HashMap<i64, Vec<f64>>,
    pub left_out: HashMap<i64, Vec<f64>>,
}

impl Entering {
    /// at.py's `At.describe`.
    pub fn describe(&self) -> String {
        if self.condition.is_empty() {
            self.state.clone()
        } else {
            format!("{} at {}", self.state, self.condition)
        }
    }
}

/// What enters a cell's regions over an activity's period that the
/// measuring derives where it needs it, rather than holds, as of a period
/// that names its plot's rows (the readings' `Stored`): its state and
/// condition; its times, held where they are asked for; the regions that its
/// currents enter, in the order first entered; and, of any of the regions,
/// what enters each, the sizes of what makes it up and what the floor left
/// out of it, a row each at each of its times, none of a region that has
/// none, as `Entering` holds them; and a key, which two periods share where
/// they are one, as the logical entries of a pool's group share their stored
/// entry's, whose figures the measuring integrates once.
pub trait Derive {
    fn state(&self) -> &str;
    fn condition(&self) -> &str;
    fn points(&self) -> usize;
    fn times(&self) -> Result<Vec<f64>, Raised>;
    fn entered(&self) -> &[i64];
    fn regions(&self, regions: &[i64]) -> Result<Derived, Raised>;
    fn key(&self) -> usize;
}

/// What a period that the measuring derives gives of each of the regions
/// asked for, in their order, as `Entering` holds them: what enters it,
/// the sizes of what makes it up and what the floor left out of it, a row
/// each at each of its times, none of a region that has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Derived {
    pub amperes: Vec<Option<Vec<f64>>>,
    pub gross: Vec<Option<Vec<f64>>>,
    pub left_out: Vec<Option<Vec<f64>>>,
}

/// A DC state or an activity's period at a condition, as the measuring
/// reads it: what enters each region held (`Entering`), or, of a period
/// that it derives where it needs it, derived then and dropped after
/// (`Derive`), so that it holds no period's currents beyond one.
#[derive(Clone, Copy)]
pub enum State<'a> {
    Held(&'a Entering),
    Derived(&'a dyn Derive),
}

impl State<'_> {
    /// Whether it is a DC state, of no times.
    pub fn is_dc(&self) -> bool {
        match self {
            State::Held(at) => at.times.is_none(),
            State::Derived(_) => false,
        }
    }

    /// Its state's name.
    pub fn state(&self) -> &str {
        match self {
            State::Held(at) => &at.state,
            State::Derived(at) => at.state(),
        }
    }

    /// Its condition, for people.
    pub fn condition(&self) -> &str {
        match self {
            State::Held(at) => &at.condition,
            State::Derived(at) => at.condition(),
        }
    }

    /// at.py's `At.describe`.
    pub fn describe(&self) -> String {
        if self.condition().is_empty() {
            self.state().to_string()
        } else {
            format!("{} at {}", self.state(), self.condition())
        }
    }

    /// The sizes of what makes up what enters `region` of a state held.
    fn gross(&self, region: i64) -> Option<&[f64]> {
        match self {
            State::Held(at) => at.gross.get(&region).map(Vec::as_slice),
            State::Derived(_) => None,
        }
    }

    /// What the floor left out of `region` of a state held.
    fn left_out(&self, region: i64) -> Option<&[f64]> {
        match self {
            State::Held(at) => at.left_out.get(&region).map(Vec::as_slice),
            State::Derived(_) => None,
        }
    }

    /// The key of a period that it derives, which two periods share where
    /// they are one; none of one held.
    fn key(&self) -> Option<usize> {
        match self {
            State::Held(_) => None,
            State::Derived(at) => Some(at.key()),
        }
    }
}

/// A DC state's value of `values`, a region's: its one value, 0 where it
/// has none (measure.py's `rested`'s `float(amperes.get(region, 0.0))`).
pub fn rested(values: Option<&[f64]>) -> f64 {
    values.and_then(|v| v.first().copied()).unwrap_or(0.0)
}

/// What `measure_entering` refused: what the Python raised itself; the
/// rules' error, the Python's `TechError`; or the solve's.
#[derive(Debug)]
pub enum Refused {
    Raised(Raised),
    Tech(tech::Error),
    Solve(solve::Error),
}

impl From<Raised> for Refused {
    fn from(raised: Raised) -> Self {
        Refused::Raised(raised)
    }
}

impl From<tech::Error> for Refused {
    fn from(error: tech::Error) -> Self {
        Refused::Tech(error)
    }
}

impl From<solve::Error> for Refused {
    fn from(error: solve::Error) -> Self {
        Refused::Solve(error)
    }
}

/// Python's `max(a, b)`: `a` unless `b` is larger, so that a NaN first
/// stays.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Python's `max` of `values`, `default` where there are none.
fn python_max_of(values: impl IntoIterator<Item = f64>, default: f64) -> f64 {
    let mut values = values.into_iter();
    let Some(first) = values.next() else {
        return default;
    };
    values.fold(first, python_max)
}

/// Python's `.4g` of `value`.
fn general(value: f64) -> String {
    python_format::format_general(value, 4)
}

/// The length that NumPy's `broadcast_arrays` broadcasts vectors of
/// `lengths` to: a vector of one value to any other's, none at all where
/// one has none; its ValueError, in its words, of two others that differ.
fn broadcast(lengths: &[usize]) -> Result<usize, Raised> {
    let mut found: Option<(usize, usize)> = None;
    for (i, &n) in lengths.iter().enumerate() {
        if n == 1 {
            continue;
        }
        match found {
            None => found = Some((i, n)),
            Some((_, size)) if size == n => {}
            Some((j, size)) => {
                return Err(Raised::Value(format!(
                    "shape mismatch: objects cannot be broadcast to a single shape.  Mismatch \
                     is between arg {j} with shape ({size},) and arg {i} with shape ({n},)."
                )));
            }
        }
    }
    Ok(found.map_or(1, |(_, n)| n))
}

/// measure.py's `unbalanced`: `left`, what should add up to nothing, where
/// it doesn't, at its worst time; None where it does. Each of `left`,
/// `scale` and `left_out` is one value or one at each time, broadcast as
/// NumPy broadcasts them (`broadcast`), its ValueError of others.
pub fn unbalanced(left: &[f64], scale: &[f64], left_out: &[f64]) -> Result<Option<f64>, Raised> {
    let n = broadcast(&[left.len(), scale.len(), left_out.len()])?;
    let at = |v: &[f64], i: usize| if v.len() == 1 { v[0] } else { v[i] };
    // NumPy's argmax of each time's size where it is over, else -1: the
    // first of the largest, none of which is NaN, as a size over is a
    // number.
    let mut found: Option<(f64, usize)> = None;
    for i in 0..n {
        let l = at(left, i);
        let excess = l.abs() - (1.0 + KCL_TOLERANCE) * at(left_out, i);
        if excess >= FLOOR && excess > KCL_TOLERANCE * at(scale, i) {
            let size = l.abs();
            if found.is_none_or(|(most, _)| size > most) {
                found = Some((size, i));
            }
        }
    }
    Ok(found.map(|(_, i)| at(left, i)))
}

/// Where the currents into a net's regions enter its network (solving.py's
/// `Feeds`): the nodes that any region's contacts or plates are on,
/// ascending; the regions, ascending; and each node's share of an ampere
/// into each region, a row each.
pub struct Feeds {
    pub nodes: Vec<i64>,
    pub regions: Vec<i64>,
    pub shares: Vec<Vec<f64>>,
}

impl Feeds {
    pub fn of(network: &Network) -> Feeds {
        let mut regions: Vec<i64> = network.contacts.iter().map(|(r, _)| *r).collect();
        regions.sort_unstable();
        let mut nodes: Vec<i64> = (network.contacts.iter())
            .flat_map(|(_, found)| found.iter().map(|(n, _)| *n))
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let row: HashMap<i64, usize> = nodes.iter().enumerate().map(|(k, n)| (*n, k)).collect();
        let contacts: HashMap<i64, &Vec<(i64, Amount)>> =
            network.contacts.iter().map(|(r, f)| (*r, f)).collect();
        let mut shares = vec![vec![0.0; regions.len()]; nodes.len()];
        for (column, region) in regions.iter().enumerate() {
            let found = contacts[region];
            // The Python's `sum`, from the int 0: an int while every share
            // is, else a float.
            let total = (found.iter()).fold(Amount::Int(0), |sum, (_, c)| match (sum, *c) {
                (Amount::Int(a), Amount::Int(b)) => Amount::Int(a + b),
                (a, b) => Amount::Float(as_float(a) + as_float(b)),
            });
            for (node, c) in found {
                let share = match (*c, total) {
                    (Amount::Int(a), Amount::Int(b)) => python_format::true_divide_wide(a, b),
                    (a, b) => as_float(a) / as_float(b),
                };
                shares[row[node]][column] += share;
            }
        }
        Feeds {
            nodes,
            regions,
            shares,
        }
    }
}

/// An amount as Python's float.
fn as_float(amount: Amount) -> f64 {
    match amount {
        // Rust's cast rounds to the nearest, ties to even, as Python's.
        Amount::Int(n) => n as f64,
        Amount::Float(f) => f,
    }
}

/// figures.py's `figure_limits`: the limits of each figure of a wire or
/// cut on `layer`, on `below` for a contact, at a junction of
/// `temperature_c`, in mA per um or per cut: NaN for one that doesn't
/// apply, 0 for a layer that no source limits.
fn figure_limits(
    tech: &Tech,
    temperature_c: f64,
    layer: &str,
    below: &str,
) -> Result<[f64; FIGURES], tech::Error> {
    if tech.unlimited().iter().any(|l| l == layer) {
        return Ok([0.0, f64::NAN, 0.0, f64::NAN]);
    }
    let below = if tech.is_cut(layer) { below } else { "" };
    let steady = tech.current_limit(layer, temperature_c, below)?;
    let reversing = if tech.gives(layer, temperature_c, Reversing::Bidirectional, below)? {
        tech.reversing_limit(layer, temperature_c, Reversing::Bidirectional, below)?
    } else {
        f64::NAN
    };
    let rms = if tech.gives(layer, temperature_c, Reversing::Rms, below)? {
        tech.reversing_limit(layer, temperature_c, Reversing::Rms, below)?
    } else {
        f64::NAN
    };
    let each = if reversing.is_nan() { steady } else { f64::NAN };
    Ok([steady, reversing, each, rms])
}

/// solving.py's `components`: each piece of the network, its nodes
/// ascending, the pieces in the order of their least nodes.
pub fn components(network: &Network) -> Vec<Vec<usize>> {
    let mut sets = Sets::default();
    for _ in 0..network.nodes {
        sets.add();
    }
    for (&a, &b) in network.a.iter().zip(&network.b) {
        sets.union(a as usize, b as usize);
    }
    let mut order: Vec<usize> = Vec::new();
    let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
    for node in 0..network.nodes {
        let root = sets.find(node);
        (found.entry(root))
            .or_insert_with(|| {
                order.push(root);
                Vec::new()
            })
            .push(node);
    }
    (order.into_iter())
        .map(|r| found.remove(&r).unwrap_or_default())
        .collect()
}

/// solving.py's `exits`: where the current leaves the piece whose nodes
/// `member` marks: every pin on it joined at its middle, where there is
/// more than one, then each pin on it alone, at its middle and at either
/// end.
pub fn exits(network: &Network, member: &[bool]) -> Result<Vec<Exit>, Raised> {
    let on = |node: i64| member[node as usize];
    let pins: Vec<&[Exit; 3]> = network.pins.iter().filter(|p| on(p[0].nodes[0])).collect();
    let mut found = Vec::new();
    if pins.len() > 1 {
        let mut middles: Vec<i64> = pins.iter().map(|p| p[0].nodes[0]).collect();
        middles.sort_unstable();
        middles.dedup();
        found.push(Exit {
            nodes: middles,
            name: "every pin joined, at its middle".to_string(),
        });
    }
    for pin in pins {
        for exit in pin {
            if !on(exit.nodes[0]) {
                return Err(Raised::Electromigration(format!(
                    "{}: its {} isn't on the piece of its metal that the pin's middle is on",
                    network.net, exit.name
                )));
            }
            found.push(exit.clone());
        }
    }
    Ok(found)
}

/// A net's shapes as the report names them: each layer's rectangles, and
/// which instance one level down holds each (`Flat.held`); and which holds
/// each of the cell's shapes, `none` for any it doesn't say.
pub struct Drawn<'a> {
    shapes: HashMap<String, (Vec<Rect>, Vec<usize>)>,
    owners: &'a [Holder],
    none: Holder,
}

/// The instance one level down that holds a shape, and its net as that
/// instance's cell names it: "" and "" for the cell's own.
pub type Holder = (String, String);

impl<'a> Drawn<'a> {
    /// `network`'s shapes, of `cell`'s, each with its index among them, by
    /// which `owners` says what holds it, each the cell's own where it says
    /// nothing.
    pub fn of(network: &Network, cell: &Cell, owners: &'a [Holder]) -> Drawn<'a> {
        Drawn {
            shapes: (network.shapes.iter())
                .map(|(layer, ks)| {
                    let rects = ks.iter().map(|&k| cell.shapes[k].rect).collect();
                    (layer.clone(), (rects, ks.clone()))
                })
                .collect(),
            owners,
            none: Default::default(),
        }
    }

    /// What holds the cell's shape `k`.
    fn owner(&self, k: usize) -> &Holder {
        self.owners.get(k).unwrap_or(&self.none)
    }

    /// The net's drawn shapes on `layer`.
    pub fn rects(&self, layer: &str) -> &[Rect] {
        self.shapes.get(layer).map_or(&[], |(r, _)| r.as_slice())
    }

    /// network.py's `crossed`: the drawn shapes that `section` crosses.
    pub fn crossed(&self, section: &Section) -> Vec<Rect> {
        (self.rects(&section.layer).iter())
            .copied()
            .filter(|r| crosses(section, r))
            .collect()
    }

    /// network.py's `holder`: the instance that holds every shape that
    /// `section` crosses, "" and "" where they are of more than one.
    pub fn holder(&self, section: &Section) -> (String, String) {
        let Some((rects, ks)) = self.shapes.get(&section.layer) else {
            return Default::default();
        };
        let found: HashSet<&(String, String)> = (rects.iter().zip(ks))
            .filter(|(r, _)| crosses(section, r))
            .map(|(_, &k)| self.owner(k))
            .collect();
        only(found)
    }
}

/// The one of `found`, "" and "" where there are more or none (network.py's
/// `_holder`).
fn only(found: HashSet<&(String, String)>) -> (String, String) {
    if found.len() == 1 {
        found.into_iter().next().cloned().unwrap_or_default()
    } else {
        Default::default()
    }
}

/// network.py's `Section.crosses`: whether the span runs over `rect` for a
/// stretch.
fn crosses(section: &Section, rect: &Rect) -> bool {
    match section.span {
        Span::Axis {
            axis: Axis::X,
            at,
            low,
            high,
        } => {
            let (x0, y0, x1, y1) = (
                rect.x0 as f64,
                rect.y0 as f64,
                rect.x1 as f64,
                rect.y1 as f64,
            );
            x0 <= at && at <= x1 && y0 < high && low < y1
        }
        Span::Axis {
            axis: Axis::Y,
            at,
            low,
            high,
        } => {
            let (x0, y0, x1, y1) = (
                rect.x0 as f64,
                rect.y0 as f64,
                rect.x1 as f64,
                rect.y1 as f64,
            );
            y0 <= at && at <= y1 && x0 < high && low < x1
        }
        Span::Diagonal {
            x0: ax,
            y0: ay,
            x1: bx,
            y1: by,
        } => {
            let (rx0, ry0, rx1, ry1) = (rect.x0, rect.y0, rect.x1, rect.y1);
            let dx = u128::from(bx.abs_diff(ax));
            if by > ay {
                let dy = u128::from(by.abs_diff(ay));
                rx0 < bx
                    && ax < rx1
                    && ry0 < by
                    && ay < ry1
                    && (rx0 <= ax
                        || u128::from(rx0.abs_diff(ax)) * dy < u128::from(ry1.abs_diff(ay)) * dx)
                    && (ry0 <= ay
                        || u128::from(ry0.abs_diff(ay)) * dx < u128::from(rx1.abs_diff(ax)) * dy)
            } else {
                let dy = u128::from(ay.abs_diff(by));
                rx0 < bx
                    && ax < rx1
                    && by < ry1
                    && ry0 < ay
                    && (rx0 <= ax
                        || u128::from(rx0.abs_diff(ax)) * dy < u128::from(ay.abs_diff(ry0)) * dx)
                    && (ay <= ry1
                        || u128::from(ay.abs_diff(ry1)) * dx < u128::from(rx1.abs_diff(ax)) * dy)
            }
        }
    }
}

/// What is kept of one kind of a net's rows, its cross-sections or its
/// cuts (worst.py's `Worst`'s): the most of its limit that each row
/// carried, its value, its limit and which of `Worst.by` put it there, and
/// what may name it.
pub struct Store {
    pub key: Vec<f64>,
    pub value: Vec<f64>,
    pub limit: Vec<f64>,
    pub by: Vec<i64>,
    pub names: Names,
}

impl Store {
    /// What is kept of `rows` rows, none kept yet.
    pub fn of(rows: usize) -> Result<Store, Raised> {
        let names = Names::new(rows)?;
        Ok(Store {
            key: vec![-1.0; rows],
            value: vec![0.0; rows],
            limit: vec![0.0; rows],
            by: vec![0; rows],
            names,
        })
    }

    /// worst.py's `record` of this kind: `value`, a row each and a column
    /// for each of `Worst.by` from `first` on, against `limits`.
    pub fn record(
        &mut self,
        value: Matrix<'_>,
        limits: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        if value.rows == 0 {
            return Ok(());
        }
        let kept = Kept {
            key: &mut self.key,
            value: &mut self.value,
            limit: &mut self.limit,
            by: &mut self.by,
        };
        worst::record(kept, &mut self.names, value, limits, first)
    }
}

/// What is kept of a net (worst.py's `Worst`): its cross-sections' and its
/// cuts', and which state or activity at a condition, set of resistances,
/// exit and figure each of their `by` is: the state's index, the set's
/// name, the exit's name and the figure's index.
struct Worst {
    section: Store,
    cut: Store,
    by: Vec<(usize, &'static str, String, usize)>,
}

/// The rules that a net's measuring reads, and the figures' limits that it
/// has read, by layer and, for a contact, what it is on.
struct Reading<'a> {
    tech: &'a Tech,
    temperature_c: f64,
    limits: HashMap<(String, String), [f64; FIGURES]>,
}

impl Reading<'_> {
    /// measure.py's `limit`: `layer`'s limits, on `below` for a cut, read
    /// once.
    fn limit(&mut self, layer: &str, below: &str) -> Result<[f64; FIGURES], tech::Error> {
        let below = if self.tech.is_cut(layer) { below } else { "" };
        let key = (layer.to_string(), below.to_string());
        if let Some(found) = self.limits.get(&key) {
            return Ok(*found);
        }
        let found = figure_limits(self.tech, self.temperature_c, layer, below)?;
        self.limits.insert(key, found);
        Ok(found)
    }
}

/// The cell's measuring: each net that carries current, 1 pA or more, its
/// `amperes` and its layers' worst wires and cuts and those over their
/// limits, in the PDK's order of layers (`NetCurrent`); and the problems,
/// in the Python's words and order (measure.py's `measure_entering`).
/// `held` says which instance one level down holds each of the cell's
/// shapes, none if empty.
#[allow(clippy::too_many_arguments)]
pub fn measure_entering(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[Entering],
    size: f64,
    aspect: f64,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    let states: Vec<State<'_>> = states.iter().map(State::Held).collect();
    measure_states(
        cell,
        held,
        rules,
        tech,
        temperature_c,
        &states,
        size,
        aspect,
    )
}

/// `measure_entering` of `states`, each held or derived where the measuring
/// needs it (`State`): the same measuring, in the same order, of the same
/// currents, so that each net's figures, its kept rows and its problems are
/// those of the states held whole.
#[allow(clippy::too_many_arguments)]
pub fn measure_states(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: f64,
    aspect: f64,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_budgets(
        cell,
        held,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        NetworkBudgets::streaming(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_states_with_budgets(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: f64,
    aspect: f64,
    budgets: NetworkBudgets,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    let has_switching = states.iter().any(|at| !at.is_dc());
    let mut layer_sections: HashMap<String, LayerSections> = HashMap::new();
    if has_switching {
        for layer in &rules.wires {
            let factor = match figure_limits(tech, temperature_c, layer, "") {
                Ok([_, reversing, _, _]) if reversing.is_nan() => 1.0,
                Ok([steady, reversing, _, _])
                    if reversing.is_finite()
                        && reversing > 0.0
                        && steady.is_finite()
                        && steady > 0.0 =>
                {
                    next_up_pos(1.0 + next_up_pos(steady / reversing))
                }
                _ => f64::INFINITY,
            };
            layer_sections.insert(layer.clone(), LayerSections::CurrentDensity(factor));
        }
    }
    let mut reading = Reading {
        tech,
        temperature_c,
        limits: HashMap::new(),
    };
    // Each layer's place, wires then cuts, a name given twice at its last,
    // as the Python's dict kept it.
    let mut order: HashMap<String, usize> = HashMap::new();
    let cuts = tech.pdk().layout.cuts.iter().map(|c| c.name.as_str());
    for (i, layer) in tech.wires().into_iter().chain(cuts).enumerate() {
        order.insert(layer.to_string(), i);
    }
    let dc: Vec<usize> = (0..states.len()).filter(|&i| states[i].is_dc()).collect();
    let switching: Vec<usize> = (0..states.len()).filter(|&i| !states[i].is_dc()).collect();
    let amperes = (states.iter())
        .map(|at| match at {
            State::Held(at) => at.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect(),
            State::Derived(_) => HashMap::new(),
        })
        .collect();
    let ats = Ats {
        states,
        amperes,
        dc: &dc,
        switching: &switching,
    };
    let mut contacted: HashSet<i64> = HashSet::new();
    let mut nets = Vec::new();
    let mut net_problems = Vec::new();
    each_network_with_budgets(
        cell,
        rules,
        size,
        aspect,
        None,
        LayerSections::CurrentDensity(1.0),
        has_switching.then_some(&layer_sections),
        budgets,
        |network| -> Result<(), Refused> {
            // Each of the network's shapes' holders, as network.py's
            // `_network_of` looked them up of `held`, its cuts' first: an
            // IndexError of a shape past its end.
            let ks = (network.cuts.iter().flat_map(|c| c.shapes.iter()))
                .chain(network.shapes.iter().flat_map(|(_, ks)| ks.iter()));
            if !held.is_empty() && ks.copied().any(|k| k >= held.len()) {
                return Err(Refused::Raised(Raised::Index(
                    "list index out of range".to_string(),
                )));
            }
            contacted.extend(network.contacts.iter().map(|&(r, _)| r));
            let Some((amperes, worst)) =
                measure_net(&network, &mut reading, &ats, &mut net_problems)?
            else {
                return Ok(());
            };
            let drawn = Drawn::of(&network, cell, held);
            let mut layers = layers(&network, &worst, &drawn, states)?;
            layers.sort_by_key(|l| order.get(&l.layer).copied().unwrap_or(order.len()));
            nets.push(NetCurrent {
                net: network.net,
                amperes,
                layers,
                ..Default::default()
            });
            Ok(())
        },
    )
    .map_err(|stopped| match stopped {
        crate::Stopped::Raised(raised) => Refused::Raised(raised),
        crate::Stopped::Sink(refused) => refused,
    })?;
    let mut problems = Vec::new();
    for at in states {
        problems.extend(contactless(cell, *at, &contacted)?);
    }
    problems.extend(net_problems);
    Ok((nets, problems))
}

/// The states and activities at their conditions, what enters each region
/// at each of those held, by region, and which are DC states and which
/// activities, each by its index, in their order.
struct Ats<'a> {
    states: &'a [State<'a>],
    amperes: Vec<HashMap<i64, &'a [f64]>>,
    dc: &'a [usize],
    switching: &'a [usize],
}

/// measure.py's `_contactless`: what enters diffusion, a tap or poly that
/// no contact joins to metal, at `at`, and doesn't add up to nothing; of a
/// period derived, of the regions that no contact joins derived alone.
fn contactless(
    cell: &Cell,
    at: State<'_>,
    contacted: &HashSet<i64>,
) -> Result<Vec<String>, Raised> {
    let mut problems = Vec::new();
    let mut each = |region: i64, amperes: &[f64], gross: Option<&[f64]>, out: Option<&[f64]>| {
        let gross = gross.ok_or(Raised::Key(region))?;
        let out = out.unwrap_or(&[0.0][..]);
        if let Some(left) = unbalanced(amperes, gross, out)? {
            let shape = usize::try_from(region)
                .ok()
                .and_then(|r| cell.shapes.get(r))
                .ok_or_else(|| Raised::Index("list index out of range".to_string()))?;
            problems.push(format!(
                "{}: {} uA enters {}'s {} at {}, which no contact joins to metal",
                at.describe(),
                general(left * 1e6),
                shape.net,
                shape.layer,
                shape.rect
            ));
        }
        Ok::<(), Raised>(())
    };
    match at {
        State::Held(held) => {
            for (region, amperes) in &held.amperes {
                if contacted.contains(region) {
                    continue;
                }
                each(
                    *region,
                    amperes,
                    held.gross.get(region).map(Vec::as_slice),
                    held.left_out.get(region).map(Vec::as_slice),
                )?;
            }
        }
        State::Derived(derived) => {
            let regions: Vec<i64> = (derived.entered().iter().copied())
                .filter(|region| !contacted.contains(region))
                .collect();
            if regions.is_empty() {
                return Ok(problems);
            }
            let rows = derived.regions(&regions)?;
            for (k, &region) in regions.iter().enumerate() {
                each(
                    region,
                    rows.amperes[k].as_deref().unwrap_or(&[]),
                    rows.gross[k].as_deref(),
                    rows.left_out[k].as_deref(),
                )?;
            }
        }
    }
    Ok(problems)
}

/// What enters each node of `feeds` at each DC state of `dc`, a row each,
/// of each region's `value` (`feeds.shares @ rested(...)`): summed in the
/// regions' order, where NumPy's product was BLAS's, of a kernel that BLAS
/// picks for the processor; the same where one region feeds the node.
pub fn product(feeds: &Feeds, dc: &[usize], value: impl Fn(usize, i64) -> f64) -> Vec<Vec<f64>> {
    let rested: Vec<Vec<f64>> = (dc.iter())
        .map(|&i| feeds.regions.iter().map(|&r| value(i, r)).collect())
        .collect();
    (feeds.shares.iter())
        .map(|row| {
            (rested.iter())
                .map(|values| row.iter().zip(values).fold(0.0, |s, (a, b)| s + a * b))
                .collect()
        })
        .collect()
}

/// An activity's currents into some of a net's regions, a row each at each
/// of its times: what enters each region, the sizes of what makes it up,
/// and what the floor left out of it, none of a region that has none; and
/// its times.
struct Wave<'s> {
    times: std::borrow::Cow<'s, [f64]>,
    w: Vec<Vec<f64>>,
    gross: Vec<Vec<f64>>,
    left_out: Vec<Option<Vec<f64>>>,
}

/// An activity's period as a net's measuring keeps it, its wave read again
/// where it is needed: its index among the states, its number of times,
/// what it carries, its average and its most at any time, or what computing
/// that refused, and which of the net's regions its currents enter
/// (`switched_on`).
struct Switching {
    i: usize,
    points: usize,
    carried: Result<(f64, f64), Raised>,
    switched: Vec<bool>,
}

/// Whether anything enters the `k`th region of `w`, at any time.
fn switched_on(w: &[Vec<f64>], k: usize) -> bool {
    w[k].iter().any(|&v| v != 0.0)
}

/// The wave of `ats`' `i`th state, an activity's period, into `regions`,
/// broadcast to its times as measure.py's `_by_region` broadcast it
/// (`by_region`): of a period held, of what it holds; of one derived,
/// derived now.
fn wave<'s>(ats: &Ats<'s>, i: usize, regions: &[i64]) -> Result<Wave<'s>, Raised> {
    match ats.states[i] {
        State::Held(at) => {
            let times = at.times.as_ref().map_or(0, Vec::len);
            let amperes_of = |r: i64| ats.amperes[i].get(&r).copied();
            Ok(Wave {
                times: std::borrow::Cow::Borrowed(at.times.as_deref().unwrap_or(&[])),
                w: by_region(regions, times, |_, r| amperes_of(r).map(<[f64]>::to_vec))?,
                gross: by_region(regions, times, |_, r| at.gross.get(&r).cloned())?,
                left_out: (regions.iter())
                    .map(|r| at.left_out.get(r).cloned())
                    .collect(),
            })
        }
        State::Derived(at) => {
            let rows = at.regions(regions)?;
            let times = at.points();
            Ok(Wave {
                times: std::borrow::Cow::Owned(at.times()?),
                w: by_region(regions, times, |k, _| rows.amperes[k].clone())?,
                gross: by_region(regions, times, |k, _| rows.gross[k].clone())?,
                left_out: rows.left_out,
            })
        }
    }
}

/// What enters each of `regions`, a row each, at each of `times` times,
/// of `value` of each region and its index, none where a region has none
/// (measure.py's `_by_region`).
fn by_region(
    regions: &[i64],
    times: usize,
    value: impl Fn(usize, i64) -> Option<Vec<f64>>,
) -> Result<Vec<Vec<f64>>, Raised> {
    // Each broadcast to the period's times, as NumPy's `broadcast_to` did:
    // one value to each time, its ValueError of another length.
    (regions.iter().enumerate())
        .map(|(k, &r)| match value(k, r) {
            None => Ok(vec![0.0; times]),
            Some(v) if v.len() == times => Ok(v),
            Some(v) if v.len() == 1 => Ok(vec![v[0]; times]),
            Some(v) => Err(Raised::Value(format!(
                "operands could not be broadcast together with remapped shapes \
                 [original->remapped]: ({},)  and requested shape ({times},)",
                v.len()
            ))),
        })
        .collect()
}

/// The temperature of the column of `tech`'s electromigration limits that
/// holds at a junction of `temperature_c`, in °C (tech.py's
/// `limit_column`'s), of the rules that the measuring holds: the rules'
/// error where none does.
pub fn limits_c(tech: &Tech, temperature_c: f64) -> Result<f64, Refused> {
    use pdk_rust_proto::ledare::electromigration::Answer;
    let column = tech.limit_column(temperature_c)?;
    let temperature = match &tech.pdk().signoff.electromigration.answer {
        Some(Answer::Limits(limits)) => (limits.columns.get(column))
            .and_then(|c| c.temperature.as_option())
            .cloned()
            .unwrap_or_default(),
        _ => Default::default(),
    };
    // `Tech` read every column's temperature in °C as it was made.
    quantity::value_in(&temperature, "degC").map_err(|e| Raised::Value(e.to_string()).into())
}

/// figures.py's `period_carried` of `w`, a row of each region's currents
/// at each of `times`, as its wrapper refused what the crate doesn't take.
fn carried_over(times: &[f64], w: &[Vec<f64>]) -> Result<(f64, f64), Raised> {
    if w.is_empty() {
        return Ok((0.0, 0.0));
    }
    if times.is_empty() || w.iter().any(|row| row.len() != times.len()) {
        return Err(Raised::Value(format!(
            "currents of {} times at {} times",
            w[0].len(),
            times.len()
        )));
    }
    let values: Vec<f64> = w.iter().flatten().copied().collect();
    Ok(period_carried(times, matrix(&values, w.len(), times.len())))
}

/// A matrix of `rows` of `columns`, of `values`, row after row.
pub fn matrix(values: &[f64], rows: usize, columns: usize) -> Matrix<'_> {
    Matrix {
        values,
        rows,
        columns,
    }
}

/// What turns the currents through a net's cross-sections and cuts into
/// what they are held to their limits by (measure.py's `Units`): mA per um
/// of a cross-section's length, and mA per cut.
pub struct Units {
    pub per_section: Vec<f64>,
    pub per_cut: Vec<f64>,
}

impl Units {
    pub fn of(network: &Network) -> Units {
        Units {
            per_section: (network.sections.iter())
                .map(|s| 1e6 / s.length())
                .collect(),
            per_cut: (network.cuts.iter())
                .map(|c| 1e3 / (c.shapes.len() as f64).max(1.0))
                .collect(),
        }
    }

    /// `currents`, a row each, each in its row's unit of `per`, `then`
    /// applied, row after row.
    pub fn scaled(
        &self,
        currents: &[Vec<f64>],
        per: &[f64],
        then: impl Fn(f64) -> f64,
    ) -> Vec<f64> {
        (currents.iter().zip(per))
            .flat_map(|(row, unit)| row.iter().map(move |v| v * unit))
            .map(then)
            .collect()
    }
}

/// One net's measuring, its worst kept: what it carries, and what is kept
/// of its rows; None where it carries less than `FLOOR` or has no edge.
/// Its problems are added to `problems`.
fn measure_net(
    network: &Network,
    reading: &mut Reading<'_>,
    ats: &Ats<'_>,
    problems: &mut Vec<String>,
) -> Result<Option<(f64, Worst)>, Refused> {
    let (states, dc) = (ats.states, ats.dc);
    let feeds = Feeds::of(network);
    let regions = &feeds.regions;
    let amperes_of = |i: usize, r: i64| ats.amperes[i].get(&r).copied();
    let into = product(&feeds, dc, |i, r| rested(amperes_of(i, r)));
    let sizes = product(&feeds, dc, |i, r| rested(states[i].gross(r)));
    // Each activity's period's wave into the net's regions, in turn, kept
    // of it what it carries and which regions it enters, and dropped, so
    // that no more than one period's wave is held; what reading a wave
    // refuses stops it before what it carries is judged.
    let mut waves: Vec<Switching> = Vec::with_capacity(ats.switching.len());
    for &i in ats.switching {
        let wave = wave(ats, i, regions)?;
        waves.push(Switching {
            i,
            points: wave.times.len(),
            carried: carried_over(&wave.times, &wave.w),
            switched: (0..regions.len())
                .map(|k| switched_on(&wave.w, k))
                .collect(),
        });
    }
    // What the net carries: the larger of what its regions let in and
    // what they draw, at a DC state, and that averaged over an activity's
    // period, with its most at any time.
    let mut carried: Vec<(f64, f64)> = (0..dc.len())
        .map(|j| {
            let column: Vec<f64> = into.iter().map(|row| row[j]).collect();
            let positive: Vec<f64> = column.iter().copied().filter(|&v| v > 0.0).collect();
            let negative: Vec<f64> = column.iter().filter(|&&v| v < 0.0).map(|v| -v).collect();
            let steady = python_max(sum(&positive), sum(&negative));
            (steady, steady)
        })
        .collect();
    for found in &waves {
        carried.push(found.carried.clone()?);
    }
    let amperes = python_max_of(carried.iter().map(|c| c.0), 0.0);
    let most = python_max_of(carried.iter().map(|c| c.1), 0.0);
    if network.a.is_empty() || most < FLOOR {
        return Ok(None);
    }
    let mut section_limits = Vec::with_capacity(network.sections.len() * FIGURES);
    for s in &network.sections {
        section_limits.extend(reading.limit(&s.layer, "")?);
    }
    let mut cut_limits = Vec::with_capacity(network.cuts.len() * FIGURES);
    for c in &network.cuts {
        cut_limits.extend(reading.limit(&c.layer, &c.below)?);
    }
    let mut worst = Worst {
        section: Store::of(network.sections.len())?,
        cut: Store::of(network.cuts.len())?,
        by: Vec::new(),
    };
    let net = Net {
        network,
        units: Units::of(network),
        section_limits,
        cut_limits,
    };
    for component in components(network) {
        let mut member = vec![false; network.nodes];
        for &n in &component {
            member[n] = true;
        }
        let on: Vec<bool> = feeds.nodes.iter().map(|&n| member[n as usize]).collect();
        let ons = || (0..feeds.nodes.len()).filter(|&n| on[n]);
        let dc_here: Vec<usize> = (0..dc.len())
            .filter(|&j| ons().any(|n| into[n][j] != 0.0))
            .collect();
        let here: Vec<usize> = (0..regions.len())
            .filter(|&k| ons().any(|n| feeds.shares[n][k] != 0.0))
            .collect();
        let share: HashMap<usize, f64> = (here.iter())
            .map(|&k| {
                let shares: Vec<f64> = ons().map(|n| feeds.shares[n][k]).collect();
                (k, sum(&shares))
            })
            .collect();
        let active: Vec<&Switching> = (waves.iter())
            .filter(|found| here.iter().any(|&k| found.switched[k]))
            .collect();
        if dc_here.is_empty() && active.is_empty() {
            continue;
        }
        let mut leaving = exits(network, &member)?;
        if leaving.is_empty() {
            let piece = Piece {
                feeds: &feeds,
                on: &on,
                here: &here,
                share: &share,
            };
            let at_states = DcState {
                into: &into,
                sizes: &sizes,
                dc_here: &dc_here,
            };
            problems.extend(no_pin(network, &piece, ats, &at_states, &active)?);
            let switched: Vec<usize> = (here.iter().copied())
                .filter(|&k| active.iter().any(|found| found.switched[k]))
                .collect();
            let first = ons().find(|&n| {
                dc_here.iter().any(|&j| into[n][j] != 0.0)
                    || switched.iter().any(|&k| feeds.shares[n][k] != 0.0)
            });
            let Some(first) = first else {
                let words = "index 0 is out of bounds for axis 0 with size 0";
                return Err(Raised::Index(words.to_string()).into());
            };
            leaving = vec![Exit {
                nodes: vec![feeds.nodes[first]],
                name: "no pin, so what enters it leaves through its other terminals".to_string(),
            }];
        }
        for (resistances, named) in RESISTANCES {
            let conductances = conductances(network, reading.tech, resistances, None)?;
            for exit in &leaving {
                let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
                let solved = Solved::of(network, &component, &member, &grounded, &conductances)?;
                let by = |i: usize, figure: usize| (i, named, exit.name.clone(), figure);
                if !dc_here.is_empty() {
                    let entering: Vec<Vec<f64>> = (into.iter())
                        .map(|row| dc_here.iter().map(|&j| row[j]).collect())
                        .collect();
                    let (cuts, sections, kept, _) = solved.currents(&feeds.nodes, &entering)?;
                    let first = worst.by.len() as i64;
                    worst.by.extend(kept.iter().map(|&k| by(dc[dc_here[k]], 0)));
                    net.record_states(&mut worst, &sections, &cuts, kept.len(), first)?;
                }
                if !active.is_empty() {
                    let entering: Vec<Vec<f64>> = (feeds.shares.iter())
                        .map(|row| here.iter().map(|&k| row[k]).collect())
                        .collect();
                    let (cuts, sections, _, inverse) = solved.currents(&feeds.nodes, &entering)?;
                    let spread = |m: &[Vec<f64>]| -> Vec<Vec<f64>> {
                        (m.iter())
                            .map(|row| inverse.iter().map(|&c| row[c]).collect())
                            .collect()
                    };
                    let units = &net.units;
                    let mut response = units.scaled(&spread(&sections), &units.per_section, |v| v);
                    response.extend(units.scaled(&spread(&cuts), &units.per_cut, |v| v));
                    let within: Vec<i64> = here.iter().map(|&k| regions[k]).collect();
                    let found = figures_over(&response, &active, &within, ats)?;
                    for (period, figures) in active.iter().zip(found) {
                        let first = worst.by.len() as i64;
                        worst.by.extend((0..FIGURES).map(|f| by(period.i, f)));
                        net.record_activity(&mut worst, &figures, first)?;
                    }
                }
            }
        }
    }
    Ok(Some((amperes, worst)))
}

/// A net's network, the units of its rows' figures and their limits, a
/// row each of `FIGURES`.
struct Net<'a> {
    network: &'a Network,
    units: Units,
    section_limits: Vec<f64>,
    cut_limits: Vec<f64>,
}

impl Net<'_> {
    /// measure.py's `_record_states`: the DC states' figures, `FIGURES`'
    /// first, of the currents in amperes through each cross-section and
    /// cut, a row each and `columns` columns, against their first limits.
    fn record_states(
        &self,
        worst: &mut Worst,
        sections: &[Vec<f64>],
        cuts: &[Vec<f64>],
        columns: usize,
        first: i64,
    ) -> Result<(), Raised> {
        let first_of = |all: &[f64]| -> Vec<f64> { all.iter().step_by(FIGURES).copied().collect() };
        let units = &self.units;
        let rows = self.network.sections.len();
        let sections = units.scaled(sections, &units.per_section, f64::abs);
        let limits = first_of(&self.section_limits);
        worst.section.record(
            matrix(&sections, rows, columns),
            matrix(&limits, rows, 1),
            first,
        )?;
        let rows = self.network.cuts.len();
        let cuts = units.scaled(cuts, &units.per_cut, f64::abs);
        let limits = first_of(&self.cut_limits);
        worst.cut.record(
            matrix(&cuts, rows, columns),
            matrix(&limits, rows, 1),
            first,
        )
    }

    /// measure.py's `_record_activities`' record of one activity: its
    /// `figures`, the cross-sections' rows then the cuts', `FIGURES` each.
    fn record_activity(
        &self,
        worst: &mut Worst,
        figures: &[f64],
        first: i64,
    ) -> Result<(), Raised> {
        let rows = self.network.sections.len();
        let (sections, cuts) = figures.split_at(rows * FIGURES);
        worst.section.record(
            matrix(sections, rows, FIGURES),
            matrix(&self.section_limits, rows, FIGURES),
            first,
        )?;
        let rows = self.network.cuts.len();
        worst.cut.record(
            matrix(cuts, rows, FIGURES),
            matrix(&self.cut_limits, rows, FIGURES),
            first,
        )
    }
}

/// The figures over each of `active`'s periods of the rows of `response`,
/// a row each of a column for each of `here`, the regions that `active`'s
/// currents enter (figures.py's `over_periods`, as its wrapper refused a
/// period of no time and gave rows of none nothing): the periods held,
/// together, as `over_periods` integrates exactly equal periods once; and
/// each period derived, its wave into `here` read again (`wave`),
/// integrated and dropped in turn, so that no more than one is held, the
/// figures of one period integrated once for every state that it is
/// (`Derive::key`).
fn figures_over(
    response: &[f64],
    active: &[&Switching],
    here: &[i64],
    ats: &Ats<'_>,
) -> Result<Vec<Vec<f64>>, Raised> {
    let regions = here.len();
    if active.iter().any(|found| found.points == 0) {
        return Err(Raised::Index(
            "index -1 is out of bounds for axis 0 with size 0".to_string(),
        ));
    }
    let rows = response.len().checked_div(regions).unwrap_or(0);
    if rows == 0 {
        return Ok(vec![vec![]; active.len()]);
    }
    let response = matrix(response, rows, regions);
    let mut found: Vec<Option<Vec<f64>>> = vec![None; active.len()];
    // The periods held, together, as `over_periods` integrates each exactly
    // equal period once, whose currents the check holds anyway.
    let held: Vec<usize> = (0..active.len())
        .filter(|&k| ats.states[active[k].i].key().is_none())
        .collect();
    if !held.is_empty() {
        let waves = (held.iter())
            .map(|&k| wave(ats, active[k].i, here))
            .collect::<Result<Vec<_>, Raised>>()?;
        let flats: Vec<Vec<f64>> = (waves.iter())
            .map(|wave| wave.w.iter().flatten().copied().collect())
            .collect();
        let periods: Vec<Period<'_>> = (waves.iter().zip(&flats))
            .map(|(wave, values)| Period {
                w: matrix(values, regions, wave.times.len()),
                times: &wave.times,
            })
            .collect();
        for (&k, figures) in held.iter().zip(over_periods(response, &periods)) {
            found[k] = Some(figures);
        }
    }
    // The periods derived, one at a time, each period once of every state
    // that it is (`Derive::key`).
    let mut by_key: HashMap<usize, Vec<f64>> = HashMap::new();
    for (k, period) in active.iter().enumerate() {
        let Some(key) = ats.states[period.i].key() else {
            continue;
        };
        if let Some(figures) = by_key.get(&key) {
            found[k] = Some(figures.clone());
            continue;
        }
        let wave = wave(ats, period.i, here)?;
        let values: Vec<f64> = wave.w.iter().flatten().copied().collect();
        let mut integrated = over_periods(
            response,
            &[Period {
                w: matrix(&values, regions, wave.times.len()),
                times: &wave.times,
            }],
        );
        let figures = integrated.pop().unwrap_or_default();
        by_key.insert(key, figures.clone());
        found[k] = Some(figures);
    }
    Ok(found
        .into_iter()
        .map(|figures| figures.expect("each period's figures"))
        .collect())
}

/// A piece of a net's network, as `Feeds` reads it: which of its nodes are
/// on it, its regions, and each region's share of its current that enters
/// the piece.
struct Piece<'a> {
    feeds: &'a Feeds,
    on: &'a [bool],
    here: &'a [usize],
    share: &'a HashMap<usize, f64>,
}

/// What enters each node at each DC state, a row each, the sizes of what
/// makes it up, and the DC states that let current into a piece.
struct DcState<'a> {
    into: &'a [Vec<f64>],
    sizes: &'a [Vec<f64>],
    dc_here: &'a [usize],
}

/// The problems of a piece of `network`'s metal that no pin leads out of:
/// at each DC state and activity that lets current into it, what doesn't
/// add up to nothing (measure.py's no-exit balance).
fn no_pin(
    network: &Network,
    piece: &Piece<'_>,
    ats: &Ats<'_>,
    at_states: &DcState<'_>,
    active: &[&Switching],
) -> Result<Vec<String>, Raised> {
    let (feeds, on) = (piece.feeds, piece.on);
    let (states, dc) = (ats.states, ats.dc);
    let mut problems = Vec::new();
    let ons: Vec<usize> = (0..feeds.nodes.len()).filter(|&n| on[n]).collect();
    // What the floor left out of the piece at each DC state, which the
    // balance tolerates: `feeds.shares[on] @ rested(...)`, a row for each
    // node on it.
    let out: Vec<Vec<f64>> = (ons.iter())
        .map(|&n| {
            (at_states.dc_here.iter())
                .map(|&j| {
                    let at = &states[dc[j]];
                    (feeds.shares[n].iter().zip(&feeds.regions))
                        .fold(0.0, |s, (share, r)| s + share * rested(at.left_out(*r)))
                })
                .collect()
        })
        .collect();
    for (column, &j) in at_states.dc_here.iter().enumerate() {
        let summed = |m: &[Vec<f64>]| sum(&ons.iter().map(|&n| m[n][j]).collect::<Vec<_>>());
        let left_out = sum(&out.iter().map(|row| row[column]).collect::<Vec<_>>());
        let left = unbalanced(
            &[summed(at_states.into)],
            &[summed(at_states.sizes)],
            &[left_out],
        )?;
        if let Some(left) = left {
            problems.push(format!(
                "{}: {} uA enters a piece of {}'s metal that no pin leads out of",
                states[dc[j]].describe(),
                general(left * 1e6),
                network.net
            ));
        }
    }
    for period in active {
        let at = &states[period.i];
        let Wave {
            w, gross, left_out, ..
        } = wave(ats, period.i, &feeds.regions)?;
        let times = period.points;
        // The Python's `sum` of each region's share of its currents, from
        // the int 0, time by time.
        let weigh = |of: &dyn Fn(usize) -> Vec<f64>| -> Vec<f64> {
            let mut found = vec![0.0; times];
            for &k in piece.here {
                for (f, v) in found.iter_mut().zip(of(k)) {
                    *f += piece.share[&k] * v;
                }
            }
            found
        };
        let left = weigh(&|k| w[k].clone());
        let scale = weigh(&|k| gross[k].clone());
        // Each region's left out, one value or one at each time, broadcast
        // as NumPy's add broadcast it, its ValueError of another length.
        let mut outs = Vec::with_capacity(piece.here.len());
        for &k in piece.here {
            let v = left_out[k].clone().unwrap_or_else(|| vec![0.0]);
            outs.push(match v.len() {
                n if n == times => v,
                1 => vec![v[0]; times],
                n => {
                    return Err(Raised::Value(format!(
                        "operands could not be broadcast together with shapes ({times},) ({n},) "
                    )));
                }
            });
        }
        let at_k: HashMap<usize, &Vec<f64>> = piece.here.iter().copied().zip(&outs).collect();
        let left_out = weigh(&|k| at_k[&k].clone());
        if let Some(left) = unbalanced(&left, &scale, &left_out)? {
            problems.push(format!(
                "{}: {} uA enters a piece of {}'s metal that no pin leads out of, at its worst time",
                at.describe(),
                general(left * 1e6),
                network.net
            ));
        }
    }
    Ok(problems)
}

/// network.py's `Network.conductances`: each edge's conductance at
/// `resistances`, in siemens, the cuts first; poly's faces of `poly`, its
/// resistance per square there, where the poly checks mesh it (poly.rs),
/// as the descriptor gives none.
pub fn conductances(
    network: &Network,
    tech: &Tech,
    resistances: Resistances,
    poly: Option<f64>,
) -> Result<Vec<f64>, Refused> {
    let mut found = Vec::with_capacity(network.a.len());
    for cut in &network.cuts {
        let ohms = tech.resistance(&cut.layer, resistances, &cut.below, &cut.implant)?
            / cut.shapes.len() as f64;
        // Python's float division, which refuses a divisor of 0.
        if ohms == 0.0 {
            let words = "float division by zero".to_string();
            return Err(Raised::ZeroDivision(words).into());
        }
        found.push(1.0 / ohms);
    }
    let sheets: Vec<f64> = (network.layers.iter())
        .map(|layer| match poly {
            Some(sheet) if layer == "poly" => Ok(sheet),
            _ => tech.resistance(layer, resistances, "", ""),
        })
        .collect::<Result<_, _>>()?;
    for (layer, factor) in network.face_layer.iter().zip(&network.face_factor) {
        found.push(factor / sheets[*layer as usize]);
    }
    Ok(found)
}

/// A row of a sparse matrix, as SciPy stores it: its columns' values, in
/// their stored order.
type Row = Vec<(usize, f64)>;

/// A piece of a net's network with an exit's nodes at 0 V, at a set of
/// resistances (solving.py's `Factored`): which nodes are unknown, each
/// one's row, its factored conductance matrix, and the readout of its cuts'
/// and cross-sections' currents from its unknowns' potentials, each row as
/// SciPy's sparse matrices stored it.
pub struct Solved {
    unknown: Vec<bool>,
    index: Vec<i64>,
    factored: Option<Factored>,
    cuts: Vec<Row>,
    sections: Vec<Row>,
}

/// Cuts' and cross-sections' currents (a row each, a column for each
/// distinct column), the kept columns, and each column's distinct one.
type Currents = (Vec<Vec<f64>>, Vec<Vec<f64>>, Vec<usize>, Vec<usize>);

/// The potentials of a piece's unknown nodes (solving.py's
/// `Factored.potentials`), a column for each distinct column of what
/// enters it, one after another, `size` each; the index of each one's
/// first column, in their order (`kept`); and each column's distinct one
/// (`inverse`).
pub struct Potentials {
    pub right: Vec<f64>,
    pub size: usize,
    pub kept: Vec<usize>,
    pub inverse: Vec<usize>,
}

impl Solved {
    /// solving.py's `factor`: `component`, a piece of `network` whose nodes
    /// `member` marks, with `grounded` at 0 V, at `conductances`.
    pub fn of(
        network: &Network,
        component: &[usize],
        member: &[bool],
        grounded: &[usize],
        conductances: &[f64],
    ) -> Result<Solved, solve::Error> {
        let mut unknown = member.to_vec();
        for &n in grounded {
            unknown[n] = false;
        }
        let mut index = vec![-1i64; network.nodes];
        let mut size = 0;
        for (n, &u) in unknown.iter().enumerate() {
            if u {
                index[n] = size;
                size += 1;
            }
        }
        // Each edge's current, from a to b, for a volt at each unknown
        // node: a row each, of the edges that start on the piece, its
        // columns sorted and their duplicates summed, as SciPy's CSR of
        // the Python's triplets.
        let each = |e: usize| -> Row {
            let (a, b) = (network.a[e] as usize, network.b[e] as usize);
            if !member[a] {
                return Vec::new();
            }
            let g = conductances[e];
            let mut row: Row = Vec::with_capacity(2);
            if index[a] >= 0 {
                row.push((index[a] as usize, g));
            }
            if index[b] >= 0 {
                row.push((index[b] as usize, -g));
            }
            canonical(row)
        };
        let cuts: Vec<Row> = (0..network.cuts.len()).map(each).collect();
        let faces: Vec<Row> = (network.cuts.len()..network.a.len()).map(each).collect();
        let sections = crossing_product(network, &faces);
        let factored = if size == 0 {
            None
        } else {
            let a: &[i64] = &network.a;
            solve::factor(
                network.nodes,
                a,
                &network.b,
                component,
                grounded,
                conductances,
            )?
        };
        Ok(Solved {
            unknown,
            index,
            factored,
            cuts,
            sections,
        })
    }

    /// solving.py's `Factored.currents`: the current through each cut,
    /// from below, and each cross-section, across its line, in amperes, a
    /// row each, for each distinct column of `entering` into `nodes`, a row
    /// each: distinct by what enters the unknown nodes, by their bits; the
    /// kept columns, and each column's distinct one.
    fn currents(&self, nodes: &[i64], entering: &[Vec<f64>]) -> Result<Currents, solve::Error> {
        let found = self.potentials(nodes, entering)?;
        let (cuts, sections) = self.read(&found);
        Ok((cuts, sections, found.kept, found.inverse))
    }

    /// solving.py's `Factored.potentials`: the potential of each unknown
    /// node for each distinct column of `entering` into `nodes`, a row
    /// each: distinct by what enters the unknown nodes, by their bits.
    pub fn potentials(
        &self,
        nodes: &[i64],
        entering: &[Vec<f64>],
    ) -> Result<Potentials, solve::Error> {
        let columns = entering.first().map_or(0, Vec::len);
        let held: Vec<usize> = (0..nodes.len())
            .filter(|&n| self.unknown[nodes[n] as usize])
            .collect();
        let mut first: HashMap<Vec<u64>, usize> = HashMap::new();
        let mut kept = Vec::new();
        let mut inverse = Vec::with_capacity(columns);
        let keys = (0..columns)
            .map(|c| -> Vec<u64> { held.iter().map(|&n| entering[n][c].to_bits()).collect() });
        for (c, key) in keys.enumerate() {
            let at = *first.entry(key).or_insert_with(|| {
                kept.push(c);
                kept.len() - 1
            });
            inverse.push(at);
        }
        let size = self.factored.as_ref().map_or(0, Factored::n);
        // The potentials, a column for each kept column, one after another.
        let mut right = vec![0.0; size * kept.len()];
        for (column, &c) in kept.iter().enumerate() {
            for &n in &held {
                right[column * size + self.index[nodes[n] as usize] as usize] = entering[n][c];
            }
        }
        if let Some(factored) = &self.factored {
            factored.solve(&mut right, kept.len())?;
        }
        Ok(Potentials {
            right,
            size,
            kept,
            inverse,
        })
    }

    /// The current through each cut, from below, and each cross-section,
    /// across its line, in amperes, a row each, of `found`'s potentials, a
    /// column each, as solving.py's `readout @ found` gave them: SciPy's
    /// product of a CSR matrix and a matrix, each row from 0, each of its
    /// stored entries' products added in their order.
    pub fn read(&self, found: &Potentials) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        let read = |rows: &[Row]| -> Vec<Vec<f64>> {
            (rows.iter())
                .map(|row| {
                    (0..found.kept.len())
                        .map(|c| {
                            let at = |j: usize| found.right[c * found.size + j];
                            row.iter().fold(0.0, |s, &(j, a)| s + a * at(j))
                        })
                        .collect()
                })
                .collect()
        };
        (read(&self.cuts), read(&self.sections))
    }

    /// The potential of the network's `node` in `found`'s `column`: its
    /// solved one where it is unknown, else 0 V, as poly.py placed them.
    pub fn potential(&self, found: &Potentials, node: usize, column: usize) -> f64 {
        if self.unknown[node] {
            found.right[column * found.size + self.index[node] as usize]
        } else {
            0.0
        }
    }
}

/// A row of SciPy's CSR made from triplets, of each column's value
/// summed (`canonical`), for the poly checks' rows of their own (poly.rs).
pub fn csr_row(row: Vec<(usize, f64)>) -> Vec<(usize, f64)> {
    canonical(row)
}

/// A row of SciPy's CSR made from triplets: its columns sorted and the
/// values of each column summed, in their given order.
fn canonical(mut row: Row) -> Row {
    row.sort_by_key(|&(j, _)| j);
    let mut found: Row = Vec::with_capacity(row.len());
    for (j, v) in row {
        match found.last_mut() {
            Some((last, sum)) if *last == j => *sum += v,
            _ => found.push((j, v)),
        }
    }
    found
}

/// Each cross-section's row of `network.crossing @ each[cuts:]`, `faces`
/// the rows of `each`'s faces, as SciPy's `csr_matmat` gives them: each
/// face of the cross-section, by column, its count of entries summed, times
/// the face's row, summed by column in the order first met; a column whose
/// sum is nought left out, and the rest stored from the last met to the
/// first.
fn crossing_product(network: &Network, faces: &[Row]) -> Vec<Row> {
    // The crossing's rows: each cross-section's faces, sorted, each the
    // number of its entries, summed.
    let mut crossing: Vec<Row> = vec![Vec::new(); network.sections.len()];
    for (k, (&row, &column)) in network.rows.iter().zip(&network.columns).enumerate() {
        crossing[row as usize].push((column as usize, f64::from(network.sign(k))));
    }
    (crossing.into_iter())
        .map(|row| {
            let mut sums: HashMap<usize, f64> = HashMap::new();
            let mut met: Vec<usize> = Vec::new();
            for (face, count) in canonical(row) {
                for &(j, value) in &faces[face] {
                    let sum = sums.entry(j).or_insert_with(|| {
                        met.push(j);
                        0.0
                    });
                    *sum += count * value;
                }
            }
            (met.into_iter().rev())
                .filter_map(|j| {
                    let sum = sums[&j];
                    (sum != 0.0).then_some((j, sum))
                })
                .collect()
        })
        .collect()
}

/// worst.py's `layers`: each layer's worst cross-section or cut, and every
/// wire or cut over its limit, judged as `_first_worst` judges them and
/// named as `_first_named` names them, the wires listed from the worst
/// down, each next the first of those tied with the worst left.
fn layers(
    network: &Network,
    worst: &Worst,
    drawn: &Drawn<'_>,
    states: &[State<'_>],
) -> Result<Vec<LayerCurrent>, Raised> {
    let report = Report {
        network,
        worst,
        drawn,
        states,
    };
    let s = &worst.section;
    let zero = s.names.zero();
    let mut found = Vec::new();
    let sections = network.sections.iter().map(|s| s.layer.as_str());
    for (layer, ks) in by_layer(sections, &s.key) {
        let k = first_worst(&ks, &s.key, &s.limit);
        let named = first_named(&ks, k, &s.key, &s.value, &s.limit, zero);
        let mut measured = LayerCurrent {
            layer,
            ..Default::default()
        };
        measured.worst = report.section(named, k, zero).into();
        let over: Vec<usize> = ks
            .iter()
            .copied()
            .filter(|&k| s.limit[k] > 0.0 && s.key[k] > 1.0)
            .collect();
        // Each wire's named place and what was judged at it, in the order
        // first named, a place named again judged anew.
        let mut worsts: Vec<(usize, usize)> = Vec::new();
        let mut place: HashMap<usize, usize> = HashMap::new();
        for wire in wires(network, &over, drawn)? {
            let judged = first_worst(&wire, &s.key, &s.limit);
            let named = first_named(&wire, judged, &s.key, &s.value, &s.limit, zero);
            match place.get(&named) {
                Some(&at) => worsts[at].1 = judged,
                None => {
                    place.insert(named, worsts.len());
                    worsts.push((named, judged));
                }
            }
        }
        let mut keyed = vec![f64::NEG_INFINITY; s.key.len()];
        for &(named, judged) in &worsts {
            keyed[named] = s.key[judged];
        }
        let places: Vec<usize> = worsts.iter().map(|(n, _)| *n).collect();
        for n in ordered(&places, &keyed, 0.0) {
            let judged = worsts[place[&n]].1;
            measured.over.push(report.section(n, judged, zero));
        }
        found.push(measured);
    }
    let c = &worst.cut;
    let zero = c.names.zero();
    let cuts = network.cuts.iter().map(|c| c.layer.as_str());
    for (layer, ks) in by_layer(cuts, &c.key) {
        let k = first_worst(&ks, &c.key, &c.limit);
        let named = first_named(&ks, k, &c.key, &c.value, &c.limit, zero);
        let mut measured = LayerCurrent {
            layer,
            ..Default::default()
        };
        measured.worst = report.cut(named, k, zero).into();
        let over: Vec<usize> = ks
            .iter()
            .copied()
            .filter(|&k| c.limit[k] > 0.0 && c.key[k] > 1.0)
            .collect();
        for k in ordered(&over, &c.key, 0.0) {
            measured.over.push(report.cut(k, k, zero));
        }
        found.push(measured);
    }
    // The Python's dict of layers: a cut layer named as a wire layer
    // replaces it in its place.
    let mut merged: Vec<LayerCurrent> = Vec::new();
    for layer in found {
        match merged.iter_mut().find(|l| l.layer == layer.layer) {
            Some(existing) => *existing = layer,
            None => merged.push(layer),
        }
    }
    Ok(merged)
}

/// The rows of each layer that a figure was kept of, a key of 0 or more,
/// by layer in the order first met, each layer's in their order.
fn by_layer<'a>(layers: impl Iterator<Item = &'a str>, key: &[f64]) -> Vec<(String, Vec<usize>)> {
    let mut found: Vec<(String, Vec<usize>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (k, layer) in layers.enumerate() {
        if key[k] >= 0.0 {
            let i = *at.entry(layer).or_insert_with(|| {
                found.push((layer.to_string(), Vec::new()));
                found.len() - 1
            });
            found[i].1.push(k);
        }
    }
    found
}

/// worst.py's `_first_worst`: the first place within rounding of the
/// largest figure, keeping an over-limit place where the largest exceeds
/// its limit. Each of `ks` has a key of 0 or more, so the largest is one of
/// those it keeps.
fn first_worst(ks: &[usize], key: &[f64], limit: &[f64]) -> usize {
    // Python's `max` by key: the first of the largest.
    let mut largest = ks[0];
    for &k in &ks[1..] {
        if key[k] > key[largest] {
            largest = k;
        }
    }
    let exceeds = limit[largest] > 0.0 && key[largest] > 1.0;
    (ks.iter().copied())
        .filter(|&k| {
            key[k] * (1.0 + worst::ROUNDING) >= key[largest]
                && (!exceeds || (limit[k] > 0.0 && key[k] > 1.0))
        })
        .min()
        .unwrap_or(largest)
}

/// ties.py's `tied`: within `TIES` of the larger, or both within `zero`
/// of nought; a figure that isn't finite ties only with itself.
pub fn tied(a: f64, b: f64, zero: f64) -> bool {
    if !(a.is_finite() && b.is_finite()) {
        return a == b;
    }
    (a - b).abs() <= worst::TIES * python_max(a.abs(), b.abs())
        || (a.abs() <= zero && b.abs() <= zero)
}

/// worst.py's `_first_named`: the first of `ks` of the judged verdict, tied
/// with it by its figure against its limit, or both within `zero` of
/// nought by their values. `judged` is one of them.
fn first_named(
    ks: &[usize],
    judged: usize,
    key: &[f64],
    value: &[f64],
    limit: &[f64],
    zero: f64,
) -> usize {
    let over = limit[judged] > 0.0 && key[judged] > 1.0;
    (ks.iter().copied())
        .filter(|&k| {
            ((limit[k] > 0.0 && key[k] > 1.0) == over)
                && (tied(key[k], key[judged], 0.0)
                    || (value[k].abs() <= zero && value[judged].abs() <= zero))
        })
        .min()
        .unwrap_or(judged)
}

/// ties.py's `ordered`: `ks` from the largest `value` down, each next the
/// first by position of those tied with the largest left. Every value
/// that it orders is no NaN, which ties.py orders as its sort did: here
/// one over a limit, more than 1, and of the poly checks a run's ratio,
/// whose caller sorts a NaN as Python sorted it.
pub fn ordered(ks: &[usize], value: &[f64], zero: f64) -> Vec<usize> {
    let mut order: Vec<usize> = ks.to_vec();
    order.sort_unstable();
    order.sort_by(|&a, &b| {
        (value[b].partial_cmp(&value[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut taken = HashSet::new();
    let mut eligible = std::collections::BinaryHeap::new();
    let mut found = Vec::with_capacity(order.len());
    let (mut added, mut top) = (0, 0);
    while found.len() < order.len() {
        while taken.contains(&order[top]) {
            top += 1;
        }
        let most = value[order[top]];
        while added < order.len() && tied(value[order[added]], most, zero) {
            eligible.push(std::cmp::Reverse(order[added]));
            added += 1;
        }
        let Some(std::cmp::Reverse(k)) = eligible.pop() else {
            break;
        };
        taken.insert(k);
        found.push(k);
    }
    found
}

/// worst.py's `wires`: the cross-sections `ks` of a layer by wire, a
/// straight run of metal: the cross-sections on one axis whose spans
/// overlap with unbroken metal between them over their overlap.
pub fn wires(
    network: &Network,
    ks: &[usize],
    drawn: &Drawn<'_>,
) -> Result<Vec<Vec<usize>>, Raised> {
    let mut sets = Sets::default();
    for _ in ks {
        sets.add();
    }
    let sections: Vec<&Section> = ks.iter().map(|&k| &network.sections[k]).collect();
    if let Some(first) = sections.first() {
        let rects = drawn.rects(&first.layer);
        let mut index = Index::default();
        for (k, rect) in rects.iter().enumerate() {
            index.add(k, rect).map_err(|err| {
                map_index_error(
                    || {
                        format!(
                            "net {}, layer {} ({} shapes, wire grouping index)",
                            network.net,
                            first.layer,
                            rects.len(),
                        )
                    },
                    err,
                )
            })?;
        }
        for axis in [Axis::X, Axis::Y] {
            let mut on: Vec<(usize, f64, f64, f64)> = (0..sections.len())
                .filter_map(|i| match sections[i].span {
                    Span::Axis {
                        axis: a,
                        at,
                        low,
                        high,
                    } if a == axis => Some((i, at, low, high)),
                    _ => None,
                })
                .collect();
            on.sort_by(|a, b| {
                (a.1, a.2)
                    .partial_cmp(&(b.1, b.2))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            // The last cross-section of each run yet, by its place in `ks`.
            let mut runs: Vec<(usize, f64, f64, f64)> = Vec::new();
            for (i, at, low_i, high_i) in on {
                let mut joined = Vec::new();
                for &(j, last_at, last_low, last_high) in &runs {
                    let (low, high) = (low_i.max(last_low), high_i.min(last_high));
                    let strip = Strip {
                        axis,
                        first: last_at,
                        last: at,
                        low,
                        high,
                    };
                    if high > low && covered(rects, &index, &strip) {
                        sets.union(i, j);
                        joined.push(j);
                    }
                }
                runs.retain(|&(j, _, _, _)| !joined.contains(&j));
                runs.push((i, at, low_i, high_i));
            }
        }
        // Intersecting or endpoint-sharing diagonal cross-sections cross the
        // same stepped corner neck and belong to one wire.
        let diagonals: Vec<DiagSeg> = (0..sections.len())
            .filter_map(|i| match sections[i].span {
                Span::Diagonal { x0, y0, x1, y1 } => {
                    let ((x0, y0), (x1, y1)) = if (x0, y0) <= (x1, y1) {
                        ((x0, y0), (x1, y1))
                    } else {
                        ((x1, y1), (x0, y0))
                    };
                    Some(DiagSeg {
                        idx: i,
                        x0,
                        y0,
                        x1,
                        y1,
                    })
                }
                Span::Axis { .. } => None,
            })
            .collect();
        group_diagonals(diagonals, &mut sets)?;
    }
    let mut order: Vec<usize> = Vec::new();
    let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &k) in ks.iter().enumerate() {
        let root = sets.find(i);
        (found.entry(root))
            .or_insert_with(|| {
                order.push(root);
                Vec::new()
            })
            .push(k);
    }
    Ok((order.into_iter())
        .map(|r| found.remove(&r).unwrap_or_default())
        .collect())
}

/// The rectangle between two cross-sections of a run: from line `first` to
/// line `last` of `axis`, from `low` to `high` along them.
struct Strip {
    axis: Axis,
    first: f64,
    last: f64,
    low: f64,
    high: f64,
}

/// worst.py's `_covered`: whether `rects` cover `strip`.
fn covered(rects: &[Rect], index: &Index, strip: &Strip) -> bool {
    let (x0, x1, y0, y1) = match strip.axis {
        Axis::X => (strip.first, strip.last, strip.low, strip.high),
        Axis::Y => (strip.low, strip.high, strip.first, strip.last),
    };
    let near = index.near(&Rect {
        x0: x0.floor() as i64,
        y0: y0.floor() as i64,
        x1: x1.ceil() as i64 + 1,
        y1: y1.ceil() as i64 + 1,
    });
    let clipped: Vec<(f64, f64, f64, f64)> = (near.into_iter())
        .map(|k| rects[k])
        .filter(|r| {
            (r.x0 as f64) < x1 && x0 < r.x1 as f64 && (r.y0 as f64) < y1 && y0 < r.y1 as f64
        })
        .map(|r| {
            (
                (r.x0 as f64).max(x0),
                (r.y0 as f64).max(y0),
                (r.x1 as f64).min(x1),
                (r.y1 as f64).min(y1),
            )
        })
        .collect();
    let sorted = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v.dedup();
        v
    };
    let xs = sorted(
        [x0, x1]
            .into_iter()
            .chain(clipped.iter().flat_map(|c| [c.0, c.2]))
            .collect(),
    );
    let ys = sorted(
        [y0, y1]
            .into_iter()
            .chain(clipped.iter().flat_map(|c| [c.1, c.3]))
            .collect(),
    );
    for xp in xs.windows(2) {
        for yp in ys.windows(2) {
            let (x, y) = ((xp[0] + xp[1]) / 2.0, (yp[0] + yp[1]) / 2.0);
            if !clipped
                .iter()
                .any(|c| c.0 <= x && x <= c.2 && c.1 <= y && y <= c.3)
            {
                return false;
            }
        }
    }
    true
}

/// A net's places, as its report names them.
struct Report<'a> {
    network: &'a Network,
    worst: &'a Worst,
    drawn: &'a Drawn<'a>,
    states: &'a [State<'a>],
}

impl Report<'_> {
    /// The state or activity, the set of resistances, the exit and the
    /// figure of `by`.
    fn named_by(&self, by: i64) -> (&State<'_>, &'static str, &str, &'static str) {
        let (at, resistances, exit, figure) = &self.worst.by[by as usize];
        (
            &self.states[*at],
            resistances,
            exit.as_str(),
            FIGURE_NAMES[*figure],
        )
    }

    /// worst.py's `_section`: cross-section `k` named, by its own figures,
    /// with what was judged at cross-section `judged`.
    fn section(&self, k: usize, judged: usize, zero: f64) -> WireCurrent {
        let store = &self.worst.section;
        let section = &self.network.sections[k];
        let (value, limit, by) = naming(store, k, zero);
        let (at, resistances, exit, figure) = self.named_by(by);
        let (x, y) = section.middle();
        let (instance, instance_net) = self.drawn.holder(section);
        let mut wire = WireCurrent {
            value_ma: value,
            limit_ma: limit,
            ratio: ratio(value, limit),
            figure: figure.to_string(),
            width_um: section.length() / 1000.0,
            x_um: x / 1000.0,
            y_um: y / 1000.0,
            state: at.state().to_string(),
            condition: at.condition().to_string(),
            resistances: resistances.to_string(),
            exit: exit.to_string(),
            shapes: self
                .drawn
                .crossed(section)
                .iter()
                .map(|r| r.to_string())
                .collect(),
            instance,
            instance_net,
            ..Default::default()
        };
        judge(&mut wire, store.value[judged], store.limit[judged]);
        wire
    }

    /// worst.py's `_cut`: cut `k` named, by its own figures, with what was
    /// judged at cut `judged`.
    fn cut(&self, k: usize, judged: usize, zero: f64) -> WireCurrent {
        let store = &self.worst.cut;
        let cut = &self.network.cuts[k];
        let (value, limit, by) = naming(store, k, zero);
        let (at, resistances, exit, figure) = self.named_by(by);
        let (instance, instance_net) = self.drawn.cut_holder(cut.shapes.as_slice());
        let mut wire = WireCurrent {
            value_ma: value,
            limit_ma: limit,
            ratio: ratio(value, limit),
            figure: figure.to_string(),
            cuts: cut.shapes.len() as i32,
            below: cut.below.clone(),
            x_um: cut.x_nm / 1000.0,
            y_um: cut.y_nm / 1000.0,
            state: at.state().to_string(),
            condition: at.condition().to_string(),
            resistances: resistances.to_string(),
            exit: exit.to_string(),
            instance,
            instance_net,
            ..Default::default()
        };
        judge(&mut wire, store.value[judged], store.limit[judged]);
        wire
    }
}

impl Drawn<'_> {
    /// The instance that draws every one of a cut's shapes, by their
    /// indices among the cell's (network.py's `_holder`).
    fn cut_holder(&self, shapes: &[usize]) -> (String, String) {
        let found: HashSet<&(String, String)> = shapes.iter().map(|&k| self.owner(k)).collect();
        only(found)
    }
}

/// `value` against `limit`, 0 where the limit is (worst.py's `value /
/// limit if limit else 0.0`: a NaN limit is no 0).
fn ratio(value: f64, limit: f64) -> f64 {
    if limit != 0.0 { value / limit } else { 0.0 }
}

/// worst.py's `_naming`: the figures that name place `k`, its value, its
/// limit and which of `Worst.by` put it there, of its judged verdict; the
/// judged where none does, or where a figure isn't finite.
fn naming(store: &Store, k: usize, zero: f64) -> (f64, f64, i64) {
    let judged = (store.value[k], store.limit[k], store.by[k]);
    let over = worst::over(store.key[k], store.limit[k]);
    match store.names.named(k, zero, over) {
        Some(Named {
            key,
            value,
            limit,
            by,
        }) if key.is_finite() && store.key[k].is_finite() => (value, limit, by),
        _ => judged,
    }
}

/// worst.py's `_judged`: gives `wire` the judged figures, `value` against
/// `limit`, where its own aren't them, as Python's `!=` of tuples finds:
/// a NaN is never its own.
fn judge(wire: &mut WireCurrent, value: f64, limit: f64) {
    let ratio = ratio(value, limit);
    if !(wire.value_ma == value && wire.limit_ma == limit && wire.ratio == ratio) {
        wire.judged_value_ma = Some(value);
        wire.judged_limit_ma = Some(limit);
        wire.judged_ratio = Some(ratio);
    }
}

#[cfg(test)]
#[path = "measuring_tests.rs"]
mod tests;
