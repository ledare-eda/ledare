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

use differences::{Adjacency, Tied};
use exact::{Ordered, floor_div, floor_div_wide};
use metric::{
    CHOICE, Conflict, Determined, Error, Held, IntegerMetric, Row, Solver, Spent, listed,
};
use num_bigint::BigInt;
use placing::Wide;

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
    })
}

/// `terms` exact, as `row` takes them.
fn wide_terms(terms: Vec<(String, i64)>) -> Vec<(String, i128)> {
    terms.into_iter().map(|(n, k)| (n, i128::from(k))).collect()
}

/// b >= a + distance (`Constraints`), the pinned variables solved as the
/// origin at their values, the distances rounded up to the grid.
#[derive(Debug)]
pub struct Constraints<S: Solver + Clone> {
    pub grid: i64,
    pub pinned: BTreeMap<String, i64>,
    added: Vec<Added>,
    pub edges: Vec<Edge>,
    edge: HashMap<(String, String), usize>,
    pub variables: BTreeSet<String>,
    paths: HashMap<String, Ordered<String, i128>>,
    tied: Option<Tied<String>>,
    differences_checked: bool,
    sums: Vec<Row>,
    sum_ids: Vec<usize>,
    next_id: usize,
    pub objective: Ordered<String, i64>,
    pub extent: Ordered<String, i64>,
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
    transient: Vec<usize>,
    determined: Vec<Determined>,
    solver: S,
}

