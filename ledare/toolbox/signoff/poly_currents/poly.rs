// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The current in a cell's poly at its block's DC states, which the poly
//! checks hold (poly.py's `measure_poly_entering`), found by the crate
//! (proposals/done/layout_in_rust.md, step 16g): each net's network built with
//! its poly meshed as metal is, at poly's resistance per square
//! (`Sheets`), joined to its metal by its contacts, a device's current
//! entering it where the cell's faces say; split over it at every set of
//! resistances and every exit, as the electromigration check splits a
//! net's current (measuring.rs, whose parts it shares); and each straight
//! run of poly, its cross-sections on one axis with unbroken poly between
//! them (measuring.rs's `wires`), that carries 1 pA or more at a state
//! (`FLOOR`): at its worst cross-section, the most current per um of its
//! width, with its narrowest width, and its worst DC drop between its ends,
//! the spread along it of the potentials on either side of its
//! cross-sections, each the mean of the solved potentials of the cells on
//! that side (`Run`).
//!
//! A crate apart from the electromigration check's, whose program doesn't
//! contain it, so that an edit of it reruns the poly checks alone. Its
//! arithmetic is the Python's, in its order, as measuring.rs's is: a sum
//! NumPy's, a product of sparse rows SciPy's; what the Python raised it
//! raises, at its point, with its words (`Refused`). What enters each node
//! is summed exactly and rounded once (`exactly`), where NumPy's product was
//! OpenBLAS's, whose order and use of FMA its kernel for the processor
//! picks, which no fixed order reproduces: the same where one region feeds
//! a node, as on every block, and within Decided 8's tolerance of base's
//! where several do, as overlapping faces may (decisions/signoff.md,
//! "The tolerance that a port starts from"); so that whether a net, a piece
//! of it or a run carries 1 pA at a state follows the exact sums, which no
//! processor's rounding moves, a sum that cancels to the floor falling on
//! the side that its exact value does.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::Rect as ProtoRect;
#[cfg(test)]
use em_network::measuring::Potentials;
use em_network::measuring::{
    self, Drawn, Entering, FLOOR, Feeds, RESISTANCES, Refused, SolveOptions, Solved, Store, Units,
    matrix, product, rested, tied, unbalanced, wires,
};
use em_network::worst::{BatchRecorder, Names, over};
use em_network::{
    Cell, Exit, LayerSections, MeshSize, Network, NetworkBudgets, Raised, Rules, Stopped,
    each_network_with_budgets,
};
pub use em_network::{MESH_ASPECT, MESH_SIZE};
use geometry::Transform;
use placement_transform_rust_proto::ledare::PlacementTransform;
use signoff_numpy::sum;
use tech::{Resistances, Tech};

#[cfg(test)]
#[path = "poly_tests.rs"]
mod tests;

/// The layer that the poly checks mesh (poly.py's `POLY`).
pub const POLY: &str = "poly";

/// Poly's resistance per square at each set of resistances, in ohms, as the
/// PDK's sign-off file gives it (poly_currents.py's `resistances`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheets {
    pub typical: f64,
    pub high: f64,
    pub low: f64,
}

impl Sheets {
    fn at(&self, resistances: Resistances) -> f64 {
        match resistances {
            Resistances::Typical => self.typical,
            Resistances::High => self.high,
            Resistances::Low => self.low,
        }
    }
}

/// A straight run of a net's poly that carries 1 pA or more at a DC state
/// (poly.py's `Run`), at its worst cross-section: its current per um of the
/// cross-section's length, the run's width there, in mA per um and um,
/// where its middle is, the DC state at a condition, by its index among the
/// states measured (`at`), the set of resistances
/// and the exit that put the most through it, and the drawn shapes that it
/// crosses; the run's narrowest width, in um, and the instance one level
/// down whose cell holds every shape that its worst cross-section crosses,
/// with its net as that cell names it; its worst DC drop between its ends,
/// in mV, with the state at its condition, by its index, the set of
/// resistances and the exit
/// that gave it (`drop_at` None where nothing that it measured gave one);
/// and the figures that its verdicts read, where they aren't its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub net: String,
    pub ma_per_um: f64,
    pub width_um: f64,
    pub narrowest_um: f64,
    pub x_um: f64,
    pub y_um: f64,
    pub at: usize,
    pub resistances: &'static str,
    pub exit: String,
    pub shapes: Vec<String>,
    pub local_shapes: Vec<ProtoRect>,
    pub transform: Option<PlacementTransform>,
    pub instance: String,
    pub instance_net: String,
    pub drop_mv: f64,
    pub drop_at: Option<usize>,
    pub drop_resistances: &'static str,
    pub drop_exit: String,
    pub judged_ma_per_um: Option<f64>,
    pub judged_drop_mv: Option<f64>,
}

impl Run {
    /// Its current per um and its drop as its verdicts read them.
    pub fn judged(&self) -> (f64, f64) {
        (
            self.judged_ma_per_um.unwrap_or(self.ma_per_um),
            self.judged_drop_mv.unwrap_or(self.drop_mv),
        )
    }

    /// The current through its worst cross-section, in mA.
    pub fn ma(&self) -> f64 {
        self.ma_per_um * self.width_um
    }
}

