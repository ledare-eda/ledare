// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's relations (`Constraints`): the differences `b >= a +
//! distance` rounded to the grid, the pinned variables solved as the
//! origin, the rows of reflections, sums, choices and transient rows, the
//! checks and paths of the differences (the crate `differences`), and the
//! metric solves of them all (the crate `metric`), with the work that
//! settling a choice carries on to the next metric, against one budget, and
//! what each kind of their calls spent, which a failure at a limit names
//! (decisions/routing.md, "Budget the metric solve's work in
//! CP-SAT's deterministic time and its conflicts, ..."). Its edges and rows
//! keep the order in which they were added, which each metric that it
//! builds takes, so that the same relations give the same model
//! (proposals/done/lowering_in_rust.md, "Exactness").
//!
//! It takes each distance, total and bound exact, in 128 bits, and holds
//! each difference, bound and coefficient in the 64 bits of the solve,
//! refusing one past them where it would hold it, before anything holds or
//! drops it, in its own words (`Error::Refused`): a value derived from the
//! request that the lowering doesn't take (decisions/routing.md,
//! "The lowering's requests and its results ... are messages ..."). A row
//! of the solve that the lowering makes elsewhere is made by [`row`], which
//! refuses it alike. What it gives back, a path's length, a bound, a
//! coordinate, is exact too, of 128 bits.
//!
//! A row that a caller hands in and takes back again by itself
//! (`transient`, `release`) is held by the id that `transient` gives it,
//! not by its value, which another row may share. The cycle check indexes
//! the variables in sorted-name order (`variables`, a `BTreeSet`), and
//! relaxes edges in their input order, which sets the predecessors. The
//! period check compares each variable's values across passes; changing
//! the variables' indices changes neither check's result.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use differences::{Adjacency, DistanceOnce, Growing, Tied};
use exact::{Ordered, floor_div, floor_div_wide};
use metric::{
    CHOICE, Conflict, Determined, Error, Held, IntegerMetric, Row, Solver, Spent, listed,
};
use num_bigint::BigInt;
use placing::Wide;

/// Borrowable `(before, after)` edge key so lookups in `Constraints::edge`
/// take `(&str, &str)` without allocating temporary `String`s.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EdgeKey(String, String);

trait PairKey {
    fn pair(&self) -> (&str, &str);
}

impl PairKey for EdgeKey {
    #[inline]
    fn pair(&self) -> (&str, &str) {
        (self.0.as_str(), self.1.as_str())
    }
}

struct PairRef<'a>(&'a str, &'a str);

impl PairKey for PairRef<'_> {
    #[inline]
    fn pair(&self) -> (&str, &str) {
        (self.0, self.1)
    }
}

impl<'a> std::borrow::Borrow<dyn PairKey + 'a> for EdgeKey {
    #[inline]
    fn borrow(&self) -> &(dyn PairKey + 'a) {
        self
    }
}

impl PartialEq for dyn PairKey + '_ {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.pair() == other.pair()
    }
}

impl Eq for dyn PairKey + '_ {}

impl Hash for dyn PairKey + '_ {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (a, b) = self.pair();
        a.hash(state);
        b.hash(state);
    }
}

impl Hash for EdgeKey {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.as_str().hash(state);
        self.1.as_str().hash(state);
    }
}

/// `after - before >= distance`, in nm, a multiple of the grid, with its
/// reason, the routing objects that it names and the graph's object that it
/// comes from (`Edge`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub before: String,
    pub after: String,
    pub distance: i64,
    pub reason: String,
    pub names: Vec<String>,
    pub source: String,
}

/// A difference of a choice's option (`Difference`): `after >= before +
/// distance`, in nm as given, in grid units once kept, with its reason and
/// the routing objects that it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub before: String,
    pub after: String,
    pub distance: i64,
    pub reason: String,
    pub names: Vec<String>,
}

impl Difference {
    pub fn new(before: &str, after: &str, distance: i64, reason: &str, names: &[&str]) -> Self {
        Difference {
            before: before.into(),
            after: after.into(),
            distance,
            reason: reason.into(),
            names: names.iter().map(|n| n.to_string()).collect(),
        }
    }
}

/// What a Constraints was given, as given, which `freed` gives a
/// Constraints again: each value exact, in 128 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added {
    Add {
        before: String,
        after: String,
        distance: i128,
        reason: String,
        names: Vec<String>,
        source: String,
    },
    Reflected {
        a: String,
        b: String,
        total: i128,
        reason: String,
        names: Vec<String>,
        rows: Vec<String>,
        source: String,
    },
    Summed {
        terms: Vec<(String, i64)>,
        total: i128,
        reason: String,
        names: Vec<String>,
        source: String,
    },
    ReflectedAbout {
        a: String,
        b: String,
        centre: String,
        reason: String,
        names: Vec<String>,
        source: String,
    },
    OneOf {
        name: String,
        chooses: Chooses,
        options: Vec<Vec<Wide>>,
        reason: String,
        names: Vec<String>,
        big: i128,
    },
    AtLeastApart {
        gap: String,
        a: String,
        b: String,
        reason: String,
        names: Vec<String>,
        source: String,
    },
    Enforced {
        terms: Vec<(String, i64)>,
        lower: i128,
        upper: Option<i128>,
        enforcement: (String, bool),
        reason: String,
        names: Vec<String>,
        source: String,
    },
}

/// What a choice of `one_of`, or of rows of the solve's own
/// (`row_choices`), chooses, which its caller names, so that a failure at a
/// limit on the metric's work counts what its pass left open by kind
/// (failures.rs's `OpenChoices`): a frame clearance, the sides on which
/// two frames' shapes stand apart, or a pinned gap between frames' choice
/// of the stated gap or the rules', whichever is larger (`row_places`'
/// frames); a step of a latch-up distance, which the rows whose steps need
/// the same spaces share (`row_places`' steps); or a shape's place by a
/// matched group's gates, a side of a gate that it is kept off, under the
/// same metal or the keep-off, or a place over the gates under equal
/// coverage (`keep_off`). A pad's side is a choice of the vias' cuts' rows
/// (via_rows' `choose_cuts`), which counts its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chooses {
    FrameSide,
    LatchUpStep,
    SameMetal,
    SiteRect,
}

/// A choice that the metric solve makes: what it chooses, its options, each
/// its differences in grid units with its binary, and its rows, by their
/// ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub chooses: Chooses,
    pub options: Vec<(Vec<Difference>, String)>,
    pub rows: Vec<usize>,
}

/// Where a shape that crosses a matched group's gates under equal coverage
/// stands among the places that the solve's own variables hold it in
/// (`Placing`, keep_off.rs's `crossing_stated`): its variable `at` stands
/// from `reference`, its band's frame's or row's, each at a pinned
/// variable's value where it is pinned, in nm, at least `first`, in one of
/// the places from `points[j]` to `points[j + 1]`, whose variables are
/// `inside[j]`, 1 where it stands there and else 0, and `past[j]`, the
/// grid steps that it stands past the place's start, the rows of the place
/// holding it from 0 to the place's width in whole grid steps. Its point
/// determines them, but where it stands at the end of one place and the
/// start of the next, which both hold (`options`); the drawing's check
/// reads them so (`Constraints::check`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placing {
    pub at: String,
    pub reference: String,
    pub first: i128,
    pub points: Vec<i128>,
    pub inside: Vec<String>,
    pub past: Vec<String>,
}

impl Placing {
    /// The values of its variables, in grid steps, with which its places'
    /// rows hold where `at` stands `from` nm from `reference`, one set for
    /// each place that holds it there, in the places' order (`options`):
    /// none where it stands in no place, or off the grid steps that its
    /// rows count from `first`.
    fn options(&self, from: i128, grid: i128) -> Vec<Vec<(String, i128)>> {
        if (from - self.first).rem_euclid(grid) != 0 {
            return Vec::new();
        }
        let steps = (from - self.first) / grid;
        let mut found = Vec::new();
        for (j, pair) in self.points.windows(2).enumerate() {
            let start = floor_div_wide(pair[0] - self.first, grid);
            let width = floor_div_wide(pair[1] - pair[0], grid);
            let past = steps - start;
            if (0..=width).contains(&past) {
                let mut values: Vec<(String, i128)> = Vec::new();
                for (k, (inside, beyond)) in self.inside.iter().zip(&self.past).enumerate() {
                    let here = k == j;
                    values.push((inside.clone(), i128::from(here)));
                    values.push((beyond.clone(), if here { past } else { 0 }));
                }
                found.push(values);
            }
        }
        found
    }
}

/// The least and the most that `bounds`, each `(before, after, distance)`
/// for `after >= before + distance` in nm, let `v` be where `at` gives the
/// other variable of each (`range_of`), None where none bounds it so.
fn range_of(
    v: &str,
    bounds: &[(&str, &str, i128)],
    at: &HashMap<&str, i128>,
) -> (Option<i128>, Option<i128>) {
    let (mut low, mut high): (Option<i128>, Option<i128>) = (None, None);
    for &(before, after, d) in bounds {
        if after == v
            && let Some(&a) = at.get(before)
        {
            low = Some(low.map_or(a + d, |l| l.max(a + d)));
        }
        if before == v
            && let Some(&b) = at.get(after)
        {
            high = Some(high.map_or(b - d, |h| h.min(b - d)));
        }
    }
    (low, high)
}

/// The most options that a drawing's check tries, of the groups of the
/// solve's own variables that the coordinates leave several of
/// (`Constraints::held`): a choice's options that hold, as a crossing's
/// sides of a matched gate, and a placing's places at the end of one and
/// the start of the next. The search is complete within it: past it, the
/// check refuses the drawing, a limit of its own that proves nothing of the
/// point. A drawing tries few, as most groups hold one option that no
/// other is as good as.
const MOST_TRIALS: u64 = 1 << 20;

/// A row that a group of the solve's own variables is in (`Meet`, of
/// `Constraints::held`): its bounds, the sum of its other terms, and what
/// each option of each group that it holds adds to its sum.
struct Meet {
    lower: Option<i128>,
    upper: Option<i128>,
    base: i128,
    adds: Vec<(usize, Vec<i128>)>,
}

/// The depth-first search of `Constraints::held`: each row's sum of the
/// groups taken so far, with the least and the most that the groups not
/// yet taken can add (`least`, `most`); each group's option taken; and how
/// many options it has tried.
struct Search<'a> {
    meets: &'a [Meet],
    rows_of: &'a [Vec<(usize, usize)>],
    kept: &'a [Vec<usize>],
    sum: Vec<i128>,
    least: Vec<i128>,
    most: Vec<i128>,
    chosen: Vec<usize>,
    tried: u64,
}

impl Search<'_> {
    /// Whether row `j` can still hold, whatever the groups not yet taken
    /// take (`holds`).
    fn holds(&self, j: usize) -> bool {
        let m = &self.meets[j];
        m.lower.is_none_or(|l| self.sum[j] + self.most[j] >= l)
            && m.upper.is_none_or(|u| self.sum[j] + self.least[j] <= u)
    }

    /// Whether `component`'s groups from its `at`th on can take options with
    /// which each of their rows holds (`first`), taking the first such, by
    /// their order; refused past `MOST_TRIALS` options tried.
    fn first(&mut self, component: &[usize], at: usize) -> Result<bool, Error> {
        let Some(&g) = component.get(at) else {
            return Ok(true);
        };
        let kept = self.kept[g].clone();
        // Of each of its rows, the least and the most that it adds.
        let bounds: Vec<(usize, i128, i128, Vec<i128>)> = self.rows_of[g]
            .iter()
            .map(|&(j, i)| {
                let by = &self.meets[j].adds[i].1;
                let options: Vec<i128> = kept.iter().map(|&k| by[k]).collect();
                let least = options.iter().copied().min().unwrap_or(0);
                let most = options.iter().copied().max().unwrap_or(0);
                (j, least, most, options)
            })
            .collect();
        for (j, least, most, _) in &bounds {
            self.least[*j] -= least;
            self.most[*j] -= most;
        }
        for (n, &k) in kept.iter().enumerate() {
            self.tried += 1;
            if self.tried > MOST_TRIALS {
                return Err(Error::Refused(format!(
                    "the drawing's check of its decided point tried {MOST_TRIALS} options of the \
                     matched groups' sides and places that its coordinates leave open, without \
                     finding those with which every row holds or showing that none do: a limit \
                     of the check's, which proves nothing of the point"
                )));
            }
            for (j, _, _, options) in &bounds {
                self.sum[*j] += options[n];
            }
            if bounds.iter().all(|(j, ..)| self.holds(*j)) && self.first(component, at + 1)? {
                self.chosen[g] = k;
                return Ok(true);
            }
            for (j, _, _, options) in &bounds {
                self.sum[*j] -= options[n];
            }
        }
        for (j, least, most, _) in &bounds {
            self.least[*j] += least;
            self.most[*j] += most;
        }
        Ok(false)
    }
}