fn terms_of(map: &Ordered<String, i64>) -> Vec<(String, i64)> {
    map.iter().map(|(n, k)| (n.clone(), *k)).collect()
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
            sums: Vec::new(),
            sum_ids: Vec::new(),
            next_id: 0,
            objective: Ordered::new(),
            extent: Ordered::new(),
            ties: Vec::new(),
            metric: None,
            choices: Vec::new(),
            auxiliary: BTreeSet::new(),
            row_choices: Vec::new(),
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
        let (mut a, mut b, mut distance) = (a.to_string(), b.to_string(), distance);
        if let Some(&at) = self.pinned.get(&a) {
            a = "$zero".into();
            distance += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(&b) {
            b = "$zero".into();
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
        self.variables.insert(a.clone());
        self.variables.insert(b.clone());
        let edge = Edge {
            before: a.clone(),
            after: b.clone(),
            distance: narrow(kept),
            reason: reason.into(),
            names: names.to_vec(),
            source: source.into(),
        };
        match self.edge.get(&(a.clone(), b.clone())) {
            None => {
                self.edge.insert((a, b), self.edges.len());
                self.edges.push(edge);
            }
            Some(&i) if edge.distance > self.edges[i].distance => self.edges[i] = edge,
            Some(_) => return Ok(()),
        }
        self.paths.clear();
        self.tied = None;
        self.differences_checked = false;
        Ok(())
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
        for row in rows {
            if let Some(&at) = self.pinned.get(row) {
                total += i128::from(at);
            } else {
                let was = free.get(row).copied().unwrap_or(0);
                free.insert(row.clone(), was - 1);
            }
        }
        let grid = i128::from(self.grid);
        let units = floor_div_wide(total, grid);
        let mut terms = wide_terms(sum(a, b));
        terms.extend(free.iter().map(|(n, &k)| (n.clone(), k)));
        let made = row(terms, units, Some(units), reason, names, "", source)?;
        if total % grid != 0 {
            return Err(Error::held(Held::ReflectionGrid, reason));
        }
        self.variables
            .extend(made.terms.iter().map(|(n, _)| n.clone()));
        if a == b && free.is_empty() && units % 2 != 0 {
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
        self.added.push(Added::Summed {
            terms: terms.to_vec(),
            total,
            reason: reason.into(),
            names: names.to_vec(),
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
        let made = row(kept, units, Some(units), reason, names, "", "")?;
        if total % grid != 0 {
            return Err(Error::held(Held::OffGrid, reason));
        }
        if made.terms.is_empty() {
            if total != 0 {
                return Err(Error::held(Held::NotWhere, reason));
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
            self.variables.insert(n.into());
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
    /// refused one past them where the lowering made it.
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
            ids.push(self.push_sum(row));
        }
        self.auxiliary.extend(auxiliary.iter().cloned());
        self.transient.extend(&ids);
        self.determined.extend(determined.iter().cloned());
        ids
    }

    /// Whether the differences prove `b >= a + distance` (`holds`), exact.
    pub fn holds(&mut self, a: &str, b: &str, distance: i128) -> Result<bool, Error> {
        let (low, _) = self.between(a, b)?;
        Ok(low.is_some_and(|low| low >= distance))
    }

    /// `b >= a + distance` as the edges state it (`unpinned`), the
    /// distance in grid units, exact.
    pub fn unpinned(&self, a: &str, b: &str, distance: i128) -> (String, String, i128) {
        let (mut a, mut b, mut distance) = (a.to_string(), b.to_string(), distance);
        if let Some(&at) = self.pinned.get(&a) {
            a = "$zero".into();
            distance += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(&b) {
            b = "$zero".into();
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
        let (mut a, mut b, mut offset) = (a.to_string(), b.to_string(), 0_i128);
        if let Some(&at) = self.pinned.get(&a) {
            a = "$zero".into();
            offset += i128::from(at);
        }
        if let Some(&at) = self.pinned.get(&b) {
            b = "$zero".into();
            offset -= i128::from(at);
        }
        (a, b, offset)
    }

    /// The least and the greatest that the differences let `b - a` be
    /// (`between`), exact.
    pub fn between(&mut self, a: &str, b: &str) -> Result<(Option<i128>, Option<i128>), Error> {
        let (a, b, offset) = self.apart(a, b);
        if a == b {
            return Ok((Some(-offset), Some(-offset)));
        }
        let low = self.distance(&a, &b)?;
        let high = self.distance(&b, &a)?;
        Ok((low.map(|l| l - offset), high.map(|h| -h - offset)))
    }

    /// The greatest that the differences let `b - a` be (`most`), exact:
    /// `between`'s upper bound alone, the longest path from `b` to `a`,
    /// without the path from `a` to `b` that its lower bound would take.
    pub fn most(&mut self, a: &str, b: &str) -> Result<Option<i128>, Error> {
        let (a, b, offset) = self.apart(a, b);
        if a == b {
            return Ok(Some(-offset));
        }
        Ok(self.distance(&b, &a)?.map(|h| -h - offset))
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
        self.retain_sums(|id| !rows.contains(&id));
        for b in &binaries {
            self.variables.remove(b);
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

    /// The point at which the metric solve decides `ties`: `levels`, the
    /// objective, the extent and `preference`, then `ties` in turn
    /// (`decide`), each coordinate exact.
    pub fn decide(
        &mut self,
        levels: &[(String, Vec<(String, i64)>)],
        preference: &[(String, i64)],
        ties: &[String],
    ) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        let (objective, extent) = (terms_of(&self.objective), terms_of(&self.extent));
        let solved = self.metric_of().solve(
            &objective,
            Some(&extent),
            ties,
            false,
            true,
            levels,
            Some(preference),
        )?;
        Ok(self.scaled(solved))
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
        self.retain_sums(|id| !dropped.contains(&id));
        self.transient.retain(|id| !dropped.contains(id));
        let gone: BTreeSet<&String> = auxiliary.iter().collect();
        for n in &gone {
            self.auxiliary.remove(*n);
            self.variables.remove(*n);
        }
        self.determined
            .retain(|(before, _)| !before.iter().any(|n| gone.contains(n)));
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
            self.variables.insert(n.into());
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
                } => freed.summed(terms, *total, reason, names)?,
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
            }
        }
        Ok(freed)
    }

    /// Values of `names` that meet every relation, the last as low as it
    /// can be, then the others in turn (`lowest`), each exact.
    pub fn lowest(&mut self, names: &[String], narrow: bool) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
        if self.sums.is_empty() {
            let values = self.from_variable("$zero")?;
            let missing: Vec<String> = names
                .iter()
                .filter(|n| values.get(*n).is_none())
                .cloned()
                .collect();
            if !missing.is_empty() {
                let mut missing = missing;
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
                let at: Vec<(String, i128)> = names
                    .iter()
                    .map(|n| {
                        (
                            n.clone(),
                            floor_div_wide(values.get(n).copied().expect("a value"), grid),
                        )
                    })
                    .collect();
                let mut seen = BTreeSet::new();
                let at: Vec<(String, i128)> = at
                    .into_iter()
                    .filter(|(n, _)| seen.insert(n.clone()))
                    .collect();
                if !self.metric_of().anchored(&at)? {
                    return Err(Error::BoxDependent(names.to_vec()));
                }
            }
            // Each name once, where first.
            let mut seen = BTreeSet::new();
            return Ok(names
                .iter()
                .filter(|n| seen.insert(n.as_str()))
                .map(|n| (n.clone(), values.get(n).copied().expect("a value")))
                .collect());
        }
        let mut metric = self.metric_of();
        let (last, before) = names.split_last().expect("a name");
        let solved = metric.solve(&[(last.clone(), 1)], None, before, false, narrow, &[], None)?;
        let at: HashMap<&str, i64> = solved.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let mut seen = BTreeSet::new();
        let values: Vec<(String, i64)> = names
            .iter()
            .filter(|n| seen.insert(n.as_str()))
            .map(|n| (n.clone(), at[n.as_str()]))
            .collect();
        let wide: Vec<(String, i128)> = values
            .iter()
            .map(|(n, v)| (n.clone(), i128::from(*v)))
            .collect();
        if !metric.anchored(&wide)? {
            return Err(Error::BoxDependent(names.to_vec()));
        }
        Ok(self.scaled(values))
    }

    /// Values that meet every relation, `objective` the least it can be,
    /// then `extent`, then `ties` in turn (`least`), each exact.
    pub fn least(
        &mut self,
        objective: &[(String, i64)],
        extent: &[(String, i64)],
        ties: &[String],
    ) -> Result<Vec<(String, i128)>, Error> {
        self.check_differences()?;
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

    /// The metric solve of the relations, its rows in the order that they
    /// were added, its solver told of it as built (`IntegerMetric::traced`),
    /// carrying in no work.
    pub fn metric_of(&self) -> IntegerMetric<S> {
        self.carrying(0.0, Vec::new())
    }

    /// The metric solve of the relations (`metric_of`), carrying in `work`
    /// from the metric before it, and what each kind of its calls `spent`,
    /// as `settle` carries them, which its solver is told of with the work.
    fn carrying(&self, work: f64, spent: Vec<Spent>) -> IntegerMetric<S> {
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
        self.check_differences()?;
        if !self.sums.is_empty() || !self.extent.is_empty() {
            let (objective, extent) = (terms_of(&self.objective), terms_of(&self.extent));
            let ties = self.ties.clone();
            self.metric = Some(self.metric_of());
            let metric = self.metric.as_mut().expect("a metric");
            let solved = metric.solve(&objective, Some(&extent), &ties, true, true, &[], None)?;
            return Ok(self.scaled(solved));
        }
        let values = self.least_optimum()?;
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

    /// Refuses a cycle of differences whose distances add up to more than
    /// nothing, with the cycle as its conflict (`check_differences`).
    pub fn check_differences(&mut self) -> Result<(), Error> {
        if self.differences_checked {
            return Ok(());
        }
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
        if let Some((parents, last)) =
            differences::positive_cycle(names.len(), &edges, index["$zero"])
        {
            let parents: HashMap<String, usize> = parents
                .iter()
                .enumerate()
                .filter_map(|(i, k)| k.map(|k| (names[i].clone(), k)))
                .collect();
            let last = names[last].clone();
            return Err(Error::of(self.cycle(&parents, last)));
        }
        self.differences_checked = true;
        Ok(())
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
                let back = self.edge.get(&(e.after.clone(), e.before.clone()));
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
    /// the points at the least are a system of differences. An objective
    /// that has no least is a fault of the lowering's: each of its terms of
    /// differences alone is a wire's length, `after - before`, whose own
    /// difference, `after >= before + grid`, bounds it, so that a flow of
    /// one unit along each wire's difference is its dual's
    /// (graph_footprints.rs, `segment_footprints`).
    fn least_optimum(&mut self) -> Result<Ordered<String, i128>, Error> {
        let costs: Vec<(&String, i64)> = self
            .objective
            .iter()
            .filter(|(n, k)| **k != 0 && n.as_str() != "$zero")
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
        self.check_differences()?;
        if self.tied.is_none() {
            let edges: Vec<(String, String, i64)> = self
                .edges
                .iter()
                .map(|e| (e.before.clone(), e.after.clone(), e.distance))
                .collect();
            self.tied = Some(Tied::new(&edges));
        }
        let tied = self.tied.as_mut().expect("tied");
        Ok(tied.distance(&before.to_string(), &after.to_string(), anchored(after)))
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