/// Which DC state, by its index, set of resistances and exit put a figure
/// in a column.
type By = (usize, &'static str, String);

/// Python's `max(a, b)`: `a` unless `b` is larger, so that a NaN first
/// stays.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Each run of poly of `cell`, which places no other, its faces among its
/// shapes' (`Cell::faces`, a capacitor's plates and where a device's
/// current enters its poly), that carries 1 pA or more at any of `states`,
/// DC states at conditions, what enters its regions (each region's one
/// value), its poly's resistance per square `poly` at each set of
/// resistances, by `rules`, poly among their wires, its metal and poly
/// meshed within `size` and `aspect`, each with the placed cell that holds
/// it, as `held` says, none if empty; by net, and in each net's order of
/// its cross-sections, each with its worst DC drop between its ends; and
/// what its network can't carry as drawn, current into a piece of its
/// metal and poly that no pin leads out of where it doesn't add up to
/// nothing, in the Python's order (`Problem`, whose `words` are the
/// Python's) (poly.py's `measure_poly_entering`). Each run and problem names
/// its DC state by its place among `states`, whose names the crate doesn't
/// read.
#[allow(clippy::too_many_arguments)]
pub fn measure_poly_entering(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    states: &[Entering],
    poly: Sheets,
    size: MeshSize,
    aspect: f64,
) -> Result<(Vec<Run>, Vec<Problem>), Refused> {
    measure_poly_entering_with_budgets(
        cell,
        held,
        None,
        rules,
        tech,
        states,
        poly,
        size,
        aspect,
        NetworkBudgets::streaming(),
    )
}

/// Like [`measure_poly_entering`], carrying direct level-1 instance transforms
/// so each run records `local_shapes` in its holder's top-cell frame.
#[allow(clippy::too_many_arguments)]
pub fn measure_poly_entering_with_transforms(
    cell: &Cell,
    held: &[(String, String)],
    transforms: &HashMap<String, Transform>,
    rules: &Rules,
    tech: &Tech,
    states: &[Entering],
    poly: Sheets,
    size: MeshSize,
    aspect: f64,
) -> Result<(Vec<Run>, Vec<Problem>), Refused> {
    measure_poly_entering_with_budgets(
        cell,
        held,
        Some(transforms),
        rules,
        tech,
        states,
        poly,
        size,
        aspect,
        NetworkBudgets::streaming(),
    )
}

#[allow(clippy::too_many_arguments)]
fn measure_poly_entering_with_budgets(
    cell: &Cell,
    held: &[(String, String)],
    transforms: Option<&HashMap<String, Transform>>,
    rules: &Rules,
    tech: &Tech,
    states: &[Entering],
    poly: Sheets,
    size: MeshSize,
    aspect: f64,
    budgets: NetworkBudgets,
) -> Result<(Vec<Run>, Vec<Problem>), Refused> {
    measure_poly_entering_with_options(
        cell,
        held,
        transforms,
        rules,
        tech,
        states,
        poly,
        size,
        aspect,
        budgets,
        SolveOptions::default(),
    )
}

#[allow(clippy::too_many_arguments)]
fn measure_poly_entering_with_options(
    cell: &Cell,
    held: &[(String, String)],
    transforms: Option<&HashMap<String, Transform>>,
    rules: &Rules,
    tech: &Tech,
    states: &[Entering],
    poly: Sheets,
    size: MeshSize,
    aspect: f64,
    budgets: NetworkBudgets,
    options: SolveOptions,
) -> Result<(Vec<Run>, Vec<Problem>), Refused> {
    let on_poly: HashSet<String> = (cell.shapes.iter())
        .filter(|s| &*s.layer == POLY && !s.net.is_empty())
        .map(|s| s.net.to_string())
        .collect();
    // Build cross-sections only on `poly` (leaving metal layers as resistor
    // graphs for the solve) and preserve every visible poly diagonal without
    // current-density pruning so `narrow_poly` retains all diagonal boundary
    // potential samples.
    let poly_sections = HashMap::from([(POLY.to_string(), LayerSections::KeepAllDiagonals)]);
    let amperes: Vec<HashMap<i64, &[f64]>> = (states.iter())
        .map(|at| at.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect())
        .collect();
    let mut runs = Vec::new();
    let mut problems = Vec::new();
    each_network_with_budgets(
        cell,
        rules,
        size,
        aspect,
        Some(&on_poly),
        LayerSections::None,
        Some(&poly_sections),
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
            let net = Net {
                network: &network,
                cell,
                held,
                transforms,
                tech,
                states,
                amperes: &amperes,
                poly,
                options,
            };
            net.measure(&mut runs, &mut problems)
        },
    )
    .map_err(|stopped| match stopped {
        Stopped::Raised(raised) => Refused::Raised(raised),
        Stopped::Sink(refused) => refused,
    })?;
    Ok((runs, problems))
}

/// A net's network, of the cell, its holders, the rules, the states and
/// what enters each region at each, and poly's sheets.
struct Net<'a> {
    network: &'a Network,
    cell: &'a Cell,
    held: &'a [(String, String)],
    transforms: Option<&'a HashMap<String, Transform>>,
    tech: &'a Tech,
    states: &'a [Entering],
    amperes: &'a [HashMap<i64, &'a [f64]>],
    poly: Sheets,
    options: SolveOptions,
}

/// Of a net's runs, which DC drop is the worst yet of each, by whom, and
/// what may name each (`Names`), with the state, set and exit of each of
/// its columns.
struct Drops {
    most: Vec<f64>,
    by: Vec<Option<By>>,
    names: Names,
    namings: Vec<By>,
}

/// Per-node exact and fallback feed sums for one net across all DC states.
struct NetFeeds {
    feeds: Feeds,
    exact: Vec<Vec<Option<f64>>>,
    into: Vec<Vec<f64>>,
    sizes: Vec<Vec<f64>>,
}

impl NetFeeds {
    fn carries(&self, rows: &[usize], j: usize, summed: f64) -> bool {
        floor_sum(&self.exact, rows, j).unwrap_or(summed) >= FLOOR
    }

    fn states_carrying(&self, on: &[usize], state_count: usize) -> Vec<usize> {
        (0..state_count)
            .filter(|&j| {
                let sizes: Vec<f64> = on.iter().map(|&n| self.into[n][j].abs()).collect();
                self.carries(on, j, sum(&sizes))
            })
            .collect()
    }
}

/// Poly cross-section runs for one net together with their boundary-averaging
/// rows and the network nodes each run spans.
struct PolyRuns<'a> {
    drawn: Drawn<'a>,
    groups: Vec<Vec<usize>>,
    low: Vec<Row>,
    high: Vec<Row>,
    rows: Vec<Vec<usize>>,
    between: Vec<Vec<usize>>,
}

/// Accumulated current-density and voltage-drop measurements across every
/// connected component, resistance corner, and exit of one net.
struct Measurement {
    drops: Drops,
    section_limits: Vec<f64>,
    cut_limits: Vec<f64>,
    section: Store,
    cut: Store,
    by: Vec<By>,
    units: Units,
}