/// The terms of a + b: 2 a where they are one.
fn sum(a: &str, b: &str) -> Vec<(String, i64)> {
    if a == b {
        vec![(a.into(), 2)]
    } else {
        vec![(a.into(), 1), (b.into(), 1)]
    }
}

/// `distance` rounded up to the grid, in grid steps.
fn up(distance: i128, grid: i64) -> i128 {
    -floor_div_wide(-distance, i128::from(grid))
}

/// Whether `value` fits the 64 bits in which the solve holds a difference,
/// a bound or a coefficient, and the rules (the crate `tech`) take an int
/// (`in_64_bits`).
pub fn in_64_bits(value: i128) -> bool {
    i64::try_from(value).is_ok()
}

/// `value`, of 64 bits; panics past them, where a check has refused it.
fn narrow(value: i128) -> i64 {
    i64::try_from(value).expect("a value that its check holds in 64 bits")
}

/// The refusal of the difference `b - a >= value` of `reason` that the solve
/// would hold past its 64 bits, in `unit`.
fn difference_refused(a: &str, b: &str, value: i128, unit: &str, reason: &str) -> Error {
    Error::Refused(format!(
        "{reason}: {b} - {a} >= {value} {unit}, past the 64 bits in which the solve holds a \
         difference"
    ))
}

/// A row of the solve, its terms, bounds and words, refused where a
/// coefficient, its final sum by variable, or a bound passes the 64 bits
/// in which the solve holds a row, the first in its order, in its own
/// words: each row that the lowering makes is made so, where it makes it,
/// before anything holds or drops it.
pub fn row(
    terms: Vec<(String, i128)>,
    lower: i128,
    upper: Option<i128>,
    reason: &str,
    names: &[String],
    unit: &str,
    source: &str,
) -> Result<Row, Error> {
    for (name, k) in &terms {
        if !in_64_bits(*k) {
            return Err(Error::Refused(format!(
                "{reason}: {name}'s coefficient {k}, past the 64 bits in which the solve \
                 holds a row"
            )));
        }
    }
    // The native matrix has one coefficient per variable. Check its sum
    // after all terms, since intermediate sums may pass 64 bits and cancel.
    let mut summed: Ordered<&str, i128> = Ordered::new();
    for (name, k) in &terms {
        *summed.setdefault(name.as_str(), || 0) += k;
    }
    for (name, k) in summed.iter() {
        if !in_64_bits(*k) {
            return Err(Error::Refused(format!(
                "{reason}: {name}'s coefficient {k}, past the 64 bits in which the solve \
                 holds a row"
            )));
        }
    }
    for bound in std::iter::once(lower).chain(upper) {
        if !in_64_bits(bound) {
            return Err(Error::Refused(format!(
                "{reason}: a bound of {bound} grid steps, past the 64 bits in which the \
                 solve holds a row"
            )));
        }
    }
    Ok(Row {
        terms: terms.into_iter().map(|(n, k)| (n, narrow(k))).collect(),
        lower: narrow(lower),
        upper: upper.map(narrow),
        reason: reason.into(),
        names: names.to_vec(),
        unit: unit.into(),
        source: source.into(),
        enforcement: None,
    })
}

/// K, how many nm of wire a nm of the cell's box's height or width is
/// worth in the lengths' level of the lowering's objective, `K × (the
/// box's height + its width) + the wire length` (`LENGTHS_K`): the one
/// place that states it, as decisions/routing.md, "The lowering's
/// objective is lexicographic: ...", defines the level (the user's
/// decision of 2026-11-21, proposals/done/lowering_objective.md, Decided, 4).
pub const LENGTHS_K: i64 = 100;

/// The cell's box's edges, each by its side and its variable
/// (`CELL_BOX`), bottom, left, right and top, which graph_rows.rs's
/// `edges` holds at or beyond everything that the cell draws.
pub const CELL_BOX: [(&str, &str); 4] = [
    ("bottom", "$box.bottom"),
    ("left", "$box.left"),
    ("right", "$box.right"),
    ("top", "$box.top"),
];

/// b >= a + distance (`Constraints`), the pinned variables solved as the
/// origin at their values, the distances rounded up to the grid.
#[derive(Debug)]
pub struct Constraints<S: Solver + Clone> {
    pub grid: i64,
    pub pinned: BTreeMap<String, i64>,
    added: Vec<Added>,
    pub edges: Vec<Edge>,
    edge: HashMap<EdgeKey, usize>,
    pub variables: BTreeSet<String>,
    paths: HashMap<String, Ordered<String, i128>>,
    tied: Option<Tied<String>>,
    differences_checked: bool,
    potentials: Option<Vec<i128>>,
    sums: Vec<Row>,
    sum_ids: Vec<usize>,
    next_id: usize,
    /// The wire length's terms, each variable's coefficient.
    pub objective: Ordered<String, i64>,
    pub extent: Ordered<String, i64>,
    /// The cell's box's height and width, a term each of its edges'
    /// variables (`CELL_BOX`), right and top 1, left and bottom -1, which
    /// the lengths' level reads `LENGTHS_K` times (`lengths`); empty where
    /// the request has no box.
    pub cell_box: Ordered<String, i64>,
    pub ties: Vec<String>,
    /// The metric of the last `solve`, which `bound` asks and `settle`
    /// carries the work of.
    pub metric: Option<IntegerMetric<S>>,
    pub choices: Vec<Choice>,
    pub auxiliary: BTreeSet<String>,
    /// What each choice that rows of the solve's own hold chooses
    /// (`transient`), one for each, where its caller holds a choice so
    /// rather than by `one_of`, as a shape's place over a matched group's
    /// gates under equal coverage (`keep_off`): what a failure at a limit
    /// counts of them. `settle` drops them with those rows.
    pub row_choices: Vec<Chooses>,
    /// Where each shape that crosses a matched group's gates under equal
    /// coverage stands among its places, by the transient rows' variables
    /// (`Placing`), which `settle` drops with those rows.
    pub placings: Vec<Placing>,
    /// The solve's own variables that place no shape, each between the
    /// differences that bound it from the coordinates and in rows that ask
    /// it one way: the keep-off's crossings of a matched group's gates'
    /// edges (keep_off.rs's `kept_beyond`), each numbered as a pass makes
    /// it. A decision carries none of them, and the drawing's check stands
    /// each at the end of its range that its rows ask (`check`).
    pub slack: BTreeSet<String>,
    transient: Vec<usize>,
    determined: Vec<Determined>,
    solver: S,
}

type IndexedDifferences<'a> = (Vec<&'a String>, usize, Vec<(usize, usize, i64)>);

fn terms_of(map: &Ordered<String, i64>) -> Vec<(String, i64)> {
    map.iter().map(|(n, k)| (n.clone(), *k)).collect()
}

/// Whether `row` is a row of a binary (`weight`, `asked`): one with a term
/// of a binary's, or with an enforcement literal, whose variable is one.
fn of_binary(row: &Row) -> bool {
    row.enforcement.is_some() || row.terms.iter().any(|(n, _)| metric::binary(n))
}

impl<S: Solver + Clone> Constraints<S> {
    pub fn new(grid: i64, pinned: &[(&str, i64)], solver: S) -> Self {
        Constraints {
            grid,
            pinned: pinned.iter().map(|&(n, v)| (n.to_string(), v)).collect(),
            added: Vec::new(),
            edges: Vec::new(),
            edge: HashMap::new(),
            variables: BTreeSet::from(["$zero".to_string()]),
            paths: HashMap::new(),
            tied: None,
            differences_checked: false,
            potentials: None,
            sums: Vec::new(),
            sum_ids: Vec::new(),
            next_id: 0,
            objective: Ordered::new(),
            extent: Ordered::new(),
            cell_box: Ordered::new(),
            ties: Vec::new(),
            metric: None,
            choices: Vec::new(),
            auxiliary: BTreeSet::new(),
            row_choices: Vec::new(),
            placings: Vec::new(),
            slack: BTreeSet::new(),
            transient: Vec::new(),
            determined: Vec::new(),
            solver,
        }
    }

    /// What it was given, as given.
    pub fn added(&self) -> &[Added] {
        &self.added
    }

    /// Its rows other than differences, in their order.
    pub fn sums(&self) -> &[Row] {
        &self.sums
    }