/// Connected-component slice and precomputed poly-run metadata shared across
/// all resistance corners and exits of that component.
struct ComponentTarget<'a> {
    component: &'a [usize],
    member: &'a [bool],
    on: &'a [usize],
    here: &'a [usize],
    inside: &'a [usize],
    run_rows: &'a [&'a [usize]],
    poly_overhead: usize,
}

fn poly_readout_overhead(n_sec: usize, n_cut: usize, inside_len: usize) -> usize {
    let max_rows = n_sec.max(n_cut).max(inside_len);
    let max_temp = n_sec.max(n_cut).saturating_mul(2).max(inside_len);
    // Include `Names::add`'s `sizes` scratch (`1` double/col) when nonempty.
    if max_rows > 0 {
        max_rows
            .saturating_add(max_temp)
            .saturating_add(1)
            .saturating_mul(std::mem::size_of::<f64>())
    } else {
        0
    }
}

fn poly_run_drop_mv(
    solved: &Solved,
    pot_chunk: &[f64],
    local: usize,
    run: &[usize],
    poly_runs: &PolyRuns<'_>,
) -> f64 {
    let mut first_val = true;
    let mut hi = 0.0;
    let mut lo = 0.0;
    let mut has_nan = false;
    let mut visit = |val: f64| {
        if has_nan {
            return;
        }
        if val.is_nan() {
            hi = val;
            lo = val;
            has_nan = true;
        } else if first_val {
            hi = val;
            lo = val;
            first_val = false;
        } else {
            if val > hi {
                hi = val;
            }
            if val < lo {
                lo = val;
            }
        }
    };
    for &r in run {
        visit(poly_runs.low[r].iter().fold(0.0, |s, &(n, v)| {
            s + v * solved.potential_in_chunk(pot_chunk, n, local)
        }));
    }
    for &r in run {
        visit(poly_runs.high[r].iter().fold(0.0, |s, &(n, v)| {
            s + v * solved.potential_in_chunk(pot_chunk, n, local)
        }));
    }
    (hi - lo) * 1e3
}

struct PolyChunkRecorders<'a, 'b> {
    units: &'a Units,
    section_names: &'a mut Names,
    cut_names: &'a mut Names,
    drops: &'a mut Drops,
    readout_buf: &'a mut Vec<f64>,
    sec_rec: &'a mut BatchRecorder<'b>,
    cut_rec: &'a mut BatchRecorder<'b>,
    drops_batch: &'a mut DropsBatch,
}

fn record_poly_chunk(
    solved: &Solved,
    pot_chunk: &[f64],
    count: usize,
    comp: &ComponentTarget<'_>,
    poly_runs: &PolyRuns<'_>,
    rec: &mut PolyChunkRecorders<'_, '_>,
    of: &impl Fn(usize) -> By,
) -> Result<(), Refused> {
    let n_sec = rec.units.per_section.len();
    let n_cut = rec.units.per_cut.len();
    let max_rows = n_sec.max(n_cut).max(comp.inside.len());
    let buf_len = max_rows
        .checked_mul(count)
        .ok_or_else(|| Raised::Memory("poly readout size overflow".to_string()))?;
    rec.readout_buf.clear();
    if rec.readout_buf.capacity() < buf_len {
        rec.readout_buf.try_reserve_exact(buf_len).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate poly readout buffer ({max_rows} x {count})"
            ))
        })?;
    }
    for s in 0..n_sec {
        let unit = rec.units.per_section[s];
        for local in 0..count {
            rec.readout_buf
                .push((solved.read_section(pot_chunk, s, local) * unit).abs());
        }
    }
    rec.sec_rec
        .push(rec.section_names, matrix(rec.readout_buf, n_sec, count))?;
    rec.readout_buf.clear();
    for c in 0..n_cut {
        let unit = rec.units.per_cut[c];
        for local in 0..count {
            rec.readout_buf
                .push((solved.read_cut(pot_chunk, c, local) * unit).abs());
        }
    }
    rec.cut_rec
        .push(rec.cut_names, matrix(rec.readout_buf, n_cut, count))?;
    rec.readout_buf.clear();
    for run in comp.run_rows {
        for local in 0..count {
            rec.readout_buf
                .push(poly_run_drop_mv(solved, pot_chunk, local, run, poly_runs));
        }
    }
    rec.drops_batch
        .push(rec.drops, comp.inside, rec.readout_buf, count, of)?;
    Ok(())
}

impl Measurement {
    fn new(network: &Network, ks: &[usize], group_count: usize) -> Result<Self, Raised> {
        let drops = Drops {
            most: vec![-1.0; group_count],
            by: vec![None; group_count],
            names: Names::new(group_count)?,
            namings: Vec::new(),
        };
        // Each poly cross-section's value is compared, as a layer's that no
        // source limits is (`record`); nothing else of the network's is.
        let mut section_limits = vec![f64::NAN; network.sections.len()];
        for &k in ks {
            section_limits[k] = 0.0;
        }
        let cut_limits = vec![f64::NAN; network.cuts.len()];
        let section = Store::of(network.sections.len())?;
        let cut = Store::of(network.cuts.len())?;
        let units = Units::of(network);
        Ok(Self {
            drops,
            section_limits,
            cut_limits,
            section,
            cut,
            by: Vec::new(),
            units,
        })
    }
}

impl<'a> Net<'a> {
    /// poly.py's loop over one net: its runs added to `runs` and its
    /// problems to `problems`.
    fn measure(&self, runs: &mut Vec<Run>, problems: &mut Vec<Problem>) -> Result<(), Refused> {
        let network = self.network;
        let ks: Vec<usize> = (0..network.sections.len())
            .filter(|&k| network.sections[k].layer == POLY)
            .collect();
        if ks.is_empty() || self.states.is_empty() {
            return Ok(());
        }
        let Some(net_feeds) = self.prepare_feeds() else {
            // Nothing enters the net at a DC state: its poly carries none.
            return Ok(());
        };
        let poly_runs = self.poly_runs(&ks)?;
        let mut measurement = Measurement::new(network, &ks, poly_runs.groups.len())?;
        for component in measuring::components(network) {
            self.measure_component(
                &component,
                &net_feeds,
                &poly_runs,
                &mut measurement,
                problems,
            )?;
        }
        self.collect_runs(&poly_runs, &measurement, runs)?;
        Ok(())
    }

    /// Sums what enters each feed node across all DC states and checks the
    /// 1 pA floor; returns `None` when nothing enters the net at any state.
    fn prepare_feeds(&self) -> Option<NetFeeds> {
        let feeds = Feeds::of(self.network);
        let every: Vec<usize> = (0..self.states.len()).collect();
        let state_values: Vec<Vec<f64>> = (0..every.len())
            .map(|i| {
                feeds
                    .regions
                    .iter()
                    .map(|&r| rested(self.amperes[i].get(&r).copied()))
                    .collect()
            })
            .collect();
        let state_finite: Vec<bool> = state_values
            .iter()
            .map(|values| values.iter().all(|v| v.is_finite()))
            .collect();
        // What enters each node at each state, summed exactly and rounded
        // once (`exactly_sparse`), by which the 1 pA floor is decided and the
        // network solved; the regions'-order dense fold stands in whenever any
        // region value or node share is non-finite.
        let mut exact = Vec::with_capacity(feeds.nodes.len());
        let mut into = Vec::with_capacity(feeds.nodes.len());
        for row in &feeds.node_shares {
            let row_finite = row.iter().all(|&(_, a)| a.is_finite());
            let mut exact_row = Vec::with_capacity(every.len());
            let mut into_row = Vec::with_capacity(every.len());
            for (values, &sf) in state_values.iter().zip(&state_finite) {
                let e = if row_finite && sf {
                    exactly_sparse(row, values, true)
                } else {
                    None
                };
                let v = match e {
                    Some(val) => val,
                    None => measuring::dot_row_dense(row, values),
                };
                exact_row.push(e);
                into_row.push(v);
            }
            exact.push(exact_row);
            into.push(into_row);
        }
        let all: Vec<usize> = (0..feeds.nodes.len()).collect();
        let carries = (0..every.len())
            .any(|j| floor_sum(&exact, &all, j).unwrap_or_else(|| carried(&into, j)) >= FLOOR);
        if !carries {
            return None;
        }
        let sizes = product(&feeds, &every, |i, r| {
            rested(self.states[i].gross.get(&r).map(Vec::as_slice))
        });
        Some(NetFeeds {
            feeds,
            exact,
            into,
            sizes,
        })
    }