    fn push_sum(&mut self, row: Row) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.sums.push(row);
        self.sum_ids.push(id);
        id
    }

    /// `b >= a + distance` (`add`), its distance rounded up to the grid;
    /// of two between the same variables the same way, the larger. Refused
    /// where the distance as the edge would hold it, past the pinned
    /// variables' values, passes its 64 bits, before it holds or drops it.
    /// The differences stay checked where the edge keeps them so
    /// (`keep_checked`), growing their paths while within budget; else they
    /// are found again when next asked.
    pub fn add(
        &mut self,
        a: &str,
        b: &str,
        distance: i128,
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        self.added.push(Added::Add {
            before: a.into(),
            after: b.into(),
            distance,
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        });
        let (given_a, given_b) = (a, b);
        let (mut a, mut b, mut distance) = (a, b, distance);
        if let Some(&at) = self.pinned.get(a) {
            a = "$zero";
            distance += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(b) {
            b = "$zero";
            distance -= i128::from(at);
        }
        // The distance as the edge holds it, refused past its 64 bits
        // before anything holds or drops it.
        let kept = up(distance, self.grid) * i128::from(self.grid);
        if !in_64_bits(kept) {
            return Err(difference_refused(given_a, given_b, kept, "nm", reason));
        }
        if a == b && distance <= 0 {
            return Ok(());
        }
        let held = narrow(kept);
        match self.edge.get(&PairRef(a, b) as &dyn PairKey) {
            Some(&i) if held <= self.edges[i].distance => {
                if !self.variables.contains(a) && self.variables.insert(a.to_string()) {
                    self.potentials = None;
                }
                if !self.variables.contains(b) && self.variables.insert(b.to_string()) {
                    self.potentials = None;
                }
                return Ok(());
            }
            Some(&i) => {
                if !self.variables.contains(a) {
                    self.variables.insert(a.to_string());
                }
                if !self.variables.contains(b) {
                    self.variables.insert(b.to_string());
                }
                self.edges[i] = Edge {
                    before: a.to_string(),
                    after: b.to_string(),
                    distance: held,
                    reason: reason.into(),
                    names: names.to_vec(),
                    source: source.into(),
                };
            }
            None => {
                if !self.variables.contains(a) {
                    self.variables.insert(a.to_string());
                }
                if !self.variables.contains(b) {
                    self.variables.insert(b.to_string());
                }
                let a_owned = a.to_string();
                let b_owned = b.to_string();
                self.edge
                    .insert(EdgeKey(a_owned.clone(), b_owned.clone()), self.edges.len());
                self.edges.push(Edge {
                    before: a_owned,
                    after: b_owned,
                    distance: held,
                    reason: reason.into(),
                    names: names.to_vec(),
                    source: source.into(),
                });
            }
        }
        self.paths.clear();
        self.potentials = None;
        self.keep_checked(a, b, held);
        Ok(())
    }

    /// Drops previously added `Added::Add` difference edges matching `drop`
    /// (`relax_edges`), rebuilds `edges` and `edge` from the remaining
    /// `Added::Add` entries, and invalidates cached shortest-path / potential
    /// state so widened bounds (such as overridden base-via `$room.*`/`$pad.*`
    /// edge bounds in `site_decide`) can replace tighter unconditional bounds.
    pub fn relax_edges(&mut self, drop: impl Fn(&str, &str, &str) -> bool) -> Result<(), Error> {
        let kept: Vec<Added> = self
            .added
            .drain(..)
            .filter(|a| match a {
                Added::Add {
                    before,
                    after,
                    reason,
                    ..
                } => !drop(before, after, reason),
                _ => true,
            })
            .collect();
        self.edges.clear();
        self.edge.clear();
        self.paths.clear();
        self.tied = None;
        self.differences_checked = false;
        self.potentials = None;
        self.metric = None;
        for item in kept {
            if let Added::Add {
                before,
                after,
                distance,
                reason,
                names,
                source,
            } = item
            {
                self.add(&before, &after, distance, &reason, &names, &source)?;
            } else {
                self.added.push(item);
            }
        }
        Ok(())
    }

    /// Updates `self.differences_checked` and `self.tied` after adding or
    /// strengthening `b >= a + distance` (`keep_checked`): where the
    /// differences were checked and tied before it, the edge back from `b` to
    /// `a`, if any, and it add up to less than nothing (making no new tie),
    /// and the longest path back from `b` to `a` (asked once via
    /// `Tied::distance_once`) and it add up to no more than nothing, no
    /// positive cycle was closed. Feasibility (`differences_checked`) is then
    /// preserved even if `Tied::grow` exhausts its cache-maintenance budget;
    /// in that case only `self.tied` is dropped so the next query rebuilds
    /// classes without re-running a full Bellman-Ford check. Otherwise both
    /// are cleared so the check and classes are found again when next asked.
    fn keep_checked(&mut self, a: &str, b: &str, distance: i64) {
        if !self.differences_checked {
            self.tied = None;
            return;
        }
        let back_edge = self
            .edge
            .get(&PairRef(b, a) as &dyn PairKey)
            .map(|&k| i128::from(self.edges[k].distance));
        if back_edge.is_some_and(|back| back + i128::from(distance) >= 0) {
            self.tied = None;
            self.differences_checked = false;
            return;
        }
        let Some(tied) = self.tied.as_mut() else {
            self.differences_checked = false;
            return;
        };
        match tied.distance_once(b, a, anchored(a)) {
            DistanceOnce::BudgetExhausted => {
                self.tied = None;
                self.differences_checked = false;
                return;
            }
            DistanceOnce::Found(back) if back + i128::from(distance) > 0 => {
                self.tied = None;
                self.differences_checked = false;
                return;
            }
            DistanceOnce::Found(_) | DistanceOnce::Unreachable => {}
        }
        if !tied.grow(a, b, distance) {
            self.tied = None;
        }
    }

    /// `a = b` (`equal`), two differences, each refused as `add` refuses it.
    pub fn equal(
        &mut self,
        a: &str,
        b: &str,
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        self.add(a, b, 0, reason, names, source)?;
        self.add(b, a, 0, reason, names, source)
    }

    /// `a + b = total`, plus each of `rows` once for each time that it is
    /// named (`reflected`), the total exact; its row refused as `row`
    /// refuses it, before its grid is checked.
    #[allow(clippy::too_many_arguments)]
    pub fn reflected(
        &mut self,
        a: &str,
        b: &str,
        total: i128,
        reason: &str,
        names: &[String],
        rows: &[String],
        source: &str,
    ) -> Result<(), Error> {
        self.added.push(Added::Reflected {
            a: a.into(),
            b: b.into(),
            total,
            reason: reason.into(),
            names: names.to_vec(),
            rows: rows.to_vec(),
            source: source.into(),
        });
        let mut total = total;
        let mut free: Ordered<String, i128> = Ordered::new();
        for name in [a, b] {
            if let Some(&at) = self.pinned.get(name) {
                total -= i128::from(at);
            } else {
                let was = free.get(name).copied().unwrap_or(0);
                free.insert(name.to_string(), was + 1);
            }
        }
        let mut rows_unpinned = false;
        for row in rows {
            if let Some(&at) = self.pinned.get(row) {
                total += i128::from(at);
            } else {
                rows_unpinned = true;
                let was = free.get(row).copied().unwrap_or(0);
                free.insert(row.clone(), was - 1);
            }
        }
        let terms: Vec<(String, i128)> = free
            .iter()
            .filter(|(_, c)| **c != 0)
            .map(|(n, &c)| (n.clone(), c))
            .collect();
        let grid = i128::from(self.grid);
        let units = floor_div_wide(total, grid);
        let made = row(terms, units, Some(units), reason, names, "", source)?;
        if total % grid != 0 {
            return Err(Error::held(Held::ReflectionGrid, reason));
        }
        if made.terms.is_empty() {
            if total != 0 {
                self.push_sum(made);
            }
            return Ok(());
        }
        self.variables
            .extend(made.terms.iter().map(|(n, _)| n.clone()));
        if a == b && !self.pinned.contains_key(a) && !rows_unpinned && units % 2 != 0 {
            return Err(Error::held(Held::OwnImage, reason));
        }
        self.push_sum(made);
        Ok(())
    }

    /// The sum of `terms` is `total` nm, a pinned variable at its value
    /// (`summed`), the total exact; its row refused as `row` refuses it,
    /// before its grid is checked.
    pub fn summed(
        &mut self,
        terms: &[(String, i64)],
        total: i128,
        reason: &str,
        names: &[String],
    ) -> Result<(), Error> {
        self.summed_sourced(terms, total, reason, names, "")
    }

    /// [`Self::summed`] carrying a row `source` (such as a correspondence name)
    /// for conflict attribution.
    pub fn summed_sourced(
        &mut self,
        terms: &[(String, i64)],
        total: i128,
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        self.added.push(Added::Summed {
            terms: terms.to_vec(),
            total,
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        });
        let mut total = total;
        let mut free: Ordered<String, i128> = Ordered::new();
        for (name, coefficient) in terms {
            if let Some(&at) = self.pinned.get(name) {
                total -= i128::from(*coefficient) * i128::from(at);
            } else {
                let was = free.get(name).copied().unwrap_or(0);
                free.insert(name.clone(), was + i128::from(*coefficient));
            }
        }
        let kept: Vec<(String, i128)> = free
            .iter()
            .filter(|(_, c)| **c != 0)
            .map(|(n, &c)| (n.clone(), c))
            .collect();
        let grid = i128::from(self.grid);
        let units = floor_div_wide(total, grid);
        let made = row(kept, units, Some(units), reason, names, "", source)?;
        if total % grid != 0 {
            return Err(Error::held(Held::OffGrid, reason));
        }
        if made.terms.is_empty() {
            if total != 0 {
                // Record the unsatisfied constant equality in `sums` rather
                // than aborting eagerly, matching `add`, `one_of`, and
                // `enforced`: `freed` can still replay `self.added` when
                // temporarily pinned offsets are released, while solving or
                // checking while still pinned reports a certified conflict.
                self.push_sum(made);
            }
            return Ok(());
        }
        self.variables
            .extend(made.terms.iter().map(|(n, _)| n.clone()));
        self.push_sum(made);
        Ok(())
    }

    /// `a` and `b` reflected about `centre`, a variable itself
    /// (`reflected_about`).
    pub fn reflected_about(
        &mut self,
        a: &str,
        b: &str,
        centre: &str,
        reason: &str,
        names: &[String],
        source: &str,
    ) {
        self.added.push(Added::ReflectedAbout {
            a: a.into(),
            b: b.into(),
            centre: centre.into(),
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        });
        for n in [a, b, centre] {
            if self.variables.insert(n.into()) {
                self.potentials = None;
            }
        }
        let mut terms = sum(a, b);
        terms.push((centre.into(), -2));
        self.push_sum(Row {
            terms,
            lower: 0,
            upper: Some(0),
            reason: reason.into(),
            names: names.to_vec(),
            unit: String::new(),
            source: source.into(),
            enforcement: None,
        });
    }

    /// At least one of `options`, each differences that hold together, as
    /// a binary for each option (`one_of`), a choice of what `chooses`
    /// says: those that the pinned variables decide left out, a choice of
    /// one its differences, and of none a row that nothing meets. With
    /// `left`, only those of the options. The binaries of the options
    /// stated, none where one option or none is left. Each difference, in
    /// grid units as the choice holds it, refused past its 64 bits before it
    /// holds or drops it, and each row as `row` refuses it.
    #[allow(clippy::too_many_arguments)]
    pub fn one_of(
        &mut self,
        name: &str,
        chooses: Chooses,
        options: &[Vec<Wide>],
        reason: &str,
        names: &[String],
        big: i128,
        left: Option<&[usize]>,
    ) -> Result<Vec<String>, Error> {
        self.added.push(Added::OneOf {
            name: name.into(),
            chooses,
            options: options.to_vec(),
            reason: reason.into(),
            names: names.to_vec(),
            big,
        });
        let given: Vec<&Vec<Wide>> = match left {
            Some(left) => left.iter().map(|&i| &options[i]).collect(),
            None => options.iter().collect(),
        };
        let mut kept: Vec<Vec<Difference>> = Vec::new();
        'options: for option in given {
            let mut held: Vec<Difference> = Vec::new();
            for d in option {
                let (mut a, mut b, mut distance) = (d.before.clone(), d.after.clone(), d.distance);
                if let Some(&at) = self.pinned.get(&a) {
                    a = "$zero".into();
                    distance += i128::from(at);
                }
                if let Some(&at) = self.pinned.get(&b) {
                    b = "$zero".into();
                    distance -= i128::from(at);
                }
                let units = up(distance, self.grid);
                // In grid units, as the choice holds it, refused past its 64
                // bits before anything holds or drops it.
                if !in_64_bits(units) {
                    return Err(difference_refused(
                        &d.before,
                        &d.after,
                        units,
                        "grid steps",
                        &d.reason,
                    ));
                }
                if a == b {
                    if units > 0 {
                        // This option fails wherever the point is.
                        continue 'options;
                    }
                    continue;
                }
                held.push(Difference {
                    before: a,
                    after: b,
                    distance: narrow(units),
                    reason: d.reason.clone(),
                    names: d.names.clone(),
                });
            }
            if held.is_empty() {
                // This option holds wherever the point is.
                return Ok(Vec::new());
            }
            kept.push(held);
        }
        if kept.len() == 1 {
            for d in &kept[0] {
                self.add(
                    &d.before,
                    &d.after,
                    i128::from(d.distance) * i128::from(self.grid),
                    &d.reason,
                    &d.names,
                    "",
                )?;
            }
            return Ok(Vec::new());
        }
        if kept.is_empty() {
            self.push_sum(Row {
                terms: Vec::new(),
                lower: 1,
                upper: None,
                reason: format!("{reason}: none of its options can hold"),
                names: names.to_vec(),
                unit: String::new(),
                source: String::new(),
                enforcement: None,
            });
            return Ok(Vec::new());
        }
        let units = up(big, self.grid);
        let mut rows: Vec<Row> = Vec::new();
        let mut binaries: Vec<String> = Vec::new();
        for (k, option) in kept.iter().enumerate() {
            let binary = format!("{CHOICE}{name}.{k}");
            binaries.push(binary.clone());
            for d in option {
                rows.push(row(
                    vec![
                        (d.after.clone(), 1),
                        (d.before.clone(), -1),
                        (binary.clone(), -units),
                    ],
                    i128::from(d.distance) - units,
                    None,
                    &d.reason,
                    &d.names,
                    "",
                    "",
                )?);
            }
        }
        rows.push(Row {
            terms: binaries.iter().map(|b| (b.clone(), 1)).collect(),
            lower: 1,
            upper: None,
            reason: reason.into(),
            names: names.to_vec(),
            unit: String::new(),
            source: String::new(),
            enforcement: None,
        });
        for row in &rows {
            self.variables
                .extend(row.terms.iter().map(|(n, _)| n.clone()));
        }
        let ids: Vec<usize> = rows.into_iter().map(|r| self.push_sum(r)).collect();
        self.choices.push(Choice {
            chooses,
            options: kept.into_iter().zip(binaries.iter().cloned()).collect(),
            rows: ids,
        });
        Ok(binaries)
    }

    /// Rows of the solve's alone, over `auxiliary` variables of their own,
    /// which `settle` drops with the choices (`transient`): their ids, for
    /// `release`. Each row is of 64 bits already, as [`row`] made it, which
    /// refused one past them where the lowering made it; a row may have an
    /// enforcement literal, its variable a binary's (`metric::binary`), as
    /// the native solver checks.
    pub fn transient(
        &mut self,
        rows: Vec<Row>,
        auxiliary: &[String],
        determined: &[Determined],
    ) -> Vec<usize> {
        let mut ids = Vec::new();
        for row in rows {
            self.variables
                .extend(row.terms.iter().map(|(n, _)| n.clone()));
            self.variables
                .extend(row.enforcement.iter().map(|(n, _)| n.clone()));
            ids.push(self.push_sum(row));
        }
        self.auxiliary.extend(auxiliary.iter().cloned());
        self.transient.extend(&ids);
        self.determined.extend(determined.iter().cloned());
        ids
    }

    /// `lower <= terms <= upper` in nm, no upper where None, where the
    /// binary `enforcement.0` is 1, or 0 where `enforcement.1`, and nothing
    /// where it isn't (`enforced`; proposals/done/lowering_construction_choices.md,
    /// "Conditional encoding: ..."): one row of the solve with that
    /// enforcement literal, never a difference, so that the differences, their
    /// longest paths and every proof that they give hold whatever the literal
    /// is. A bound of one variable, a difference and an equality are each such
    /// a row, as `!b => x = 0` pins `x` where the binary `b` is 0. Each pinned
    /// variable stands at its value; the terms of one variable are added up,
    /// those that cancel left out; and the row holds its terms in grid steps,
    /// its lower bound rounded up to the grid and its upper down, so that a
    /// bound holds where it can on the grid and an equality off it holds only
    /// where its literal is false. A row whose terms all cancel is none where
    /// its bounds hold 0, and else a row of no terms, which holds only where
    /// its literal is false. Refused as `row` refuses it; and a fault of the
    /// lowering's own, which no request can give, where the literal's variable
    /// isn't a binary's (`metric::binary`), whose bounds are 0 and 1 in the
    /// solve, or is pinned.
    #[allow(clippy::too_many_arguments)]
    pub fn enforced(
        &mut self,
        terms: &[(String, i64)],
        lower: i128,
        upper: Option<i128>,
        enforcement: (&str, bool),
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        let (variable, negated) = enforcement;
        let transient = self
            .choices
            .iter()
            .flat_map(|c| c.options.iter().map(|(_, b)| b.as_str()))
            .chain(self.auxiliary.iter().map(String::as_str))
            .any(|b| b == variable);
        if !metric::binary(variable) || self.pinned.contains_key(variable) || transient {
            return Err(Error::Fault(format!(
                "{reason}: a row enforced by {variable}, which isn't an open binary's: a fault \
                 of the lowering's own, not of the request"
            )));
        }
        self.added.push(Added::Enforced {
            terms: terms.to_vec(),
            lower,
            upper,
            enforcement: (variable.into(), negated),
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        });
        let zero = BigInt::from(0);
        let mut lower_big = BigInt::from(lower);
        let mut upper_big = upper.map(BigInt::from);
        let mut free: Ordered<String, BigInt> = Ordered::new();
        for (name, coefficient) in terms {
            if let Some(&at) = self.pinned.get(name) {
                let part = BigInt::from(*coefficient) * BigInt::from(at);
                lower_big -= &part;
                if let Some(u) = upper_big.as_mut() {
                    *u -= &part;
                }
            } else {
                *free.setdefault(name.clone(), || BigInt::from(0)) += BigInt::from(*coefficient);
            }
        }
        let kept_big: Vec<(String, BigInt)> = free
            .iter()
            .filter(|(_, c)| *c != &zero)
            .map(|(n, c)| (n.clone(), c.clone()))
            .collect();
        let grid = BigInt::from(self.grid);
        let floor_div_big = |a: &BigInt| -> BigInt {
            let q = a / &grid;
            let r = a % &grid;
            if r != zero && r.sign() == num_bigint::Sign::Minus {
                q - 1
            } else {
                q
            }
        };
        let least_big = -floor_div_big(&-lower_big);
        let most_big = upper_big.as_ref().map(&floor_div_big);
        if kept_big.is_empty() && least_big <= zero && most_big.as_ref().is_none_or(|m| m >= &zero)
        {
            return Ok(());
        }
        let mut kept: Vec<(String, i128)> = Vec::with_capacity(kept_big.len());
        for (name, k) in kept_big {
            let wide = i128::try_from(&k).map_err(|_| {
                Error::Refused(format!(
                    "{reason}: {name}'s coefficient {k}, past the 64 bits in which the solve \
                     holds a row"
                ))
            })?;
            kept.push((name, wide));
        }
        let bound_wide = |b: &BigInt| -> Result<i128, Error> {
            i128::try_from(b).map_err(|_| {
                Error::Refused(format!(
                    "{reason}: a bound of {b} grid steps, past the 64 bits in which the solve \
                     holds a row"
                ))
            })
        };
        let least = bound_wide(&least_big)?;
        let most = most_big.as_ref().map(bound_wide).transpose()?;
        let made =
            row(kept, least, most, reason, names, "", source)?.with_enforcement(variable, negated);
        for name in made.terms.iter().map(|(n, _)| n.as_str()).chain([variable]) {
            if self.variables.insert(name.into()) {
                self.potentials = None;
            }
        }
        self.push_sum(made);
        Ok(())
    }

    /// Its differences alone, with its pins, grid and variables, a model of
    /// their own that answers bounds (`copy_of_differences`): frozen as
    /// they stand, whatever rows this one is given later, so that a pass
    /// that holds rows of the solve's own reads the bounds that hold
    /// wherever those rows are taken (proposals/done/lowering_construction
    /// _choices.md, "Sound pre-solve pruning + exact CP-SAT enforcement").
    pub fn copy_of_differences(&self) -> Constraints<S> {
        let pinned: Vec<(&str, i64)> = self.pinned.iter().map(|(n, &v)| (n.as_str(), v)).collect();
        let mut copy = Constraints::new(self.grid, &pinned, self.solver.clone());
        copy.variables = self.variables.clone();
        for e in &self.edges {
            copy.edge
                .insert(EdgeKey(e.before.clone(), e.after.clone()), copy.edges.len());
            copy.edges.push(e.clone());
        }
        copy
    }

    /// `made`, a row of the solve's in grid steps as [`row`] made it,
    /// held always, or only where its enforcement literal holds
    /// (`add_row`): a construction site's own row, its one-hot, its images'
    /// and its guarded rows (proposals/done/lowering_construction_choices.md,
    /// "Conditional encoding: ..."), which `settle` keeps, as it keeps any
    /// row that it isn't given to drop.
    pub fn add_row(&mut self, made: Row) {
        for name in made
            .terms
            .iter()
            .map(|(n, _)| n.as_str())
            .chain(made.enforcement.iter().map(|(n, _)| n.as_str()))
        {
            if self.variables.insert(name.into()) {
                self.potentials = None;
            }
        }
        self.push_sum(made);
    }

    /// `b >= a + distance` where `enforcement` holds (`add_enforced`), as
    /// `add` holds it always: an enforced row (`enforced`), never a
    /// difference.
    #[allow(clippy::too_many_arguments)]
    pub fn add_enforced(
        &mut self,
        a: &str,
        b: &str,
        distance: i128,
        enforcement: (&str, bool),
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        let terms = [(b.to_string(), 1), (a.to_string(), -1)];
        self.enforced(&terms, distance, None, enforcement, reason, names, source)
    }

    /// `a = b` where `enforcement` holds (`equal_enforced`), as `equal`
    /// holds it always: one enforced row (`enforced`).
    pub fn equal_enforced(
        &mut self,
        a: &str,
        b: &str,
        enforcement: (&str, bool),
        reason: &str,
        names: &[String],
        source: &str,
    ) -> Result<(), Error> {
        let terms = [(b.to_string(), 1), (a.to_string(), -1)];
        self.enforced(&terms, 0, Some(0), enforcement, reason, names, source)
    }

    /// Whether the differences prove `b >= a + distance` (`holds`), exact.
    pub fn holds(&mut self, a: &str, b: &str, distance: i128) -> Result<bool, Error> {
        let (low, _) = self.between(a, b)?;
        Ok(low.is_some_and(|low| low >= distance))
    }

    /// `b >= a + distance` as the edges state it (`unpinned`), the
    /// distance in grid units, exact.
    pub fn unpinned(&self, a: &str, b: &str, distance: i128) -> (String, String, i128) {
        let (a, b, units) = self.unpinned_refs(a, b, distance);
        (a.to_string(), b.to_string(), units)
    }

    /// Borrowed variant of [`Self::unpinned`] avoiding `String` allocations.
    pub fn unpinned_refs<'a>(
        &self,
        a: &'a str,
        b: &'a str,
        distance: i128,
    ) -> (&'a str, &'a str, i128) {
        let (mut a, mut b, mut distance) = (a, b, distance);
        if let Some(&at) = self.pinned.get(a) {
            a = "$zero";
            distance += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(b) {
            b = "$zero";
            distance -= i128::from(at);
        }
        (a, b, up(distance, self.grid))
    }

    /// The edges of a longest path of differences from `start` to `end`, in
    /// order; empty where none leads there (`path`).
    pub fn path(&mut self, start: &str, end: &str) -> Result<Vec<Edge>, Error> {
        self.check_differences()?;
        let mut out: Ordered<&str, Vec<usize>> = Ordered::new();
        for (k, e) in self.edges.iter().enumerate() {
            out.setdefault(e.before.as_str(), Vec::new).push(k);
        }
        let mut found: HashMap<&str, i128> = HashMap::from([(start, 0)]);
        let mut parent: HashMap<&str, usize> = HashMap::new();
        let mut queue = std::collections::VecDeque::from([start]);
        let mut queued: BTreeSet<&str> = BTreeSet::from([start]);
        while let Some(before) = queue.pop_front() {
            queued.remove(before);
            for &k in out.get(&before).map(Vec::as_slice).unwrap_or(&[]) {
                let e = &self.edges[k];
                let length = found[before] + i128::from(e.distance);
                if found.get(e.after.as_str()).copied().unwrap_or(length - 1) < length {
                    found.insert(&e.after, length);
                    parent.insert(&e.after, k);
                    if queued.insert(&e.after) {
                        queue.push_back(&e.after);
                    }
                }
            }
        }
        if !found.contains_key(end) {
            return Ok(Vec::new());
        }
        let mut edges = Vec::new();
        let mut at = end;
        while at != start {
            let e = &self.edges[parent[at]];
            edges.push(e.clone());
            at = &e.before;
        }
        edges.reverse();
        Ok(edges)
    }

    /// `b - a` as the edges name its variables (`apart`): `a` and `b`, a
    /// pinned one the origin, and by how much `b - a` is less than the
    /// difference of the two, the pinned values', exact.
    pub fn apart(&self, a: &str, b: &str) -> (String, String, i128) {
        let (a, b, offset) = self.apart_refs(a, b);
        (a.to_string(), b.to_string(), offset)
    }

    /// Borrowed variant of [`Self::apart`] avoiding `String` allocations.
    pub fn apart_refs<'a>(&self, a: &'a str, b: &'a str) -> (&'a str, &'a str, i128) {
        let (mut a, mut b, mut offset) = (a, b, 0_i128);
        if let Some(&at) = self.pinned.get(a) {
            a = "$zero";
            offset += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(b) {
            b = "$zero";
            offset -= i128::from(at);
        }
        (a, b, offset)
    }

    /// The least and the greatest that the differences let `b - a` be
    /// (`between`), exact.
    pub fn between(&mut self, a: &str, b: &str) -> Result<(Option<i128>, Option<i128>), Error> {
        let (a, b, offset) = self.apart_refs(a, b);
        if a == b {
            return Ok((Some(-offset), Some(-offset)));
        }
        let low = self.distance(a, b)?;
        let high = self.distance(b, a)?;
        Ok((low.map(|l| l - offset), high.map(|h| -h - offset)))
    }

    /// The greatest that the differences let `b - a` be (`most`), exact:
    /// `between`'s upper bound alone, the longest path from `b` to `a`,
    /// without the path from `a` to `b` that its lower bound would take.
    pub fn most(&mut self, a: &str, b: &str) -> Result<Option<i128>, Error> {
        let (a, b, offset) = self.apart_refs(a, b);
        if a == b {
            return Ok(Some(-offset));
        }
        Ok(self.distance(b, a)?.map(|h| -h - offset))
    }

    /// The choices that the solve made, each replaced by the first of its
    /// options that `coordinates` stand in, and the transient rows dropped;
    /// the coordinates without the binaries (`settle`). The next metric
    /// carries on the work of the last. Each held difference is refused as
    /// `add` refuses it.
    pub fn settle(&mut self, coordinates: &[(String, i128)]) -> Result<Vec<(String, i128)>, Error> {
        if self.choices.is_empty() && self.transient.is_empty() {
            return Ok(coordinates.to_vec());
        }
        let at: HashMap<&str, i128> = coordinates.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let mut rows: BTreeSet<usize> = self
            .choices
            .iter()
            .flat_map(|c| c.rows.iter().copied())
            .collect();
        rows.extend(&self.transient);
        let mut binaries: BTreeSet<String> = self
            .choices
            .iter()
            .flat_map(|c| c.options.iter().map(|(_, b)| b.clone()))
            .collect();
        binaries.extend(self.auxiliary.iter().cloned());
        for (row, id) in self.sums.iter().zip(&self.sum_ids) {
            if !rows.contains(id)
                && let Some((variable, _)) = &row.enforcement
                && binaries.contains(variable)
            {
                return Err(Error::Fault(format!(
                    "{}: a permanent row is enforced by {variable}, which settle removes with its \
                     choices: a fault of the lowering's own, not of the request",
                    row.reason
                )));
            }
        }
        let mut held: Vec<Difference> = Vec::new();
        for choice in &self.choices {
            let stood = choice.options.iter().find(|(option, _)| {
                option.iter().all(|d| {
                    at[d.after.as_str()] - at[d.before.as_str()]
                        >= i128::from(d.distance) * i128::from(self.grid)
                })
            });
            match stood {
                Some((option, _)) => held.extend(option.iter().cloned()),
                None => {
                    let last = choice.rows.last().expect("a choice's rows");
                    let place = self
                        .sum_ids
                        .iter()
                        .position(|i| i == last)
                        .expect("its row");
                    return Err(Error::Fault(format!(
                        "the metric solve's point stands in none of the options of {}, \
                         though it meets every row: a fault of the solver, not \
                         contradictory geometry",
                        self.sums[place].reason
                    )));
                }
            }
        }
        self.choices.clear();
        self.transient.clear();
        self.determined.clear();
        self.auxiliary.clear();
        self.row_choices.clear();
        self.placings.clear();
        self.retain_sums(|id| !rows.contains(&id));
        for b in &binaries {
            if self.variables.remove(b) {
                self.potentials = None;
            }
        }
        for d in &held {
            self.add(
                &d.before,
                &d.after,
                i128::from(d.distance) * i128::from(self.grid),
                &d.reason,
                &d.names,
                "",
            )?;
        }
        // The budget is the solve's, across the metrics that settling its
        // choices makes: the next carries on the work of the last, and what
        // each kind of its calls spent, which a failure at a limit names.
        let (work, spent) = self
            .metric
            .take()
            .map_or((0.0, Vec::new()), |old| (old.work, old.spent));
        self.metric = if !self.sums.is_empty() || !self.extent.is_empty() {
            Some(self.carrying(work, spent))
        } else {
            None
        };
        Ok(coordinates
            .iter()
            .filter(|(n, _)| !binaries.contains(n))
            .cloned()
            .collect())
    }

    fn retain_sums(&mut self, keep: impl Fn(usize) -> bool) {
        let (mut sums, mut ids) = (Vec::new(), Vec::new());
        for (row, id) in self.sums.drain(..).zip(self.sum_ids.drain(..)) {
            if keep(id) {
                sums.push(row);
                ids.push(id);
            }
        }
        self.sums = sums;
        self.sum_ids = ids;
    }

    /// The lengths' level's terms (`lengths`): the wire length's, and
    /// `LENGTHS_K` times the cell's box's height and width, `K × (the box's
    /// height + its width) + the wire length` (decisions/routing.md, "The
    /// lowering's objective is lexicographic: ..."), each variable once, in
    /// the wire length's order and then the box's.
    pub fn lengths(&self) -> Vec<(String, i64)> {
        let mut terms = self.objective.clone();
        for (name, k) in self.cell_box.iter() {
            let weighted = k.checked_mul(LENGTHS_K).expect("a box's term times K");
            let summed = terms.get(name.as_str()).copied().unwrap_or(0) + weighted;
            terms.insert(name.clone(), summed);
        }
        terms_of(&terms)
    }

    /// The point at which the metric solve decides `ties`: `levels`, the
    /// objective, the extent and `preference`, then `ties` in turn
    /// (`decide`), each coordinate exact. Where `whole`, a decide pass's
    /// solve, the objective is the lengths' level (`lengths`), and the
    /// coordinates' ties follow, as `solve` breaks them: in the graph's
    /// order (`ties`, its own), then the rest by name, each as low as it
    /// can be, so that every variable's value is the solve's but the
    /// binaries' and the solve's own variables' that place a coordinate,
    /// which no tie breaks; else, the single-cut pass's first solve, the
    /// wire length alone.
    pub fn decide(
        &mut self,
        levels: &[(String, Vec<(String, i64)>)],
        preference: &[(String, i64)],
        ties: &[String],
        whole: bool,
    ) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        let objective = if whole {
            self.lengths()
        } else {
            terms_of(&self.objective)
        };
        let extent = terms_of(&self.extent);
        let mut ties = ties.to_vec();
        if whole {
            ties.extend(self.ties.iter().cloned());
        }
        let solved = self.metric_of().solve(
            &objective,
            Some(&extent),
            &ties,
            whole,
            true,
            levels,
            Some(preference),
        )?;
        Ok(self.scaled(solved))
    }

    /// The values that `point` gives each variable, a decide pass's point,
    /// the value of each of its coordinates in nm by its variable's name,
    /// checked against every row in exact integers (`check`): the drawing's
    /// check (docs/proposals/done/lowering_objective.md, "The drawing request
    /// draws the decided point"), which minimises nothing, breaks no tie and
    /// calls no solver. Each coordinate's value is the point's; each of the
    /// solve's own variables that place no shape, a crossing (`slack`), at
    /// the end of its range that its rows ask (`asked`), its edge, but where
    /// an option of a choice that holds takes it; each variable of a placing
    /// what the coordinates make it (`Placing::options`); and each choice's
    /// binary 1 where the values hold its option's differences, else 0, the
    /// weakest that its rows ask. Where the coordinates leave several, of a
    /// choice's options that hold, the least deep first by the rows' weights
    /// (`weight`), or of a placing's places, as a shape at the end of one and
    /// the start of the next, the first options with which every row holds,
    /// by a complete search (`held`), refused past `MOST_TRIALS` options
    /// tried, a limit of the check's that proves nothing of the point. A
    /// coordinate that the point lacks or gives off the grid, a variable of
    /// the solve's own that the coordinates don't determine, and a row that the point
    /// breaks are each a fault of the lowering's model, which names it: the
    /// decide pass's model held otherwise what the drawing's holds. An enforced
    /// row referencing a `slack` variable is also a fault here: the drawing's
    /// check reconstructs slack only from unconditional difference bounds and
    /// plain sum rows (draw passes run after materialization, with no enforced
    /// rows). The
    /// values in the order of the variables, by name, as `solve` gives them:
    /// a coordinate's in nm, the solve's own in grid steps times the grid.
    pub fn check(&mut self, point: &Ordered<String, i64>) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        let grid = i128::from(self.grid);
        let mut own: BTreeSet<&str> = self
            .choices
            .iter()
            .flat_map(|c| c.options.iter().map(|(_, b)| b.as_str()))
            .collect();
        own.extend(self.auxiliary.iter().map(String::as_str));
        // Each coordinate in nm, each of the solve's own in grid steps.
        let mut at: HashMap<&str, i128> = HashMap::from([("$zero", 0)]);
        for v in &self.variables {
            if v == "$zero" || own.contains(v.as_str()) || self.slack.contains(v) {
                continue;
            }
            let Some(&value) = point.get(v.as_str()) else {
                return Err(Error::Fault(format!(
                    "the decision gives no value of {v}, a variable of the drawing's model: the \
                     decide pass's model has none, a fault of the lowering's model, not of the \
                     request"
                )));
            };
            let value = i128::from(value);
            if value.rem_euclid(grid) != 0 {
                return Err(Error::Fault(format!(
                    "the decision gives {v} at {value} nm, off the {grid} nm grid on which the \
                     solve stands it: a fault of the lowering's, not of the request"
                )));
            }
            if metric::binary(v) && value != 0 && value != grid {
                return Err(Error::Fault(format!(
                    "the decision gives {v} at {value} nm, not 0 or {grid} nm for a binary: a \
                     fault of the lowering's, not of the request"
                )));
            }
            at.insert(v.as_str(), value);
        }
        // Each of the solve's own variables that place no shape, a
        // crossing, at the end of the range that its differences give it,
        // the coordinates fixed, that its rows ask (`asked`): its edge, as a
        // crossing's budget asks it no deeper than it must stand, a crossing
        // of an option that a choice doesn't take there.
        let edges: Vec<(&str, &str, i128)> = self
            .edges
            .iter()
            .map(|e| (e.before.as_str(), e.after.as_str(), i128::from(e.distance)))
            .collect();
        let slack: Vec<&str> = self
            .slack
            .iter()
            .filter(|v| self.variables.contains(*v))
            .map(String::as_str)
            .collect();
        if !slack.is_empty() {
            for row in &self.sums {
                if row.enforcement.is_some()
                    && row
                        .terms
                        .iter()
                        .any(|(n, k)| *k != 0 && self.slack.contains(n.as_str()))
                {
                    return Err(Error::Fault(format!(
                        "{}: check does not reconstruct a slack variable constrained by an \
                         enforced row: a fault of the lowering's own, not of the request",
                        row.reason
                    )));
                }
            }
        }
        for &v in &slack {
            let (low, high) = range_of(v, &edges, &at);
            at.insert(v, self.asked(v, low, high));
        }
        // The groups of the solve's own variables that the coordinates leave
        // to choose among, each option assigning every variable of its group:
        // of each choice whose options hold a crossing, each option that
        // holds, its crossings at the end that their rows ask of the range
        // that its differences leave them, the choice's other crossings at
        // their edges and its binaries as its options then hold, the least
        // deep first, by the weights of the rows that ask them (`weight`); and
        // of each placing, each place that holds its shape
        // (`Placing::options`), one that stands in none all 0, whose rows
        // then say so. A choice of no crossing, or none of whose options
        // holds, takes its binaries as the coordinates hold its options.
        let holds = |option: &[Difference], at: &HashMap<&str, i128>| {
            option.iter().all(|d| {
                at[d.after.as_str()] - at[d.before.as_str()] >= i128::from(d.distance) * grid
            })
        };
        let mut groups: Vec<Vec<Vec<(&str, i128)>>> = Vec::new();
        let mut grouped: BTreeSet<usize> = BTreeSet::new();
        if !slack.is_empty() {
            for (c, choice) in self.choices.iter().enumerate() {
                let meets = |option: &[Difference], v: &str| {
                    option.iter().any(|d| d.before == v || d.after == v)
                };
                let crossed: Vec<&str> = slack
                    .iter()
                    .copied()
                    .filter(|v| choice.options.iter().any(|(o, _)| meets(o, v)))
                    .collect();
                if crossed.is_empty() {
                    continue;
                }
                let mut holding: Vec<(i128, Vec<(&str, i128)>)> = Vec::new();
                for (option, _) in &choice.options {
                    let mut bounds = edges.clone();
                    bounds.extend(option.iter().map(|d| {
                        (
                            d.before.as_str(),
                            d.after.as_str(),
                            i128::from(d.distance) * grid,
                        )
                    }));
                    let mut trial = at.clone();
                    let mut depth = 0;
                    for &v in crossed.iter().filter(|v| meets(option, v)) {
                        let (low, high) = range_of(v, &bounds, &at);
                        let x = self.asked(v, low, high);
                        depth += self.weight(v) * (x - at[v]).abs();
                        trial.insert(v, x);
                    }
                    if !holds(option, &trial) {
                        continue;
                    }
                    let mut values: Vec<(&str, i128)> =
                        crossed.iter().map(|v| (*v, trial[v])).collect();
                    for (o, binary) in &choice.options {
                        values.push((binary.as_str(), i128::from(holds(o, &trial))));
                    }
                    holding.push((depth, values));
                }
                if !holding.is_empty() {
                    // Stable: options as deep in their order.
                    holding.sort_by_key(|(depth, _)| *depth);
                    groups.push(holding.into_iter().map(|(_, v)| v).collect());
                    grouped.insert(c);
                }
            }
        }
        for (c, choice) in self.choices.iter().enumerate() {
            if !grouped.contains(&c) {
                for (option, binary) in &choice.options {
                    let held = holds(option, &at);
                    at.insert(binary.as_str(), i128::from(held));
                }
            }
        }
        let value = |at: &HashMap<&str, i128>, v: &str| -> i128 {
            match self.pinned.get(v) {
                Some(&pinned) => i128::from(pinned),
                None => at[v],
            }
        };
        for p in &self.placings {
            let options = p.options(value(&at, &p.at) - value(&at, &p.reference), grid);
            if options.is_empty() {
                for v in p.inside.iter().chain(&p.past) {
                    at.insert(v.as_str(), 0);
                }
                continue;
            }
            let options: Vec<Vec<(&str, i128)>> = options
                .into_iter()
                .map(|values| {
                    values
                        .into_iter()
                        .map(|(v, x)| {
                            let name = p
                                .inside
                                .iter()
                                .chain(&p.past)
                                .find(|n| **n == v)
                                .expect("a placing's variable");
                            (name.as_str(), x)
                        })
                        .collect()
                })
                .collect();
            groups.push(options);
        }
        let assigned: BTreeSet<&str> = groups
            .iter()
            .flat_map(|options| options[0].iter().map(|(v, _)| *v))
            .collect();
        if let Some(v) = own
            .iter()
            .find(|v| !at.contains_key(**v) && !assigned.contains(**v))
        {
            return Err(Error::Fault(format!(
                "the drawing's check determines no value of {v}, a variable of the solve's own \
                 that the drawing's model holds: a fault of the lowering's, not of the request"
            )));
        }
        // An option of each group with which every row holds, the first by
        // the groups' and the options' orders (`held`); where none is, the
        // first row that the first option of each breaks.
        let chosen = self.held(&at, &own, &groups)?;
        let mut values = at.clone();
        for (g, options) in groups.iter().enumerate() {
            let k = chosen.as_ref().map_or(0, |chosen| chosen[g]);
            values.extend(options[k].iter().copied());
        }
        if let Some(said) = self.broken(&values, &own) {
            return Err(Error::Fault(said));
        }
        let mut found: Vec<(String, i128)> = Vec::new();
        for v in &self.variables {
            let x = values[v.as_str()];
            found.push((
                v.clone(),
                if own.contains(v.as_str()) {
                    x * grid
                } else {
                    x
                },
            ));
        }
        // The metric that a proof asks of the relations, as `solve` leaves
        // it, which `settle` carries: built, never solved.
        if !self.sums.is_empty() || !self.extent.is_empty() {
            self.metric = Some(self.metric_of());
        }
        Ok(found)
    }

    /// Of `groups`, each a list of options that assign its variables, the
    /// option of each with which every row holds, the others standing at
    /// `at` (`held`), the first such by the groups' and the options' orders;
    /// None where no such options are. A complete search: each row that a
    /// group's variable is in, by what each option of each group adds to
    /// its sum (a difference in nm, a sum in grid steps, a coordinate's
    /// value in nm over the grid, one of the solve's own of `own` as it
    /// is); an option dropped that an earlier one of its group holds every
    /// such row at least as well as; the groups that no row joins searched
    /// apart; and each group's options tried in turn, depth first, a branch
    /// pruned where a row of its can't hold whatever the groups after it
    /// take. Refused, a limit of the check's that proves nothing of the
    /// point, past `MOST_TRIALS` options tried. A sum with an enforcement
    /// literal is among the rows where its literal enforces it at `at`, and a
    /// fault of the lowering's model where a group assigns its variable.
    fn held(
        &self,
        at: &HashMap<&str, i128>,
        own: &BTreeSet<&str>,
        groups: &[Vec<Vec<(&str, i128)>>],
    ) -> Result<Option<Vec<usize>>, Error> {
        if groups.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let grid = i128::from(self.grid);
        let mut owner: HashMap<&str, usize> = HashMap::new();
        for (g, options) in groups.iter().enumerate() {
            for (v, _) in &options[0] {
                owner.insert(v, g);
            }
        }
        let assigned: Vec<Vec<HashMap<&str, i128>>> = groups
            .iter()
            .map(|options| {
                options
                    .iter()
                    .map(|o| o.iter().copied().collect())
                    .collect()
            })
            .collect();
        let unit = |v: &str, x: i128| if own.contains(v) { x } else { x / grid };
        // Each row that a group's variable is in (`Meet`).
        let mut meets: Vec<Meet> = Vec::new();
        let mut meet =
            |terms: Vec<(&str, i128)>, lower: Option<i128>, upper: Option<i128>, nm: bool| {
                let mut base = 0;
                let mut adds: Vec<(usize, Vec<i128>)> = Vec::new();
                for (v, k) in terms {
                    match owner.get(v) {
                        None => base += k * if nm { at[v] } else { unit(v, at[v]) },
                        Some(&g) => {
                            let at_option = |a: &HashMap<&str, i128>| {
                                let x = a[v];
                                k * if nm { x } else { unit(v, x) }
                            };
                            let by: Vec<i128> = assigned[g].iter().map(at_option).collect();
                            match adds.iter_mut().find(|(h, _)| *h == g) {
                                Some((_, sums)) => {
                                    for (s, x) in sums.iter_mut().zip(by) {
                                        *s += x;
                                    }
                                }
                                None => adds.push((g, by)),
                            }
                        }
                    }
                }
                if !adds.is_empty() {
                    meets.push(Meet {
                        lower,
                        upper,
                        base,
                        adds,
                    });
                }
            };
        for e in &self.edges {
            meet(
                vec![(e.after.as_str(), 1), (e.before.as_str(), -1)],
                Some(i128::from(e.distance)),
                None,
                true,
            );
        }
        for row in &self.sums {
            if let Some((v, _)) = &row.enforcement {
                // The search chooses no enforcement literal: a row's holds
                // where its variable stands, as the coordinates give it.
                if owner.contains_key(v.as_str()) {
                    return Err(Error::Fault(format!(
                        "{}: a row enforced by {v}, which the drawing's check chooses: a fault \
                         of the lowering's model, not of the request",
                        row.reason
                    )));
                }
                if !row.is_enforced(|v| unit(v, at[v])) {
                    continue;
                }
            }
            meet(
                row.terms
                    .iter()
                    .map(|(v, k)| (v.as_str(), i128::from(*k)))
                    .collect(),
                Some(i128::from(row.lower)),
                row.upper.map(i128::from),
                false,
            );
        }
        // Each group's rows, and its options that no earlier one dominates:
        // at least as much where a row holds its sum at least a bound, at
        // most as much where at most one, as much where both.
        let mut rows_of: Vec<Vec<(usize, usize)>> = vec![Vec::new(); groups.len()];
        for (j, m) in meets.iter().enumerate() {
            for (at_add, (g, _)) in m.adds.iter().enumerate() {
                rows_of[*g].push((j, at_add));
            }
        }
        let add = |j: usize, i: usize, k: usize| meets[j].adds[i].1[k];
        let mut kept: Vec<Vec<usize>> = Vec::new();
        for (g, options) in groups.iter().enumerate() {
            let mut mine: Vec<usize> = Vec::new();
            for k in 0..options.len() {
                let dominated = mine.iter().any(|&e| {
                    rows_of[g].iter().all(|&(j, i)| {
                        let (a, b) = (add(j, i, e), add(j, i, k));
                        match (meets[j].lower.is_some(), meets[j].upper.is_some()) {
                            (true, false) => a >= b,
                            (false, true) => a <= b,
                            (true, true) => a == b,
                            (false, false) => true,
                        }
                    })
                });
                if !dominated {
                    mine.push(k);
                }
            }
            kept.push(mine);
        }
        // The groups that rows join, each component searched apart.
        let mut parent: Vec<usize> = (0..groups.len()).collect();
        fn root(parent: &mut [usize], g: usize) -> usize {
            let mut r = g;
            while parent[r] != r {
                r = parent[r];
            }
            parent[g] = r;
            r
        }
        for m in &meets {
            if let Some(((first, _), rest)) = m.adds.split_first() {
                for (g, _) in rest {
                    let (a, b) = (root(&mut parent, *first), root(&mut parent, *g));
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        let mut components: Vec<Vec<usize>> = Vec::new();
        let mut of: HashMap<usize, usize> = HashMap::new();
        for g in 0..groups.len() {
            let r = root(&mut parent, g);
            let c = *of.entry(r).or_insert_with(|| {
                components.push(Vec::new());
                components.len() - 1
            });
            components[c].push(g);
        }
        let mut search = Search {
            meets: &meets,
            rows_of: &rows_of,
            kept: &kept,
            sum: meets.iter().map(|m| m.base).collect(),
            least: vec![0; meets.len()],
            most: vec![0; meets.len()],
            chosen: vec![0; groups.len()],
            tried: 0,
        };
        for (j, m) in meets.iter().enumerate() {
            for (g, by) in &m.adds {
                let options = kept[*g].iter().map(|&k| by[k]);
                search.least[j] += options.clone().min().unwrap_or(0);
                search.most[j] += options.max().unwrap_or(0);
            }
        }
        if !(0..meets.len()).all(|j| search.holds(j)) {
            return Ok(None);
        }
        for component in &components {
            if !search.first(component, 0)? {
                return Ok(None);
            }
        }
        Ok(Some(search.chosen))
    }

    /// How much a unit of the solve's own variable `v` that places no shape
    /// counts in the rows of no binary that hold it (`weight`): its
    /// coefficients' magnitudes, added, as a crossing's in its members'
    /// budgets. A row with an enforcement literal is a row of a binary.
    fn weight(&self, v: &str) -> i128 {
        self.sums
            .iter()
            .filter(|row| !of_binary(row))
            .flat_map(|row| row.terms.iter())
            .filter(|(n, _)| n == v)
            .map(|(_, k)| i128::from(*k).abs())
            .sum()
    }

    /// Where of `low` to `high`, its range, the solve's own variable `v`
    /// that places no shape stands as the rows that hold it ask
    /// (`asked`): the higher where a row of no binary that holds its sum at
    /// least a bound has it by a positive coefficient, or one that holds it
    /// at most a bound by a negative, else the lower; the one that bounds it
    /// where the other doesn't, and 0 where neither does. A choice's rows,
    /// which hold its binaries, bound it as its option's differences do,
    /// which its range reads, and ask nothing of it; nor does a row with an
    /// enforcement literal.
    fn asked(&self, v: &str, low: Option<i128>, high: Option<i128>) -> i128 {
        let up = self.sums.iter().any(|row| {
            !of_binary(row)
                && row
                    .terms
                    .iter()
                    .any(|(n, k)| n == v && (*k > 0) == row.upper.is_none())
        });
        match (low, high, up) {
            (_, Some(h), true) | (None, Some(h), false) => h,
            (Some(l), _, _) => l,
            (None, None, _) => 0,
        }
    }

    /// The first row, a difference and then a sum, in the order added, that
    /// `at` breaks, in words (`broken`): `at` a coordinate's value in nm and
    /// one of the solve's own variables', `own`, in grid steps, as a binary
    /// that isn't its own stands in nm too, at 0 or the grid. A sum that its
    /// enforcement literal doesn't enforce at `at` holds there.
    fn broken(&self, at: &HashMap<&str, i128>, own: &BTreeSet<&str>) -> Option<String> {
        let grid = i128::from(self.grid);
        let named = |reason: &str, names: &[String]| {
            if names.is_empty() {
                reason.to_string()
            } else {
                format!("{reason} ({})", names.join(", "))
            }
        };
        let fault = |row: String, stands: String| {
            format!(
                "{row}: the decision's point breaks it on the rows as placed, {stands}: the \
                 decide pass's model held otherwise what the drawing's holds, a fault of the \
                 lowering's model, not of the request"
            )
        };
        for e in &self.edges {
            let apart = at[e.after.as_str()] - at[e.before.as_str()];
            if apart < i128::from(e.distance) {
                return Some(fault(
                    named(&e.reason, &e.names),
                    format!(
                        "{} - {} = {apart} nm, where it holds at least {} nm",
                        e.after, e.before, e.distance
                    ),
                ));
            }
        }
        let units = |v: &str| {
            let x = at[v];
            if own.contains(v) { x } else { x / grid }
        };
        for row in &self.sums {
            if !row.is_enforced(units) {
                continue;
            }
            let mut total = BigInt::from(0);
            for (v, k) in &row.terms {
                total += BigInt::from(*k) * BigInt::from(units(v));
            }
            let low = total < BigInt::from(row.lower);
            let high = row.upper.is_some_and(|u| total > BigInt::from(u));
            if low || high {
                let bound = match row.upper {
                    Some(u) if u == row.lower => format!("{u}"),
                    Some(u) => format!("from {} to {u}", row.lower),
                    None => format!("at least {}", row.lower),
                };
                return Some(fault(
                    named(&row.reason, &row.names),
                    format!("its sum is {total} grid steps, where it holds {bound}"),
                ));
            }
        }
        None
    }

    /// `solved`, in grid units, in nm, exact.
    fn scaled(&self, solved: Vec<(String, i64)>) -> Vec<(String, i128)> {
        solved
            .into_iter()
            .map(|(n, v)| (n, i128::from(v) * i128::from(self.grid)))
            .collect()
    }

    /// `rows`, transient rows by their ids, over `auxiliary` variables,
    /// dropped with what they determine, and `held` stated in their place
    /// (`release`), each refused as `add` refuses it.
    pub fn release(
        &mut self,
        rows: &[usize],
        auxiliary: &[String],
        held: &[Wide],
    ) -> Result<(), Error> {
        let dropped: BTreeSet<usize> = rows.iter().copied().collect();
        let gone: BTreeSet<&String> = auxiliary.iter().collect();
        for (row, id) in self.sums.iter().zip(&self.sum_ids) {
            if !dropped.contains(id)
                && let Some((variable, _)) = &row.enforcement
                && gone.contains(variable)
            {
                return Err(Error::Fault(format!(
                    "{}: a surviving row is enforced by {variable}, which release removes: a \
                     fault of the lowering's own, not of the request",
                    row.reason
                )));
            }
        }
        self.retain_sums(|id| !dropped.contains(&id));
        self.transient.retain(|id| !dropped.contains(id));
        for n in &gone {
            self.auxiliary.remove(*n);
            if self.variables.remove(*n) {
                self.potentials = None;
            }
        }
        self.determined
            .retain(|(before, _)| !before.iter().any(|n| gone.contains(n)));
        self.placings
            .retain(|p| !p.inside.iter().chain(&p.past).any(|n| gone.contains(n)));
        for d in held {
            self.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
        }
        Ok(())
    }

    /// `gap >= |a - b|` (`at_least_apart`).
    pub fn at_least_apart(
        &mut self,
        gap: &str,
        a: &str,
        b: &str,
        reason: &str,
        names: &[String],
        source: &str,
    ) {
        self.added.push(Added::AtLeastApart {
            gap: gap.into(),
            a: a.into(),
            b: b.into(),
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        });
        for n in [gap, a, b] {
            if self.variables.insert(n.into()) {
                self.potentials = None;
            }
        }
        for sign in [-1, 1] {
            self.push_sum(Row {
                terms: vec![(gap.into(), 1), (a.into(), sign), (b.into(), -sign)],
                lower: 0,
                upper: None,
                reason: reason.into(),
                names: names.to_vec(),
                unit: String::new(),
                source: source.into(),
                enforcement: None,
            });
        }
    }

    /// The least that `after - before` can be (`bound`): the differences'
    /// longest path, or the last solve's metric's minimum, exact.
    pub fn bound(&mut self, before: &str, after: &str) -> Result<Option<i128>, Error> {
        if self.metric.is_none() || self.sums.is_empty() {
            return self.distance(before, after);
        }
        if before == after {
            return Ok(Some(0));
        }
        let metric = self.metric.as_mut().expect("a metric");
        let value = match metric.minimum(&[(after.into(), 1), (before.into(), -1)]) {
            Err(Error::Constraint { .. }) => {
                return Err(Error::Fault(format!(
                    "the metric solver called the clearance query {after} - {before} \
                     infeasible, though the chosen coordinates meet every row: a fault \
                     of the solver, not contradictory geometry"
                )));
            }
            found => found?,
        };
        Ok(Some(i128::from(value) * i128::from(self.grid)))
    }

    /// Whether `after - before` is at least `least` wherever the relations
    /// hold (`proves`), exact: as the least that `bound` gives says, but
    /// false without a solve where a point that one of the last solve's
    /// metric's minima stood at holds it less, as the least is at most its
    /// value there (`IntegerMetric::least_found`). So a proof asks the
    /// solver only where no point found so far refutes it.
    pub fn proves(&mut self, before: &str, after: &str, least: i128) -> Result<bool, Error> {
        if before != after
            && !self.sums.is_empty()
            && let Some(metric) = &self.metric
            && let Some(found) = metric.least_found(&[(after.into(), 1), (before.into(), -1)])
            && found * i128::from(self.grid) < least
        {
            return Ok(false);
        }
        Ok(self.bound(before, after)?.is_some_and(|b| b >= least))
    }

    /// These relations again, or the first `given` of them, with the pinned
    /// variables `free` free (`freed`).
    pub fn freed(&self, free: &[String], given: Option<usize>) -> Result<Constraints<S>, Error> {
        let pinned: Vec<(&str, i64)> = self
            .pinned
            .iter()
            .filter(|(n, _)| !free.contains(n))
            .map(|(n, v)| (n.as_str(), *v))
            .collect();
        let mut freed = Constraints::new(self.grid, &pinned, self.solver.clone());
        let until = given.unwrap_or(self.added.len()).min(self.added.len());
        for added in &self.added[..until] {
            match added {
                Added::Add {
                    before,
                    after,
                    distance,
                    reason,
                    names,
                    source,
                } => freed.add(before, after, *distance, reason, names, source)?,
                Added::Reflected {
                    a,
                    b,
                    total,
                    reason,
                    names,
                    rows,
                    source,
                } => freed.reflected(a, b, *total, reason, names, rows, source)?,
                Added::Summed {
                    terms,
                    total,
                    reason,
                    names,
                    source,
                } => freed.summed_sourced(terms, *total, reason, names, source)?,
                Added::ReflectedAbout {
                    a,
                    b,
                    centre,
                    reason,
                    names,
                    source,
                } => freed.reflected_about(a, b, centre, reason, names, source),
                Added::OneOf {
                    name,
                    chooses,
                    options,
                    reason,
                    names,
                    big,
                } => {
                    freed.one_of(name, *chooses, options, reason, names, *big, None)?;
                }
                Added::AtLeastApart {
                    gap,
                    a,
                    b,
                    reason,
                    names,
                    source,
                } => freed.at_least_apart(gap, a, b, reason, names, source),
                Added::Enforced {
                    terms,
                    lower,
                    upper,
                    enforcement,
                    reason,
                    names,
                    source,
                } => freed.enforced(
                    terms,
                    *lower,
                    *upper,
                    (&enforcement.0, enforcement.1),
                    reason,
                    names,
                    source,
                )?,
            }
        }
        Ok(freed)
    }

    /// Values that meet every relation, `objective` the least it can be,
    /// then `extent`, then `ties` in turn (`least`), each exact, a room's
    /// (least_gaps.rs's `lowest_room`): of differences alone, with no
    /// extent and an objective of terms that rise with their variables, the
    /// least point, every variable as low as it can be at once
    /// (`from_variable`), which is the objective's least and each tie's in
    /// turn, found without the metric's box, each of the variables asked
    /// for that no path reaches `Unanchored`, and where a variable isn't
    /// within half the box, held to a point that is, with the values asked
    /// for (`anchored`), else `BoxDependent`; otherwise the metric solve's,
    /// held so too (decisions/routing.md, "A lowering that can't hold on
    /// native rows says what room ...").
    pub fn least(
        &mut self,
        objective: &[(String, i64)],
        extent: &[(String, i64)],
        ties: &[String],
    ) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        if self.sums.is_empty() && extent.is_empty() && objective.iter().all(|(_, k)| *k > 0) {
            return self.least_point(objective, ties);
        }
        let mut metric = self.metric_of();
        let solved = metric.solve(objective, Some(extent), ties, false, true, &[], None)?;
        let at: HashMap<&str, i64> = solved.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let mut results: Vec<String> = Vec::new();
        for n in objective
            .iter()
            .map(|(n, _)| n)
            .chain(extent.iter().map(|(n, _)| n))
            .chain(ties)
        {
            if at.contains_key(n.as_str()) && !results.contains(n) {
                results.push(n.clone());
            }
        }
        let values: Vec<(String, i128)> = results
            .iter()
            .map(|n| (n.clone(), i128::from(at[n.as_str()])))
            .collect();
        if !metric.anchored(&values)? {
            return Err(Error::BoxDependent(results));
        }
        Ok(self.scaled(solved))
    }

    /// `least` of differences alone (`least_point`): the least point, each
    /// variable that a path from the origin reaches at its longest
    /// (`from_variable`); each name of `objective`'s and `ties`' that none
    /// reaches `Unanchored`, sorted; and where some variable has no value
    /// there, or one beyond half the box, `BoxDependent` unless a point
    /// within half the box has those names' values (`anchored`), the names
    /// each once, where first.
    fn least_point(
        &mut self,
        objective: &[(String, i64)],
        ties: &[String],
    ) -> Result<Vec<(String, i128)>, Error> {
        let values = self.from_variable("$zero")?;
        let mut asked: Vec<String> = Vec::new();
        for n in objective.iter().map(|(n, _)| n).chain(ties) {
            if !asked.contains(n) {
                asked.push(n.clone());
            }
        }
        let mut missing: Vec<String> = asked
            .iter()
            .filter(|n| values.get(*n).is_none())
            .cloned()
            .collect();
        if !missing.is_empty() {
            missing.sort();
            return Err(Error::Unanchored(missing));
        }
        let grid = i128::from(self.grid);
        let half = i128::from(cpsat::BOX / 2) * grid;
        let witnessed = self.variables.iter().all(|n| values.get(n).is_some())
            && values
                .iter()
                .all(|(_, v)| v.unsigned_abs() <= half.unsigned_abs());
        if !witnessed {
            let at: Vec<(String, i128)> = asked
                .iter()
                .map(|n| {
                    let value = values.get(n).copied().expect("a value");
                    (n.clone(), floor_div_wide(value, grid))
                })
                .collect();
            if !self.metric_of().anchored(&at)? {
                return Err(Error::BoxDependent(asked));
            }
        }
        Ok(values.iter().map(|(n, v)| (n.clone(), *v)).collect())
    }

    /// The metric solve of the relations, its rows in the order that they
    /// were added, its solver told of it as built (`IntegerMetric::traced`),
    /// carrying in no work.
    pub fn metric_of(&self) -> IntegerMetric<S> {
        self.carrying(0.0, Vec::new())
    }

    /// The rows that its metric solve holds (`metric_rows`), as `metric_of`
    /// builds them, in their order: each difference, each row of its own,
    /// and the origin at 0; with its binaries (`choices` and `auxiliary`).
    /// A site's failure's diagnosis reads them (site_decide.rs's
    /// `diagnosed`) without building a metric of them all.
    pub fn metric_rows(&self) -> (Vec<Row>, BTreeSet<String>) {
        let mut rows: Vec<Row> = self
            .edges
            .iter()
            .map(|e| Row {
                terms: vec![(e.after.clone(), 1), (e.before.clone(), -1)],
                lower: floor_div(e.distance, self.grid),
                upper: None,
                reason: e.reason.clone(),
                names: e.names.clone(),
                unit: String::new(),
                source: e.source.clone(),
                enforcement: None,
            })
            .collect();
        rows.extend(self.sums.iter().cloned());
        rows.push(Row::new(&[("$zero", 1)], 0, Some(0), "coordinate origin"));
        let mut choices: BTreeSet<String> = self
            .choices
            .iter()
            .flat_map(|c| c.options.iter().map(|(_, b)| b.clone()))
            .collect();
        choices.extend(self.auxiliary.iter().cloned());
        (rows, choices)
    }

    /// A copy of it, every relation, row and choice as they stand, with no
    /// metric of its last solve (`duplicate`): what a room of a graph of
    /// sites solves once with the pinned gaps held and once without, both
    /// of one build (passes.rs's `site_room`).
    pub fn duplicate(&self) -> Constraints<S> {
        Constraints {
            grid: self.grid,
            pinned: self.pinned.clone(),
            added: self.added.clone(),
            edges: self.edges.clone(),
            edge: self.edge.clone(),
            variables: self.variables.clone(),
            paths: self.paths.clone(),
            tied: self.tied.clone(),
            differences_checked: self.differences_checked,
            potentials: self.potentials.clone(),
            sums: self.sums.clone(),
            sum_ids: self.sum_ids.clone(),
            next_id: self.next_id,
            objective: self.objective.clone(),
            extent: self.extent.clone(),
            cell_box: self.cell_box.clone(),
            ties: self.ties.clone(),
            metric: None,
            choices: self.choices.clone(),
            auxiliary: self.auxiliary.clone(),
            row_choices: self.row_choices.clone(),
            placings: self.placings.clone(),
            slack: self.slack.clone(),
            transient: self.transient.clone(),
            determined: self.determined.clone(),
            solver: self.solver.clone(),
        }
    }

    /// The metric solve of the relations (`metric_of`), carrying in `work`
    /// from the metric before it, and what each kind of its calls `spent`,
    /// as `settle` carries them, which its solver is told of with the work.
    fn carrying(&self, work: f64, spent: Vec<Spent>) -> IntegerMetric<S> {
        let (rows, choices) = self.metric_rows();
        let names: Vec<String> = self.variables.iter().cloned().collect();
        let mut metric = IntegerMetric::new(
            &names,
            rows,
            self.grid,
            choices,
            self.determined.clone(),
            self.solver.clone(),
        );
        metric.work = work;
        metric.spent = spent;
        metric.traced();
        metric
    }

    /// Coordinates that meet every relation, the objective the least that
    /// it can be, then the extent, then the ties in turn (`solve`), each
    /// exact: the metric solve's where sums or an extent need it; else, of
    /// differences alone, the least point of those at the objective's
    /// least (`least_optimum`), which is the point that the metric's ties,
    /// each as low as it can be in turn, would give, found without its box.
    /// A variable is anchored there where a path leads to it from the
    /// origin along the differences and the reverses of those that the
    /// least holds tight: where the objective alone holds it, as a wire's
    /// length holds a column left of a row against its order, it stands
    /// where the metric's solve would stand it. One that no such path
    /// reaches is `Unanchored`, as the metric's solve leaves it at its
    /// box's edge (decisions/routing.md, "The lowering's objective is
    /// lexicographic: ...").
    pub fn solve(&mut self) -> Result<Vec<(String, i128)>, Error> {
        let objective = terms_of(&self.objective);
        self.solve_by(objective)
    }

    /// The same, the objective the lengths' level (`lengths`) rather than
    /// the wire length alone (`solve_lengths`): a decide pass's where
    /// nothing is open, which draws its own point.
    pub fn solve_lengths(&mut self) -> Result<Vec<(String, i128)>, Error> {
        let objective = self.lengths();
        self.solve_by(objective)
    }

    /// `solve` of `objective`'s terms (`solve_by`).
    fn solve_by(&mut self, objective: Vec<(String, i64)>) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        if !self.sums.is_empty() || !self.extent.is_empty() {
            let extent = terms_of(&self.extent);
            let ties = self.ties.clone();
            self.metric = Some(self.metric_of());
            let metric = self.metric.as_mut().expect("a metric");
            let solved = metric.solve(&objective, Some(&extent), &ties, true, true, &[], None)?;
            return Ok(self.scaled(solved));
        }
        let values = self.least_optimum(&objective)?;
        let missing: Vec<String> = self
            .variables
            .iter()
            .filter(|n| values.get(*n).is_none())
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err(Error::Unanchored(missing));
        }
        Ok(values.iter().map(|(n, v)| (n.clone(), *v)).collect())
    }

    /// Indexes `self.variables` in sorted order and maps `self.edges` and
    /// `"$zero"` onto those indices.
    fn indexed_differences(&self) -> IndexedDifferences<'_> {
        let names: Vec<&String> = self.variables.iter().collect();
        let index: HashMap<&str, usize> = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.as_str(), i))
            .collect();
        let edges: Vec<(usize, usize, i64)> = self
            .edges
            .iter()
            .map(|e| {
                (
                    index[e.before.as_str()],
                    index[e.after.as_str()],
                    e.distance,
                )
            })
            .collect();
        let zero = index["$zero"];
        (names, zero, edges)
    }

    /// Refuses a cycle of differences whose distances add up to more than
    /// nothing, with the cycle as its conflict (`check_differences`).
    pub fn check_differences(&mut self) -> Result<(), Error> {
        if self.differences_checked {
            return Ok(());
        }
        let (names, zero, edges) = self.indexed_differences();
        match differences::check_or_potentials(names.len(), &edges, zero) {
            Err((parents, last)) => {
                let parents: HashMap<String, usize> = parents
                    .iter()
                    .enumerate()
                    .filter_map(|(i, k)| k.map(|k| (names[i].clone(), k)))
                    .collect();
                let last = names[last].clone();
                Err(Error::of(self.cycle(&parents, last)))
            }
            Ok(potentials) => {
                self.differences_checked = true;
                self.potentials = Some(potentials);
                Ok(())
            }
        }
    }

    /// The differences' longest-path cache (`growing`), checking for a
    /// positive cycle if not yet checked and reusing the feasible potentials
    /// proved by [`check_differences`].
    pub fn growing(&mut self) -> Result<Growing<String>, Error> {
        if !self.differences_checked {
            let (names, zero, edges) = self.indexed_differences();
            match differences::check_or_potentials(names.len(), &edges, zero) {
                Err((parents, last)) => {
                    let parents: HashMap<String, usize> = parents
                        .iter()
                        .enumerate()
                        .filter_map(|(i, k)| k.map(|k| (names[i].clone(), k)))
                        .collect();
                    let last = names[last].clone();
                    return Err(Error::of(self.cycle(&parents, last)));
                }
                Ok(potentials) => {
                    let growing = Growing::from_indexed(&names, &edges, &potentials);
                    self.differences_checked = true;
                    self.potentials = Some(potentials);
                    return Ok(growing);
                }
            }
        }
        if let Some(potentials) = self.potentials.as_deref()
            && potentials.len() == self.variables.len()
        {
            let (names, _, edges) = self.indexed_differences();
            return Ok(Growing::from_indexed(&names, &edges, potentials));
        }
        Ok(Growing::new(
            self.edges.iter().map(|e| (&e.before, &e.after, e.distance)),
        ))
    }

    /// Grows `paths` by this system's checked differences (`grow_into`),
    /// passing the feasible potentials proved by [`check_differences`] when
    /// present so `paths` does not have to recompute them from scratch.
    pub fn grow_into(&self, paths: &mut Growing<String>) {
        if let Some(potentials) = self.potentials.as_deref()
            && potentials.len() == self.variables.len()
        {
            let (names, _, edges) = self.indexed_differences();
            paths.grow_indexed(&names, &edges, potentials);
            return;
        }
        paths.grow(self.edges.iter().map(|e| (&e.before, &e.after, e.distance)));
    }

    /// The cycle that the predecessors lead to from `last`, each edge a
    /// step forward, from the origin where the cycle passes it.
    fn cycle(&self, parents: &HashMap<String, usize>, last: String) -> Conflict {
        let mut last = last;
        for _ in &self.variables {
            last = self.edges[parents[&last]].before.clone();
        }
        let mut cycle: Vec<&Edge> = Vec::new();
        while cycle.is_empty() || last != cycle[0].after {
            let e = &self.edges[parents[&last]];
            cycle.push(e);
            last = e.before.clone();
        }
        cycle.reverse();
        let first = cycle.iter().position(|e| e.before == "$zero").unwrap_or(0);
        cycle.rotate_left(first);
        let rows: Vec<Row> = cycle
            .iter()
            .map(|e| {
                let back = self
                    .edge
                    .get(&PairRef(e.after.as_str(), e.before.as_str()) as &dyn PairKey);
                let units = floor_div(e.distance, self.grid);
                // Exact: a distance of -2^63 has no negation of 64 bits.
                let equal = back.is_some_and(|&b| {
                    i128::from(self.edges[b].distance) == -i128::from(e.distance)
                        && self.edges[b].reason == e.reason
                });
                Row {
                    terms: [(e.after.clone(), 1), (e.before.clone(), -1)]
                        .into_iter()
                        .filter(|(n, _)| n != "$zero")
                        .collect(),
                    lower: units,
                    upper: equal.then_some(units),
                    reason: e.reason.clone(),
                    names: e.names.clone(),
                    unit: String::new(),
                    source: e.source.clone(),
                    enforcement: None,
                }
            })
            .collect();
        let factors = Some(vec![BigInt::from(1); rows.len()]);
        Conflict {
            rows,
            grid: self.grid,
            factors,
            of: i64::try_from(self.edges.len()).expect("a count of 64 bits"),
            stopped: String::new(),
            off_grid: false,
            chooses: false,
            parts: Vec::new(),
            sites: None,
        }
    }

    /// Of the points that meet the differences with the objective at its
    /// least, the least, each variable as low as it can be at once, by the
    /// longest paths from the origin along the differences and the
    /// reverses of those that every such point holds tight
    /// (`least_optimum`, `differences::optimum` and `least_holding`),
    /// exact; without an objective, the longest paths from the origin
    /// (`from_variable`). A variable that no such path reaches has no value
    /// here. The least point is the same in whatever order a tie-break
    /// minimizes the variables, the graph's (decisions/routing.md, "The
    /// metric solve breaks its ties in the graph's order") among them, as
    /// the points at the least are a system of differences. An `objective`
    /// that has no least is a fault of the lowering's: each of its terms of
    /// differences alone is a wire's length, `after - before`, whose own
    /// difference, `after >= before + grid`, bounds it, so that a flow of
    /// one unit along each wire's difference is its dual's
    /// (graph_footprints/wires.rs, `segment_footprints`), or K times the cell's
    /// box's height or width, which the pads and the shapes within it
    /// bound, so that a flow of K from its low edge to its high one through
    /// any of them is its dual's (graph_rows.rs, `edges`).
    fn least_optimum(
        &mut self,
        objective: &[(String, i64)],
    ) -> Result<Ordered<String, i128>, Error> {
        let costs: Vec<(&String, i64)> = objective
            .iter()
            .filter(|(n, k)| *k != 0 && n.as_str() != "$zero")
            .map(|(n, k)| (n, *k))
            .collect();
        if costs.is_empty() {
            return self.from_variable("$zero");
        }
        // A variable of the objective's that no difference names is free.
        let mut names: BTreeSet<&String> = self.variables.iter().collect();
        names.extend(costs.iter().map(|(n, _)| *n));
        let names: Vec<&String> = names.into_iter().collect();
        let index: HashMap<&str, usize> = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.as_str(), i))
            .collect();
        let edges: Vec<(usize, usize, i64)> = self
            .edges
            .iter()
            .map(|e| {
                (
                    index[e.before.as_str()],
                    index[e.after.as_str()],
                    e.distance,
                )
            })
            .collect();
        let costs: Vec<(usize, i64)> = costs.iter().map(|(n, k)| (index[n.as_str()], *k)).collect();
        let tight = match differences::optimum(names.len(), &edges, index["$zero"], &costs) {
            differences::Optimum::Tight(tight) => tight,
            differences::Optimum::Unbounded(moved) => {
                let moved: Vec<String> = moved.iter().map(|&v| names[v].clone()).collect();
                return Err(Error::Fault(format!(
                    "the objective has no least over the differences: {} move without \
                     bound, each step lowering it, where each wire's own difference bounds \
                     its length: a fault of the lowering",
                    listed(&moved)
                )));
            }
        };
        let least = differences::least_holding(names.len(), &edges, &tight, index["$zero"]);
        let mut values = Ordered::new();
        for (name, value) in names.iter().zip(least) {
            if let Some(value) = value {
                values.insert((*name).clone(), value);
            }
        }
        Ok(values)
    }

    /// The longest paths from `start` by the differences (`from_variable`),
    /// exact.
    pub fn from_variable(&mut self, start: &str) -> Result<Ordered<String, i128>, Error> {
        self.check_differences()?;
        if let Some(found) = self.paths.get(start) {
            return Ok(found.clone());
        }
        let mut out: Adjacency<String> = Ordered::new();
        for e in &self.edges {
            out.setdefault(e.before.clone(), Ordered::new)
                .insert(e.after.clone(), i128::from(e.distance));
        }
        let found = differences::longest(&start.to_string(), &out);
        self.paths.insert(start.into(), found.clone());
        Ok(found)
    }

    /// The longest path from `before` to `after` by the differences, by the
    /// classes that equalities tie (`distance`), exact.
    pub fn distance(&mut self, before: &str, after: &str) -> Result<Option<i128>, Error> {
        if !self.differences_checked {
            let (names, zero, edges) = self.indexed_differences();
            match differences::check_or_potentials(names.len(), &edges, zero) {
                Err((parents, last)) => {
                    let parents: HashMap<String, usize> = parents
                        .iter()
                        .enumerate()
                        .filter_map(|(i, k)| k.map(|k| (names[i].clone(), k)))
                        .collect();
                    let last = names[last].clone();
                    return Err(Error::of(self.cycle(&parents, last)));
                }
                Ok(potentials) => {
                    let tied = Tied::from_indexed(&names, &edges, &potentials);
                    self.differences_checked = true;
                    self.tied = Some(tied);
                    self.potentials = Some(potentials);
                }
            }
        } else if self.tied.is_none() {
            if let Some(potentials) = self.potentials.as_deref()
                && potentials.len() == self.variables.len()
            {
                let (names, _, edges) = self.indexed_differences();
                let tied = Tied::from_indexed(&names, &edges, potentials);
                self.tied = Some(tied);
            } else {
                self.tied = Some(Tied::from_edge_refs(
                    self.edges.iter().map(|e| (&e.before, &e.after, e.distance)),
                ));
            }
        }
        if before == after {
            return Ok(Some(0));
        }
        let tied = self.tied.as_mut().expect("tied");
        Ok(tied.distance(before, after, anchored(after)))
    }
}

/// Whether `name` is an anchor (`anchored`), the origin or a row's offset,
/// into which most of the lowering's paths lead, so that a path to it is
/// found from all of them at once (`differences::Tied::distance`).
pub fn anchored(name: &str) -> bool {
    name == "$zero" || name.starts_with("$row.")
}

#[cfg(test)]
#[path = "constraints_tests.rs"]
mod tests;