    /// Groups poly cross-sections into straight runs and computes the
    /// boundary-averaging rows and spanning nodes for each run.
    fn poly_runs(&self, ks: &[usize]) -> Result<PolyRuns<'a>, Refused> {
        let network = self.network;
        // The net's runs of poly, by their cross-sections, whatever they
        // carry; the potential on either side of each cross-section, the
        // mean of its cells' there; and each run's rows of those, and its
        // cells.
        let drawn = match self.transforms {
            Some(transforms) => Drawn::with_transforms(network, self.cell, self.held, transforms),
            None => Drawn::of(network, self.cell, self.held),
        };
        let groups = wires(network, ks, &drawn)?;
        let (low, high) = averaging(network, ks)?;
        let row_of: HashMap<usize, usize> = ks.iter().enumerate().map(|(r, &k)| (k, r)).collect();
        let rows: Vec<Vec<usize>> = (groups.iter())
            .map(|group| group.iter().map(|k| row_of[k]).collect())
            .collect();
        let between: Vec<Vec<usize>> = (rows.iter())
            .map(|r| {
                let mut nodes: Vec<usize> = (r.iter())
                    .flat_map(|&row| low[row].iter().chain(&high[row]).map(|&(n, _)| n))
                    .collect();
                nodes.sort_unstable();
                nodes.dedup();
                nodes
            })
            .collect();
        Ok(PolyRuns {
            drawn,
            groups,
            low,
            high,
            rows,
            between,
        })
    }

    /// Resolves a component's exit pins, reporting no-pin imbalances and falling
    /// back to the first carrying feed node when no pin touches the component.
    fn resolve_component_exits(
        &self,
        member: &[bool],
        on: &[usize],
        here: &[usize],
        net_feeds: &NetFeeds,
        problems: &mut Vec<Problem>,
    ) -> Result<Vec<Exit>, Raised> {
        let leaving = measuring::exits(self.network, member)?;
        if !leaving.is_empty() {
            return Ok(leaving);
        }
        let feeds = &net_feeds.feeds;
        let into = &net_feeds.into;
        problems.extend(self.no_pin(feeds, on, here, into, &net_feeds.sizes)?);
        let first = on
            .iter()
            .copied()
            .find(|&n| here.iter().any(|&j| into[n][j] != 0.0));
        let Some(first) = first else {
            let words = "index 0 is out of bounds for axis 0 with size 0";
            return Err(Raised::Index(words.to_string()));
        };
        Ok(vec![Exit {
            nodes: vec![feeds.nodes[first]],
            name: "no pin, so what enters it leaves through its other terminals".to_string(),
        }])
    }

    /// Solves one connected component across all resistance corners and exits,
    /// accumulating worst-case section currents and run voltage drops.
    fn measure_component(
        &self,
        component: &[usize],
        net_feeds: &NetFeeds,
        poly_runs: &PolyRuns<'_>,
        measurement: &mut Measurement,
        problems: &mut Vec<Problem>,
    ) -> Result<(), Refused> {
        let network = self.network;
        let feeds = &net_feeds.feeds;
        let mut member = vec![false; network.nodes];
        for &n in component {
            member[n] = true;
        }
        let on: Vec<usize> = (0..feeds.nodes.len())
            .filter(|&n| member[feeds.nodes[n] as usize])
            .collect();
        let here = net_feeds.states_carrying(&on, self.states.len());
        if here.is_empty() {
            return Ok(());
        }
        let inside: Vec<usize> = (0..poly_runs.between.len())
            .filter(|&i| poly_runs.between[i].iter().all(|&n| member[n]))
            .collect();
        let leaving = self.resolve_component_exits(&member, &on, &here, net_feeds, problems)?;
        let run_rows = rows_inside(&poly_runs.rows, &inside);
        let poly_overhead =
            poly_readout_overhead(network.sections.len(), network.cuts.len(), inside.len());
        let comp = ComponentTarget {
            component,
            member: &member,
            on: &on,
            here: &here,
            inside: &inside,
            run_rows: &run_rows,
            poly_overhead,
        };
        for (resistances, named) in RESISTANCES {
            let sheet = Some(self.poly.at(resistances));
            let conductances = measuring::conductances(network, self.tech, resistances, sheet)?;
            for exit in &leaving {
                self.measure_exit(
                    &comp,
                    exit,
                    named,
                    &conductances,
                    net_feeds,
                    poly_runs,
                    measurement,
                )?;
            }
        }
        Ok(())
    }

    /// Solves one resistance corner and exit pin for a component, streaming
    /// chunks through section, cut, and poly-run voltage-drop recorders.
    #[allow(clippy::too_many_arguments)]
    fn measure_exit(
        &self,
        comp: &ComponentTarget<'_>,
        exit: &Exit,
        named: &'static str,
        conductances: &[f64],
        net_feeds: &NetFeeds,
        poly_runs: &PolyRuns<'_>,
        measurement: &mut Measurement,
    ) -> Result<(), Refused> {
        let network = self.network;
        let feeds = &net_feeds.feeds;
        let into = &net_feeds.into;
        let n_sec = network.sections.len();
        let n_cut = network.cuts.len();
        let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
        let solved = Solved::of(
            network,
            comp.component,
            comp.member,
            &grounded,
            conductances,
        )?;
        let dedup =
            solved.deduplicate_selected_columns(&feeds.nodes, comp.on, comp.here.len(), |n, c| {
                into[n][comp.here[c]]
            });
        let first = measurement.by.len() as i64;
        let mut sec_rec =
            BatchRecorder::new(n_sec, matrix(&measurement.section_limits, n_sec, 1), first)?;
        let mut cut_rec =
            BatchRecorder::new(n_cut, matrix(&measurement.cut_limits, n_cut, 1), first)?;
        let of = |c: usize| (comp.here[dedup.kept[c]], named, exit.name.clone());
        let mut drops_batch = DropsBatch::new(comp.inside.len());
        let mut readout_buf: Vec<f64> = Vec::new();
        let mut recorders = PolyChunkRecorders {
            units: &measurement.units,
            section_names: &mut measurement.section.names,
            cut_names: &mut measurement.cut.names,
            drops: &mut measurement.drops,
            readout_buf: &mut readout_buf,
            sec_rec: &mut sec_rec,
            cut_rec: &mut cut_rec,
            drops_batch: &mut drops_batch,
        };
        solved.solve_chunks_columns(
            &dedup,
            |n, c| into[n][comp.here[c]],
            comp.poly_overhead,
            self.options.solve_chunk,
            |k_range, pot_chunk| {
                record_poly_chunk(
                    &solved,
                    pot_chunk,
                    k_range.len(),
                    comp,
                    poly_runs,
                    &mut recorders,
                    &of,
                )
            },
        )?;
        measurement
            .by
            .extend((dedup.kept.iter()).map(|&c| (comp.here[c], named, exit.name.clone())));
        sec_rec.finish(measurement.section.kept())?;
        cut_rec.finish(measurement.cut.kept())?;
        drops_batch.finish(&mut measurement.drops, comp.inside, &of);
        Ok(())
    }

    /// Formats every poly run that carries at least `FLOOR` into `runs`.
    fn collect_runs(
        &self,
        poly_runs: &PolyRuns<'_>,
        measurement: &Measurement,
        runs: &mut Vec<Run>,
    ) -> Result<(), Raised> {
        let network = self.network;
        let section = &measurement.section;
        let drops = &measurement.drops;
        let zero = section.names.zero();
        let drop_zero = drops.names.zero();
        let carrying_sections: usize = (poly_runs.groups.iter())
            .filter(|group| {
                group.iter().any(|&k| {
                    let s = &network.sections[k];
                    section.key[k] >= 0.0 && section.value[k] * s.length() / 1e6 >= FLOOR
                })
            })
            .map(Vec::len)
            .sum();
        poly_runs
            .drawn
            .prepare_layer("poly", carrying_sections.saturating_mul(2));
        for (i, group) in poly_runs.groups.iter().enumerate() {
            let carrying: Vec<usize> = (group.iter().copied())
                .filter(|&k| {
                    let s = &network.sections[k];
                    section.key[k] >= 0.0 && section.value[k] * s.length() / 1e6 >= FLOOR
                })
                .collect();
            let Some(&start) = carrying.first() else {
                continue;
            };
            // Python's `max` by (value, -k): the first of the largest, of
            // equal values the least place.
            let value = &section.value;
            let judged = (carrying.iter().copied()).fold(start, |best, k| {
                if value[k] > value[best] || (value[k] == value[best] && k < best) {
                    k
                } else {
                    best
                }
            });
            let (k, ma_per_um, named_by) = named(section, &carrying, judged, zero);
            let s = &network.sections[k];
            let (at, resistances, exit) = measurement
                .by
                .get(named_by as usize)
                .ok_or_else(|| Raised::Index("list index out of range".to_string()))?;
            let (x, y) = s.middle();
            // Whole-run holder: every cross-section of the straight run must
            // belong to the same direct level-1 instance (and child net); any
            // section crossing a parent shape or another child yields "".
            let mut run_holder: Option<(String, String)> = None;
            let mut same_holder = true;
            let mut run_rects: Vec<geometry::Rect> = Vec::new();
            for &j in group {
                let sec = &network.sections[j];
                if same_holder {
                    let h = poly_runs.drawn.holder(sec);
                    if h.0.is_empty() {
                        same_holder = false;
                        run_holder = None;
                    } else {
                        match &run_holder {
                            None => run_holder = Some(h),
                            Some(first) if *first == h => {}
                            Some(_) => {
                                same_holder = false;
                                run_holder = None;
                            }
                        }
                    }
                }
                run_rects.extend(poly_runs.drawn.crossed(sec));
            }
            let (mut instance, mut instance_net) = run_holder.unwrap_or_default();
            let (local_shapes, transform) =
                poly_runs
                    .drawn
                    .resolve_rects(&run_rects, &mut instance, &mut instance_net);
            let drop_mv = python_max(drops.most[i], 0.0);
            let mut dropped = drops.by[i].clone();
            // A drop has no limit: no figure of it is over one.
            let mut shown = drop_mv;
            if let Some(found) = drops.names.named(i, drop_zero, false)
                && drops.most[i] >= 0.0
            {
                shown = python_max(found.value, 0.0);
                dropped = Some(drops.namings[found.by as usize].clone());
            }
            let narrowest = (group.iter())
                .map(|&j| network.sections[j].length())
                // Python's `min`: the first stays unless a later is less.
                .fold(None, |least: Option<f64>, l| match least {
                    Some(m) if l < m => Some(l),
                    Some(m) => Some(m),
                    None => Some(l),
                })
                .unwrap_or(0.0);
            let judged_ma = section.value[judged];
            runs.push(Run {
                net: network.net.clone(),
                ma_per_um,
                width_um: s.length() / 1000.0,
                narrowest_um: narrowest / 1000.0,
                x_um: x / 1000.0,
                y_um: y / 1000.0,
                at: *at,
                resistances,
                exit: exit.clone(),
                shapes: poly_runs
                    .drawn
                    .crossed(s)
                    .iter()
                    .map(|r| r.to_string())
                    .collect(),
                local_shapes,
                transform,
                instance,
                instance_net,
                drop_mv: shown,
                drop_at: dropped.as_ref().map(|(j, _, _)| *j),
                drop_resistances: dropped.as_ref().map_or("", |(_, r, _)| r),
                drop_exit: dropped.map(|(_, _, e)| e).unwrap_or_default(),
                judged_ma_per_um: (judged_ma != ma_per_um).then_some(judged_ma),
                judged_drop_mv: (drop_mv != shown).then_some(drop_mv),
            });
        }
        Ok(())
    }

    /// The problems of a piece of the net's metal and poly that no pin
    /// leads out of, whose nodes of `feeds` are `on`: at each DC state of
    /// `here`, what enters it, `into`, of what makes it up, `sizes`, where
    /// it doesn't add up to nothing, what the floor left out of it
    /// tolerated (poly.py's no-pin balance).
    fn no_pin(
        &self,
        feeds: &Feeds,
        on: &[usize],
        here: &[usize],
        into: &[Vec<f64>],
        sizes: &[Vec<f64>],
    ) -> Result<Vec<Problem>, Raised> {
        let out = left_out_on(feeds, on, here, self.states);
        let mut found = Vec::new();
        for (column, &j) in here.iter().enumerate() {
            let summed =
                |m: &[Vec<f64>], c: usize| sum(&on.iter().map(|&n| m[n][c]).collect::<Vec<_>>());
            let left_out = sum(&out.iter().map(|row| row[column]).collect::<Vec<_>>());
            let left = unbalanced(&[summed(into, j)], &[summed(sizes, j)], &[left_out])?;
            if let Some(left) = left {
                found.push(Problem {
                    at: j,
                    left,
                    net: self.network.net.clone(),
                });
            }
        }
        Ok(found)
    }
}

/// What the floor left out of the piece whose nodes of `feeds` are `on`,
/// at each DC state of `here`, a row for each node on it, each a column
/// (poly.py's `feeds.shares[on] @ rested(...)`): of the piece's rows alone,
/// each summed in the regions' order, as `product` sums them, falling back to
/// the exact dense fold (`0.0 * non_finite -> NaN`) when any region value or
/// node share is non-finite.
fn left_out_on(feeds: &Feeds, on: &[usize], here: &[usize], states: &[Entering]) -> Vec<Vec<f64>> {
    let rested: Vec<Vec<f64>> = (here.iter())
        .map(|&j| {
            (feeds.regions.iter())
                .map(|r| rested(states[j].left_out.get(r).map(Vec::as_slice)))
                .collect()
        })
        .collect();
    let state_finite: Vec<bool> = rested
        .iter()
        .map(|values| values.iter().all(|v| v.is_finite()))
        .collect();
    (on.iter())
        .map(|&n| {
            let row = &feeds.node_shares[n];
            let row_finite = row.iter().all(|&(_, a)| a.is_finite());
            (rested.iter().zip(&state_finite))
                .map(|(values, &sf)| {
                    if row_finite && sf {
                        row.iter().fold(0.0, |s, &(k, a)| s + a * values[k])
                    } else {
                        measuring::dot_row_dense(row, values)
                    }
                })
                .collect()
        })
        .collect()
}

/// Current into a piece of a net's metal and poly that no pin leads out of
/// that doesn't add up to nothing: the DC state, by its index among those
/// measured, what is left, in amperes, and the net.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub at: usize,
    pub left: f64,
    pub net: String,
}

impl Problem {
    /// The problem in the Python's words, of `states`, those measured.
    pub fn words(&self, states: &[Entering]) -> String {
        format!(
            "{}: {} uA enters a piece of {}'s metal and poly that no pin leads out of",
            states[self.at].describe(),
            python_format::format_general(self.left * 1e6, 4),
            self.net
        )
    }
}

/// Sparse counterpart to `exactly`: sums `(share, values[k])` for a node's
/// stored `row` entries exactly and rounds once via Dekker products + `fsum`
/// (or `exact_dot` on overflow/underflow). Returns `None` whenever
/// `!all_values_finite` (including non-finite values at omitted regions where
/// `0.0 * non_finite -> NaN`) or any stored share in `row` is non-finite.
fn exactly_sparse(row: &[(usize, f64)], values: &[f64], all_values_finite: bool) -> Option<f64> {
    if !all_values_finite {
        return None;
    }
    let mut pairs = Vec::with_capacity(row.len());
    for &(k, share) in row {
        let v = values[k];
        if !(share.is_finite() && v.is_finite()) {
            return None;
        }
        pairs.push((share, v));
    }
    // Dekker's products, each exact as a double and its error, where none
    // overflows or is too small for its error to be exact, summed by `fsum`;
    // else, or where `fsum`'s partials overflow, in integers.
    let mut parts = Vec::with_capacity(2 * pairs.len());
    for &(share, v) in &pairs {
        let product = share * v;
        if !product.is_finite()
            || (product != 0.0 && product.abs() < f64::MIN_POSITIVE * 2f64.powi(54))
        {
            return Some(em_network::figures::exact_dot(&pairs));
        }
        parts.push(product);
        parts.push(share.mul_add(v, -product));
    }
    Some(
        em_network::figures::fsum(&parts).unwrap_or_else(|| em_network::figures::exact_dot(&pairs)),
    )
}

/// Dense test wrapper around [`exactly_sparse`].
#[cfg(test)]
fn exactly(shares: &[f64], regions: &[i64], value: impl Fn(i64) -> f64) -> Option<f64> {
    let values: Vec<f64> = regions.iter().map(|&r| value(r)).collect();
    let all_finite = values.iter().all(|v| v.is_finite());
    let row: Vec<(usize, f64)> = shares
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, s)| s != 0.0)
        .collect();
    exactly_sparse(&row, &values, all_finite)
}

/// The sizes of what enters each of `rows`, nodes, at state `j`, of each's
/// exact sum (`exactly`), summed exactly; None where any's isn't known.
fn floor_sum(exact: &[Vec<Option<f64>>], rows: &[usize], j: usize) -> Option<f64> {
    let sizes = (rows.iter())
        .map(|&n| exact[n][j].map(f64::abs))
        .collect::<Option<Vec<f64>>>()?;
    em_network::figures::fsum(&sizes)
}

/// What the net's nodes carry at DC state `j`, of what enters each, `into`,
/// a row each: NumPy's `np.abs(into).sum(axis=0)`, pairwise where there is
/// one state, as NumPy sums a single column, else row by row, as it sums
/// the columns of a C-ordered matrix.
fn carried(into: &[Vec<f64>], j: usize) -> f64 {
    let sizes: Vec<f64> = into.iter().map(|row| row[j].abs()).collect();
    if into.first().is_some_and(|row| row.len() == 1) {
        sum(&sizes)
    } else {
        sizes.iter().fold(0.0, |s, v| s + v)
    }
}

/// For each of `ks`, cross-sections of `network`, a row that averages the
/// potentials of the cells on one side of the faces that it crosses, and
/// one of those on the other (each face's `a` and `b`, flipped where the
/// face's sign is negative), as SciPy's CSR of poly.py's triplets stored them
/// (poly.py's `_averaging`): of a run, the spread along it of each side's
/// potential, the cells at its ends among them, is its drop between its ends.
/// For a cross-section whose `section_ends` are recorded on `network` (fixed-
/// offset `x_c ± d` sampling lines for orthogonal sections and fixed physical
/// overlap-box open-port averages for diagonal sections), uses those
/// length-weighted potential averages so the voltage drop across a run stays
/// consistent across collinear/coboundary transitions and mesh refinement.
/// A cross-section of no face is Python's ZeroDivisionError.
fn averaging(network: &Network, ks: &[usize]) -> Result<(Vec<Row>, Vec<Row>), Raised> {
    // Each cross-section's signed faces, as the crossing's CSR rows hold them,
    // sorted and each once.
    let mut faces: Vec<Vec<(usize, i8)>> = vec![Vec::new(); network.sections.len()];
    for (idx, (&row, &column)) in network.rows.iter().zip(&network.columns).enumerate() {
        faces[row as usize].push((column as usize, network.sign(idx)));
    }
    let ends_by_section: HashMap<usize, &em_network::SectionEnds> = network
        .section_ends
        .iter()
        .map(|e| (e.section, e))
        .collect();
    let cuts = network.cuts.len();
    let (mut low, mut high) = (Vec::with_capacity(ks.len()), Vec::with_capacity(ks.len()));
    for &k in ks {
        let mut crossed = std::mem::take(&mut faces[k]);
        crossed.sort_unstable();
        crossed.dedup();
        if crossed.is_empty() {
            return Err(Raised::ZeroDivision("division by zero".to_string()));
        }
        if let Some(ends) = ends_by_section.get(&k)
            && !ends.low.is_empty()
            && !ends.high.is_empty()
        {
            low.push(measuring::csr_row(
                ends.low.iter().map(|&(n, w)| (n as usize, w)).collect(),
            ));
            high.push(measuring::csr_row(
                ends.high.iter().map(|&(n, w)| (n as usize, w)).collect(),
            ));
            continue;
        }
        let share = 1.0 / crossed.len() as f64;
        let side = |is_high: bool| -> Row {
            measuring::csr_row(
                crossed
                    .iter()
                    .map(|&(f, sign)| {
                        let use_b = is_high == (sign >= 0);
                        let node = if use_b {
                            network.b[cuts + f]
                        } else {
                            network.a[cuts + f]
                        };
                        (node as usize, share)
                    })
                    .collect(),
            )
        };
        low.push(side(false));
        high.push(side(true));
    }
    Ok((low, high))
}

/// A row of a sparse matrix, its columns' values in their stored order.
type Row = Vec<(usize, f64)>;

/// A piece solved at a set of resistances and an exit, its potentials, and
/// the rows that average them on either side of each poly cross-section.
#[cfg(test)]
struct Sides<'a> {
    solved: &'a Solved,
    found: &'a Potentials,
    low: &'a [Row],
    high: &'a [Row],
}

#[cfg(test)]
impl Sides<'_> {
    /// The mean potential on one side, `rows`' row `r`, in each column,
    /// SciPy's product of the row and the potentials, from 0, each stored
    /// entry's product added in its order.
    fn mean(&self, rows: &[Row], r: usize) -> Vec<f64> {
        (0..self.found.kept.len())
            .map(|c| {
                (rows[r].iter()).fold(0.0, |s, &(n, v)| {
                    s + v * self.solved.potential(self.found, n, c)
                })
            })
            .collect()
    }
}

/// The rows of each of `inside`'s runs, of `rows`.
fn rows_inside<'a>(rows: &'a [Vec<usize>], inside: &[usize]) -> Vec<&'a [usize]> {
    inside.iter().map(|&i| rows[i].as_slice()).collect()
}

/// Full-batch-exact streaming accumulator for [`Drops`] across chunked column
/// solves: streams each chunk's spreads into `drops.names.add(...)` and
/// `drops.namings` while latching each active run's batch-wide `argmax` (with
/// permanent first-`NaN` latching so `[1.0, NaN]` across chunks leaves
/// `drops.most` and `drops.by` untouched), committing `drops.most`/`drops.by`
/// only in [`DropsBatch::finish`].
struct DropsBatch {
    best: Vec<Option<(usize, f64)>>,
    offset: usize,
}

impl DropsBatch {
    fn new(active_runs: usize) -> Self {
        Self {
            best: vec![None; active_runs],
            offset: 0,
        }
    }

    fn push(
        &mut self,
        drops: &mut Drops,
        inside: &[usize],
        spreads: &[f64],
        count: usize,
        of: &dyn Fn(usize) -> By,
    ) -> Result<(), Raised> {
        debug_assert_eq!(inside.len(), self.best.len());
        debug_assert_eq!(spreads.len(), inside.len() * count);
        for idx in 0..inside.len() {
            let row = &spreads[idx * count..(idx + 1) * count];
            for (local, &v) in row.iter().enumerate() {
                let col = self.offset + local;
                match self.best[idx] {
                    Some((_, prev)) if prev.is_nan() => {}
                    _ if v.is_nan() => {
                        self.best[idx] = Some((col, v));
                    }
                    Some((_, prev)) if v > prev => {
                        self.best[idx] = Some((col, v));
                    }
                    None => {
                        self.best[idx] = Some((col, v));
                    }
                    Some(_) => {}
                }
            }
        }
        let mut zeros = Vec::new();
        zeros.try_reserve_exact(spreads.len()).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate poly drop limit buffer of {} float64 entries",
                spreads.len()
            ))
        })?;
        zeros.resize(spreads.len(), 0.0);
        let first = drops.namings.len() as i64;
        drops.names.add(
            inside,
            matrix(spreads, inside.len(), count),
            matrix(spreads, inside.len(), count),
            matrix(&zeros, inside.len(), count),
            first,
        )?;
        drops
            .namings
            .extend((0..count).map(|local| of(self.offset + local)));
        self.offset += count;
        Ok(())
    }

    fn finish(self, drops: &mut Drops, inside: &[usize], of: &dyn Fn(usize) -> By) {
        for (&i, candidate) in inside.iter().zip(self.best) {
            if let Some((col, val)) = candidate
                && val > drops.most[i]
            {
                drops.most[i] = val;
                drops.by[i] = Some(of(col));
            }
        }
    }
}

#[cfg(test)]
impl Drops {
    /// Each run of `inside`, whose rows are `rows`, its drop, in mV, the
    /// spread along it of its cross-sections' potentials of `sides`, the
    /// exit's at 0 V, kept where it is the most yet of the run, the
    /// earliest where several are as large, as `record` names them; each
    /// column's state, set and exit `of` it.
    fn add(
        &mut self,
        sides: &Sides<'_>,
        rows: &[&[usize]],
        inside: &[usize],
        of: &dyn Fn(usize) -> By,
    ) -> Result<(), Raised> {
        let columns = sides.found.kept.len();
        let mut spreads = Vec::with_capacity(inside.len() * columns);
        for (&i, run) in inside.iter().zip(rows) {
            let means: Vec<Vec<f64>> = (run.iter().map(|&r| sides.mean(sides.low, r)))
                .chain(run.iter().map(|&r| sides.mean(sides.high, r)))
                .collect();
            let spread: Vec<f64> = (0..columns)
                .map(|c| {
                    let each: Vec<f64> = means.iter().map(|m| m[c]).collect();
                    (extreme(&each, true) - extreme(&each, false)) * 1e3
                })
                .collect();
            let column = argmax(&spread);
            if let Some(c) = column
                && spread[c] > self.most[i]
            {
                self.most[i] = spread[c];
                self.by[i] = Some(of(c));
            }
            spreads.extend(spread);
        }
        let mut zeros = Vec::new();
        zeros.try_reserve_exact(spreads.len()).map_err(|_| {
            Raised::Memory(format!(
                "Unable to allocate poly drop limit buffer of {} float64 entries",
                spreads.len()
            ))
        })?;
        zeros.resize(spreads.len(), 0.0);
        let first = self.namings.len() as i64;
        self.names.add(
            inside,
            matrix(&spreads, inside.len(), columns),
            matrix(&spreads, inside.len(), columns),
            matrix(&zeros, inside.len(), columns),
            first,
        )?;
        self.namings.extend((0..columns).map(of));
        Ok(())
    }
}

/// NumPy's `max` (`most`) or `min` of `values`, none empty: NaN where any
/// is.
#[cfg(test)]
fn extreme(values: &[f64], most: bool) -> f64 {
    let mut found = values[0];
    for &v in values {
        if v.is_nan() {
            return v;
        }
        if (most && v > found) || (!most && v < found) {
            found = v;
        }
    }
    found
}

/// NumPy's `argmax` of `values`: the first NaN, else the first of the
/// largest; None of none.
#[cfg(test)]
fn argmax(values: &[f64]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, &v) in values.iter().enumerate() {
        if v.is_nan() {
            return Some(i);
        }
        if best.is_none_or(|b| v > values[b]) {
            best = Some(i);
        }
    }
    best
}

/// poly.py's `_named`: the cross-section that names a run of `carrying`,
/// those that carry current, whose worst was judged at `judged`: the first
/// tied with it by its current per um, with the figure and which column
/// names it, of its judged verdict (`Names`); its own where none names it,
/// or where a figure isn't finite.
fn named(store: &Store, carrying: &[usize], judged: usize, zero: f64) -> (usize, f64, i64) {
    let value = &store.value;
    let k = (carrying.iter().copied())
        .filter(|&k| tied(value[k], value[judged], zero))
        .min()
        .unwrap_or(judged);
    let verdict = over(store.key[k], store.limit[k]);
    match store.names.named(k, zero, verdict) {
        Some(found) if found.key.is_finite() && value[k].is_finite() => (k, found.value, found.by),
        _ => (k, value[k], store.by[k]),
    }
}
