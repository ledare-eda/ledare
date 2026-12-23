// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The curves of a check's calls (bench_view.proto, `Curves`): what each
//! call's simulations saved, read from the check's pool as its extraction
//! reads them, and kept small enough for a page.
//!
//! A call is named `<test>/<index>/<measure>/<sample>`; the pool's last plan
//! (`SimulationsInfo.manifest`, a `Preparation`) gives each call its last
//! stage's simulations, which its stage's index places
//! (`spec_runner::stages`), and each simulation's analyses are its plots'
//! files that the index names, each the Arrow file of its member's
//! session's directory. Of each analysis that swept something, AC, a DC
//! sweep, a transient or noise, its plot (`waveforms_read`) gives one curve
//! of each of its vectors but its first, the x axis, by their positions,
//! each by its label and its unit: an AC vector its magnitude in dB and its
//! phase in degrees, a noise density itself and its rms summed up to each
//! frequency.
//! An operating point gives none. Sampled calls give none: a statistic's
//! samples are its own tab. A call whose simulation failed, as its session
//! records it, gives its error in place of its curves
//! (proposals/done/looks.md, "What reads it").
//!
//! Nothing here knows the measurement's type: which vector a line reads,
//! and how, are the type's to say, later.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use preparation_rust_proto::ledare::spec::Preparation;
use spec_runner::compile;
use spec_runner::results::{Failed, Opened};
use spec_runner::stages::{self, Session, Simulated, Stages, role};
use waveforms_read::{Values, Waveforms};

use crate::proto;

/// The most points that a curve keeps: a DC sweep's or a transient's are
/// thinned to it, each bucket's least and greatest values kept.
pub const MOST_POINTS: usize = 300;

/// The most bytes of curves and of its types' figures that a check keeps
/// (fill.rs), which a page of 1 or 2 MB holds well, as it travels over no
/// network: the Miller OTA's 45 conditions keep all of theirs, about 1.8 MB
/// a check, and the OTA's about 0.3 MB. Past it, only some of each line's
/// conditions keep theirs and their figures (`calls`), so that a pool of
/// long transients (the StrongARM's keeps about 1.8 GB after layout) makes
/// a page of a few MB, not of hundreds.
pub const BUDGET: usize = 2 * 1024 * 1024;

/// [`BUDGET`] formatted for the page (for instance `"2 MB"`), derived from the
/// constant rather than a literal.
pub fn budget_text() -> String {
    const MIB: usize = 1024 * 1024;
    if BUDGET.is_multiple_of(MIB) {
        format!("{} MB", BUDGET / MIB)
    } else {
        format!("{:.1} MB", BUDGET as f64 / MIB as f64)
    }
}

/// The kept-conditions rule in plain words for the page, matching
/// [`kept_conditions`] and [`BUDGET`].
pub fn budget_rule() -> String {
    format!(
        "A check whose data passes {} keeps curves and figures only for each \
         line's worst condition before and after layout, the nominal one, the \
         worst of every grid slice, and the worst at each corner, passive \
         corner, temperature, supply, and swept parameter value.",
        budget_text()
    )
}

/// The check-level explanation stored in `Curves.note` when [`read`] trims to
/// the favoured conditions once a check's data passes [`BUDGET`].
pub fn budget_note() -> String {
    format!(
        "Some conditions' curves and figures were left out to keep the page small. {}",
        budget_rule()
    )
}

/// A check's pool as the view reads it: its last plan, binary; each stage's
/// index and simulations, in order, and each set's results directories,
/// each set's in the stages' order (`spec_runner::stages`); and its first
/// round's compile inputs, each type's, which record each call's condition.
/// What failed of a session its result records.
pub struct Pool {
    pub plan: Vec<u8>,
    pub compiled: Vec<PathBuf>,
    pub simulations: Vec<PathBuf>,
    pub results: Vec<(String, PathBuf)>,
    pub compile_inputs: Vec<spec_runner::protocol::CompileInputs>,
}

/// A call that the view shows: its test, its condition's index on the page
/// and its measure, and the condition's index in the runner's order, by
/// which the pool names it (results.rs, `runner_index`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Call {
    pub test: String,
    pub condition: u32,
    pub measure: String,
    pub index: u32,
}

impl Call {
    /// Its id in the pool's plan, of its only sample.
    pub fn id(&self) -> String {
        format!("{}/{}/{}/0", self.test, self.index, self.measure)
    }
}

/// The preferred corner display order, matching `js/context.mjs`'s `CORNERS`.
const CORNERS: [&str; 5] = ["tt", "ff", "ss", "fs", "sf"];

/// The grid arrangement of a test's conditions when they form a full Cartesian
/// product of two or more varied axes: which two axes span rows and columns,
/// which remaining varied axes become switches, and each switch setting's
/// condition indices in row-major (`rows` × `cols`) display order.
///
/// This is the single source of truth for the condition grid: `results_html`
/// embeds `[rows, cols]` as `tests[name].g` for the view (`js/conditions.mjs`,
/// `js/tab_across.mjs`), and [`kept_conditions`] uses `slices` so every grid
/// slice's worst (`◂`) keeps its curves and figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GridLayout {
    pub rows: String,
    pub cols: String,
    pub switches: Vec<String>,
    pub slices: Vec<Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum AxisValue {
    /// Finite `f64` stored by canonical bits (`-0.0` normalized to `0.0`), or
    /// `None` for non-finite values (which page JSON serializes as `null`).
    Num(Option<u64>),
    Str(String),
}

impl AxisValue {
    fn num(v: f64) -> Self {
        if v.is_finite() {
            let clean = if v == 0.0 { 0.0 } else { v };
            Self::Num(Some(clean.to_bits()))
        } else {
            Self::Num(None)
        }
    }

    fn as_f64(&self) -> f64 {
        match self {
            Self::Num(Some(bits)) => f64::from_bits(*bits),
            Self::Num(None) | Self::Str(_) => 0.0,
        }
    }
}

/// Parses a finite leading decimal float from `s`, matching ECMAScript
/// `parseFloat` + `isFinite` (e.g. `"5 uA"` → `Some(5.0)`).
fn js_parse_float(s: &str) -> Option<f64> {
    let bytes = s.trim_start().as_bytes();
    let mut i = 0;
    if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
        i += 1;
    }
    let digits_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - digits_start;
    let mut frac_digits = 0;
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - frac_start;
    }
    if int_digits == 0 && frac_digits == 0 {
        return None;
    }
    let mut end = i;
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        let mut j = i + 1;
        if j < bytes.len() && matches!(bytes[j], b'+' | b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            end = j;
        }
    }
    let prefix = std::str::from_utf8(&bytes[..end]).ok()?;
    let value: f64 = prefix.parse().ok()?;
    value
        .is_finite()
        .then_some(if value == 0.0 { 0.0 } else { value })
}

/// Decides whether `conditions` form a condition grid, which axes span its
/// rows and columns (corner by temperature where both vary, else the two axes
/// with the most values, putting a numeric axis across), which axes become
/// switches, and every slice's condition indices in row-major display order.
pub(crate) fn grid_layout(conditions: &[proto::Condition]) -> Option<GridLayout> {
    if conditions.len() < 2 {
        return None;
    }
    struct Axis {
        key: String,
        number: bool,
        values: Vec<AxisValue>,
        per_cond: Vec<AxisValue>,
    }

    let mut defs: Vec<(String, bool, Vec<AxisValue>)> = vec![
        (
            "corner".to_string(),
            false,
            conditions
                .iter()
                .map(|c| AxisValue::Str(c.corner.clone()))
                .collect(),
        ),
        (
            "temperature".to_string(),
            true,
            conditions
                .iter()
                .map(|c| AxisValue::num(c.temperature_c))
                .collect(),
        ),
        (
            "supply".to_string(),
            true,
            conditions
                .iter()
                .map(|c| AxisValue::num(c.supply_scale))
                .collect(),
        ),
        (
            "passive".to_string(),
            false,
            conditions
                .iter()
                .map(|c| AxisValue::Str(c.passive_corner.clone()))
                .collect(),
        ),
    ];
    let mut swept_names: Vec<String> = Vec::new();
    for c in conditions {
        for s in &c.swept {
            if !s.name.is_empty() && !swept_names.contains(&s.name) {
                swept_names.push(s.name.clone());
            }
        }
    }
    for name in swept_names {
        let per_cond = conditions
            .iter()
            .map(|c| {
                let text = c
                    .swept
                    .iter()
                    .rev()
                    .find(|s| s.name == name)
                    .and_then(|s| s.value.as_option())
                    .map(|v| v.text.clone())
                    .unwrap_or_default();
                AxisValue::Str(text)
            })
            .collect();
        defs.push((format!("swept:{name}"), false, per_cond));
    }

    let mut axes: Vec<Axis> = Vec::new();
    for (key, number, per_cond) in defs {
        let mut values: Vec<AxisValue> = Vec::new();
        for v in &per_cond {
            if !values.contains(v) {
                values.push(v.clone());
            }
        }
        if values.len() < 2 {
            continue;
        }
        if number {
            values.sort_by(|a, b| a.as_f64().total_cmp(&b.as_f64()));
        } else if key == "corner" {
            values.sort_by_key(|v| match v {
                AxisValue::Str(s) => CORNERS.iter().position(|c| c == s).unwrap_or(99),
                AxisValue::Num(_) => 99,
            });
        } else if let Some(nums) = values
            .iter()
            .map(|v| match v {
                AxisValue::Str(s) => js_parse_float(s),
                AxisValue::Num(_) => None,
            })
            .collect::<Option<Vec<f64>>>()
        {
            let mut order: Vec<usize> = (0..values.len()).collect();
            order.sort_by(|&a, &b| nums[a].total_cmp(&nums[b]));
            values = order.into_iter().map(|i| values[i].clone()).collect();
        }
        axes.push(Axis {
            key,
            number,
            values,
            per_cond,
        });
    }
    if axes.len() < 2 {
        return None;
    }

    let product = axes
        .iter()
        .try_fold(1usize, |acc, a| acc.checked_mul(a.values.len()))?;
    if product != conditions.len() {
        return None;
    }
    let mut index: HashMap<Vec<usize>, u32> = HashMap::with_capacity(conditions.len());
    for i in 0..conditions.len() {
        let tuple: Vec<usize> = axes
            .iter()
            .map(|a| {
                a.values
                    .iter()
                    .position(|v| v == &a.per_cond[i])
                    .expect("value present in axis")
            })
            .collect();
        index.insert(tuple, u32::try_from(i).unwrap_or(u32::MAX));
    }
    if index.len() != conditions.len() {
        return None;
    }

    let (rows_idx, cols_idx) = match (
        axes.iter().position(|a| a.key == "corner"),
        axes.iter().position(|a| a.key == "temperature"),
    ) {
        (Some(r), Some(c)) => (r, c),
        _ => {
            let mut by: Vec<usize> = (0..axes.len()).collect();
            by.sort_by(|&a, &b| {
                axes[b]
                    .values
                    .len()
                    .cmp(&axes[a].values.len())
                    .then(a.cmp(&b))
            });
            let (mut r, mut c) = (by[0], by[1]);
            if axes[r].number && !axes[c].number {
                std::mem::swap(&mut r, &mut c);
            }
            (r, c)
        }
    };
    let switch_indices: Vec<usize> = (0..axes.len())
        .filter(|&i| i != rows_idx && i != cols_idx)
        .collect();

    let mut switch_combos: Vec<Vec<(usize, usize)>> = vec![Vec::new()];
    for &axis_idx in &switch_indices {
        let n_vals = axes[axis_idx].values.len();
        let mut next = Vec::with_capacity(switch_combos.len() * n_vals);
        for combo in &switch_combos {
            for v_idx in 0..n_vals {
                let mut extended = combo.clone();
                extended.push((axis_idx, v_idx));
                next.push(extended);
            }
        }
        switch_combos = next;
    }

    let row_len = axes[rows_idx].values.len();
    let col_len = axes[cols_idx].values.len();
    let mut slices = Vec::with_capacity(switch_combos.len());
    for combo in &switch_combos {
        let mut slice = Vec::with_capacity(row_len * col_len);
        for r in 0..row_len {
            for c in 0..col_len {
                let mut tuple = vec![0usize; axes.len()];
                for &(axis_idx, v_idx) in combo {
                    tuple[axis_idx] = v_idx;
                }
                tuple[rows_idx] = r;
                tuple[cols_idx] = c;
                if let Some(&cond) = index.get(&tuple) {
                    slice.push(cond);
                }
            }
        }
        slices.push(slice);
    }

    Some(GridLayout {
        rows: axes[rows_idx].key.clone(),
        cols: axes[cols_idx].key.clone(),
        switches: switch_indices
            .iter()
            .map(|&i| axes[i].key.clone())
            .collect(),
        slices,
    })
}

/// The values of a condition's axes, by axis: its corner, its passive
/// corner, its temperature, its supply and each of its own axes.
fn axis_values(condition: &proto::Condition) -> Vec<(String, String)> {
    let mut found = vec![
        ("corner".to_string(), condition.corner.clone()),
        ("passive".to_string(), condition.passive_corner.clone()),
        (
            "temperature".to_string(),
            format!("{}", condition.temperature_c),
        ),
        ("supply".to_string(), format!("{}", condition.supply_scale)),
    ];
    for swept in &condition.swept {
        let text = swept
            .value
            .as_option()
            .map(|v| v.text.clone())
            .unwrap_or_default();
        found.push((format!("swept:{}", swept.name), text));
    }
    found
}

/// The conditions of a line that keep their curves and figures past the
/// budget: its worst in this check and in the other one, `theirs`, its
/// test's nominal one, the worst measured cell of every grid slice (by the
/// same order as the view's `◂` mark, `js/model.mjs`'s `worstAmong`), and of
/// every value of every varied axis of its test's conditions the worst that
/// has that value by the report's own order (its cells' `rank`; results.rs,
/// `worst_first`), so that every grid slice's worst and every corner,
/// temperature, supply, and swept parameter value is seen at its worst.
pub fn kept_conditions(
    conditions: &[proto::Condition],
    line: &proto::Line,
    theirs: Option<&proto::Line>,
) -> BTreeSet<u32> {
    let mut kept = BTreeSet::new();
    for worst in [Some(line.worst), theirs.map(|l| l.worst)]
        .into_iter()
        .flatten()
    {
        if let Ok(worst) = u32::try_from(worst) {
            kept.insert(worst);
        }
    }
    if let Ok(nominal) = u32::try_from(crate::results_html::nominal(conditions)) {
        kept.insert(nominal);
    }
    if let Some(layout) = grid_layout(conditions) {
        let cells_by_cond: HashMap<u32, &proto::Cell> =
            line.cells.iter().map(|c| (c.condition, c)).collect();
        for slice in &layout.slices {
            let mut best: Option<(u32, u32)> = None;
            for &cond in slice {
                let Some(cell) = cells_by_cond.get(&cond) else {
                    continue;
                };
                if !cell.measured || cell.rank == 0 {
                    continue;
                }
                if best.is_none_or(|(best_rank, _)| cell.rank < best_rank) {
                    best = Some((cell.rank, cond));
                }
            }
            if let Some((_, cond)) = best {
                kept.insert(cond);
            }
        }
    }
    let values: Vec<Vec<(String, String)>> = conditions.iter().map(axis_values).collect();
    let mut least: HashMap<(String, String), (u32, u32)> = HashMap::new();
    for cell in line.cells.iter().filter(|c| c.measured && c.rank > 0) {
        let Some(own) = values.get(cell.condition as usize) else {
            continue;
        };
        for value in own {
            let entry = least
                .entry(value.clone())
                .or_insert((cell.rank, cell.condition));
            if (cell.rank, cell.condition) < *entry {
                *entry = (cell.rank, cell.condition);
            }
        }
    }
    // Only of the axes that take more than one value.
    let mut per_axis: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for own in &values {
        for (axis, value) in own {
            per_axis.entry(axis).or_default().insert(value);
        }
    }
    for ((axis, _), (_, condition)) in &least {
        if per_axis.get(axis.as_str()).is_some_and(|v| v.len() > 1) {
            kept.insert(*condition);
        }
    }
    kept
}

/// The calls whose curves `view` shows of `lines`, a check's: of each test,
/// each measure that an expectation reads and that isn't a population's, at
/// each of the test's conditions; and those of them that keep their curves
/// whatever the budget, each line's `kept_conditions`, `theirs` the other
/// check's lines.
pub fn calls(
    view: &proto::BenchView,
    lines: &[proto::Line],
    theirs: &[proto::Line],
) -> (Vec<Call>, BTreeSet<Call>) {
    let mut all = Vec::new();
    let mut first = BTreeSet::new();
    for test in &view.tests {
        let conditions = test
            .conditions
            .as_option()
            .map(|c| c.conditions.as_slice())
            .unwrap_or_default();
        let single = |name: &String| {
            test.measures
                .iter()
                .any(|m| &m.name == name && m.population.is_empty())
        };
        let mut measures: Vec<&String> = Vec::new();
        for expectation in &test.expectations {
            for name in &expectation.measures {
                if single(name) && !measures.contains(&name) {
                    measures.push(name);
                }
            }
        }
        let test_lines: Vec<&proto::Line> = lines.iter().filter(|l| l.test == test.name).collect();
        // Conditions omitted after layout via `after_layout` are never planned
        // in the extracted pool; skip them so curves and operating points don't
        // record bogus "no such call" errors.
        let is_omitted = |i: usize| -> bool {
            !test_lines.is_empty()
                && test_lines.iter().all(|line| {
                    line.cells.get(i).is_some_and(|cell| {
                        !cell.measured && cell.error == crate::fill::NOT_RUN_AFTER_LAYOUT
                    })
                })
        };
        for i in 0..conditions.len() {
            if is_omitted(i) {
                continue;
            }
            for measure in &measures {
                all.push(Call {
                    test: test.name.clone(),
                    condition: u32::try_from(i).unwrap_or(u32::MAX),
                    measure: (*measure).clone(),
                    index: crate::results::runner_index(conditions, i),
                });
            }
        }
        for line in &test_lines {
            let Some(expectation) = crate::results::line_expectation(test, line) else {
                continue;
            };
            let other = theirs.iter().find(|l| crate::results::same_row(l, line));
            for index in kept_conditions(conditions, line, other) {
                if is_omitted(index as usize) {
                    continue;
                }
                for name in expectation.measures.iter().filter(|n| single(n)) {
                    first.insert(Call {
                        test: test.name.clone(),
                        condition: index,
                        measure: name.clone(),
                        index: crate::results::runner_index(conditions, index as usize),
                    });
                }
            }
        }
    }
    (all, first)
}

/// What the view reads of a check's pool: its stages, each simulation
/// found through its stage's index.
pub(crate) struct Reader {
    stages: Stages,
}

impl Reader {
    /// A reader of `pool`'s stages; or why they don't read.
    ///
    /// # Safety
    ///
    /// As `Stages::new`'s: no file under `pool`'s results' directories may
    /// be modified or truncated while the reader, or anything read of it,
    /// lives, as it reads plots through maps of their files.
    pub(crate) unsafe fn new(pool: &Pool) -> Result<Reader, String> {
        // SAFETY: this function's own contract.
        let stages =
            unsafe { Stages::read(&pool.compiled, &pool.simulations, pool.results.clone()) }
                .map_err(|why| why.to_string())?;
        Ok(Reader { stages })
    }

    /// The simulations of `invocation`'s last stage that its view shows:
    /// those that deal no mismatch, as a statistic's samples are its own
    /// tab; or why its stage's index doesn't place them.
    pub(crate) fn shown<'r>(
        &'r self,
        invocation: &preparation_rust_proto::ledare::spec::PreparedInvocation,
    ) -> Result<Vec<Simulated<'r>>, String> {
        let Some(last) = invocation.history.last() else {
            return Ok(Vec::new());
        };
        let simulated = self
            .stages
            .each(last.stage, &last.simulations)
            .map_err(|why| why.to_string())?;
        Ok(simulated
            .into_iter()
            .filter(|simulation| {
                !simulation
                    .planned
                    .condition
                    .as_option()
                    .is_some_and(|condition| condition.mismatch)
            })
            .collect())
    }

    /// The session of `simulated`; of a missing one, in the view's words,
    /// as it said them before step 6.
    pub(crate) fn session(&self, simulated: &Simulated) -> Result<Session, String> {
        self.stages.session(simulated.member, false).map_err(|why| {
            if self.stages.missing(simulated.member) {
                format!("the pool holds no result of {}", simulated.member.session)
            } else {
                why.to_string()
            }
        })
    }

    /// The key by which the view reads `invocation`'s first shown
    /// simulation's session, its set's and its name, so that a session of
    /// several is read once for its members.
    fn key(&self, invocation: &preparation_rust_proto::ledare::spec::PreparedInvocation) -> String {
        self.shown(invocation)
            .ok()
            .and_then(|shown| {
                shown
                    .first()
                    .map(|s| format!("{}/{}", s.member.set, s.member.session))
            })
            .unwrap_or_default()
    }

    /// Whether `simulated` saved at least one swept analysis (`ac`, `dc`,
    /// `tran` or `noise` with at least two vectors and two points), checked
    /// from its plots' files' metadata without reading their values.
    fn has_swept_analysis(&self, simulated: &Simulated) -> bool {
        let analyses = &simulated.simulation.analyses;
        if analyses.is_empty()
            || !analyses
                .iter()
                .any(|analysis| matches!(role(analysis), Ok("ac" | "dc" | "tran" | "noise")))
        {
            return false;
        }
        let Ok(session) = self.session(simulated) else {
            return false;
        };
        // A simulation that failed shows its call's error and no curve.
        if stages::failure(simulated, &session).is_some() {
            return false;
        }
        let files: &[String] = simulated
            .located
            .outputs
            .as_option()
            .map(|outputs| outputs.analyses.as_slice())
            .unwrap_or_default();
        if files.len() != analyses.len() {
            return false;
        }
        analyses
            .iter()
            .zip(files)
            .any(|(analysis, file)| match session.plot(file) {
                Ok(Some(Opened::Plot(plot))) => {
                    plot.vectors().len() >= 2 && plot.points() >= 2 && kind_of(analysis).is_some()
                }
                _ => false,
            })
    }
}

/// Whether `call` saved at least one swept curve that [`call_curves`] would
/// have kept, checked from its plots' files' metadata without decoding
/// their values. Used both for figure-covered omitted calls (`cv.om`) and
/// when [`read_with_omitted`] trims non-favoured calls past `budget`
/// (`cv.dr`) so failed simulations or operating-point-only calls are never
/// recorded as omitted or dropped for size.
fn call_has_curves(
    call: &Call,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    reader: &Reader,
) -> bool {
    let Some(invocation) = invocations.get(call.id().as_str()) else {
        return false;
    };
    reader.shown(invocation).is_ok_and(|shown| {
        shown
            .iter()
            .any(|simulated| reader.has_swept_analysis(simulated))
    })
}

/// The curves of `calls` of `pool`, those of `first` first; the rest while
/// their bytes stay at or below `budget`, else none of them, which `note`
/// says and `dropped` records per call.
///
/// # Safety
///
/// No file under `pool`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_runner::results`'s account).
pub unsafe fn read(
    pool: &Pool,
    calls: &[Call],
    first: &BTreeSet<Call>,
    budget: usize,
) -> proto::Curves {
    // SAFETY: this function's own contract.
    unsafe { read_with_omitted(pool, calls, first, &BTreeSet::new(), 0, budget) }
}

/// Like [`read`], skipping saved-vector decoding for calls in `omitted` (whose
/// type drew a non-panel-less figure without `--saved-curves`) so they cost
/// the budget only their omission record in `cv.om`, and charging against
/// `budget` starting from `used` (figures, operating points, and favoured
/// member samples already committed to the check).
///
/// # Safety
///
/// No file under `pool`'s results' directories may be modified or truncated
/// while this runs, as it reads plots through maps of their files
/// (`spec_runner::results`'s account).
pub(crate) unsafe fn read_with_omitted(
    pool: &Pool,
    calls: &[Call],
    first: &BTreeSet<Call>,
    omitted: &BTreeSet<(String, u32, String)>,
    used: usize,
    budget: usize,
) -> proto::Curves {
    let mut found = proto::Curves::default();
    let plan = match build_decode::decode::<Preparation>(&pool.plan) {
        Ok(plan) => plan,
        Err(error) => {
            found.note = format!("The pool's plan doesn't decode: {error}");
            return found;
        }
    };
    let invocations: HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation> =
        plan.invocations
            .iter()
            .map(|i| (i.id.as_str(), i))
            .collect();
    // SAFETY: this function's own contract, of `pool`'s results; the reader
    // and all that is read of it are gone before it returns.
    let reader = match unsafe { Reader::new(pool) } {
        Ok(reader) => reader,
        Err(why) => {
            found.note = format!("The pool's stages don't read: {why}");
            return found;
        }
    };
    let mut axes = Axes::default();
    let mut om_bytes = OmittedBytes::default();
    let (kept, rest): (Vec<&Call>, Vec<&Call>) = calls.iter().partition(|c| first.contains(*c));
    let mut out: Vec<proto::CallCurves> = Vec::new();
    let is_omitted = |call: &Call| {
        !omitted.is_empty()
            && omitted.contains(&(call.test.clone(), call.condition, call.measure.clone()))
    };
    for call in ordered(kept, &invocations, &reader) {
        let curves = if is_omitted(call) {
            call_omitted(call, &invocations, &reader)
        } else {
            call_curves(call, &invocations, &reader, &mut axes)
        };
        if curves.omitted_analyses {
            om_bytes.add(&curves.test, &curves.measure, curves.condition);
        }
        out.push(curves);
    }
    let before_rest = (out.len(), axes.values.len(), axes.bytes);
    let mut total = size(&out);
    let rest_ordered = ordered(rest, &invocations, &reader);
    let mut read_rest = 0usize;
    let total_used = |total: usize, axes_bytes: usize, om: usize| {
        used.saturating_add(total)
            .saturating_add(axes_bytes)
            .saturating_add(om)
    };
    let mut over =
        !rest_ordered.is_empty() && total_used(total, axes.bytes, om_bytes.bytes) > budget;
    if !over {
        for call in &rest_ordered {
            let curves = if is_omitted(call) {
                call_omitted(call, &invocations, &reader)
            } else {
                call_curves(call, &invocations, &reader, &mut axes)
            };
            read_rest += 1;
            if curves.omitted_analyses {
                om_bytes.add(&curves.test, &curves.measure, curves.condition);
            }
            total += size(std::slice::from_ref(&curves));
            out.push(curves);
            if total_used(total, axes.bytes, om_bytes.bytes) > budget {
                over = true;
                break;
            }
        }
    }
    if over {
        let mut dropped: BTreeSet<(String, u32, String)> = BTreeSet::new();
        for cc in &out[before_rest.0..] {
            if !cc.analyses.is_empty() {
                dropped.insert((cc.test.clone(), cc.condition, cc.measure.clone()));
            }
        }
        for call in &rest_ordered[read_rest..] {
            if !is_omitted(call) && call_has_curves(call, &invocations, &reader) {
                dropped.insert((call.test.clone(), call.condition, call.measure.clone()));
            }
        }
        out.truncate(before_rest.0);
        axes.truncate(before_rest.1, before_rest.2);
        found.budgeted = true;
        found.note = budget_note();
        found.dropped = dropped
            .into_iter()
            .map(|(test, condition, measure)| proto::DroppedCall {
                test,
                condition,
                measure,
                ..Default::default()
            })
            .collect();
    }
    out.sort_by(|a, b| (&a.test, a.condition, &a.measure).cmp(&(&b.test, b.condition, &b.measure)));
    found.calls = out;
    found.axes = axes.values;
    found
}

/// `calls` in the order of their sessions, so that a session of several is
/// read once for its members.
pub(crate) fn ordered<'c>(
    calls: Vec<&'c Call>,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    reader: &Reader,
) -> Vec<&'c Call> {
    let mut keyed: Vec<(String, &'c Call)> = calls
        .into_iter()
        .map(|call| {
            let file = invocations
                .get(call.id().as_str())
                .map(|invocation| reader.key(invocation))
                .unwrap_or_default();
            (file, call)
        })
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, call)| call).collect()
}

/// Length in ASCII bytes of base64 encoding `n` raw bytes.
fn base64_len(n: usize) -> usize {
    n.div_ceil(3) * 4
}

/// Length in UTF-8 bytes of `results_html::num(value)` (`null` or decimal float).
fn num_len(value: f64) -> usize {
    if value.is_finite() {
        format!("{value}").len()
    } else {
        4
    }
}

/// Length in ASCII digits of a non-negative integer in JSON.
fn u32_len(mut n: u32) -> usize {
    let mut digits = 1;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    digits
}

/// Embedded JSON/base64 bytes of one call's `cv.calls` entry as
/// `results_html::curves_json` writes it (0 for omitted or empty error-free
/// calls; omitted calls are accounted for separately by `OmittedBytes`).
fn call_embedded_size(call: &proto::CallCurves) -> usize {
    if call.omitted_analyses || (call.analyses.is_empty() && call.error.is_empty()) {
        return 0;
    }
    // ,"<test>/<condition>/<measure>":{"e":<js(error)>,"a":[...]}
    let mut bytes = crate::html::json_string(&format!(
        "{}/{}/{}",
        call.test, call.condition, call.measure
    ))
    .len()
        + crate::html::json_string(&call.error).len()
        + 15;
    for analysis in &call.analyses {
        // {"k":...,"t":...,"xn":...,"xu":...,"x":...,"s":[...]},
        bytes += crate::html::json_string(&analysis.kind).len()
            + crate::html::json_string(&analysis.title).len()
            + crate::html::json_string(&analysis.x_name).len()
            + crate::html::json_string(&crate::display::unit(&analysis.x_unit)).len()
            + u32_len(analysis.axis)
            + 36;
        // ,"r":[[<series>,<mean>,[<nodes>],[<weights>],<vector>],...]: each
        // node and weight with the comma or `]` after it, and each binding
        // with its brackets, its fields' commas and the comma or `]` after
        // it, 9.
        if !analysis.readings.is_empty() {
            bytes += 6;
            for reading in &analysis.readings {
                bytes += crate::html::json_string(&reading.series).len()
                    + crate::html::json_string(&reading.vector).len()
                    + crate::html::json_string(&reading.mean).len()
                    + reading
                        .nodes
                        .iter()
                        .map(|node| crate::html::json_string(node).len() + 1)
                        .sum::<usize>()
                    + reading
                        .weights
                        .iter()
                        .map(|weight| num_len(*weight) + 1)
                        .sum::<usize>()
                    + 9;
            }
        }
        for series in &analysis.series {
            // [<vector>,<unit>,<part>,<values>],
            let values = match &series.values {
                Some(proto::series::Values::F32(raw)) => 6 + base64_len(raw.len()),
                Some(proto::series::Values::Q16(q)) => {
                    8 + num_len(q.low) + num_len(q.high) + base64_len(q.values.len())
                }
                Some(proto::series::Values::Constant(c)) => 4 + num_len(*c),
                None => 8,
            };
            bytes += crate::html::json_string(&series.vector).len()
                + crate::html::json_string(&crate::display::unit(&series.unit)).len()
                + crate::html::json_string(&series.part).len()
                + 6
                + values;
        }
    }
    bytes
}

/// The embedded JSON/base64 bytes that `calls`' non-omitted entries add to `cv.calls`.
fn size(calls: &[proto::CallCurves]) -> usize {
    calls.iter().map(call_embedded_size).sum()
}

/// JSON bytes that `"om":{"<test>/<measure>":[<cond>,...]}` adds for calls
/// whose saved vectors are omitted in favour of their type's figure.
#[derive(Default)]
struct OmittedBytes {
    groups: BTreeSet<(String, String)>,
    bytes: usize,
}

impl OmittedBytes {
    fn add(&mut self, test: &str, measure: &str, condition: u32) {
        if self.bytes == 0 {
            self.bytes = 7; // ,"om":{}
        }
        if self.groups.insert((test.to_string(), measure.to_string())) {
            // "<test>/<measure>":[],
            self.bytes += test.len() + measure.len() + 7;
        }
        self.bytes += condition.to_string().len() + 1;
    }
}

/// The embedded JSON/base64 bytes that `curves` holds: its non-omitted calls,
/// shared base64 axes, and omission record.
pub(crate) fn bytes(curves: &proto::Curves) -> usize {
    let mut om = OmittedBytes::default();
    for call in &curves.calls {
        if call.omitted_analyses {
            om.add(&call.test, &call.measure, call.condition);
        }
    }
    let axes_bytes: usize = curves.axes.iter().map(|a| base64_len(a.len()) + 3).sum();
    size(&curves.calls) + axes_bytes + om.bytes
}

fn call_omitted(
    call: &Call,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    reader: &Reader,
) -> proto::CallCurves {
    proto::CallCurves {
        test: call.test.clone(),
        condition: call.condition,
        measure: call.measure.clone(),
        omitted_analyses: call_has_curves(call, invocations, reader),
        ..Default::default()
    }
}

/// The abscissae that the analyses share, each once.
#[derive(Default)]
struct Axes {
    values: Vec<Vec<u8>>,
    index: HashMap<Vec<u8>, u32>,
    bytes: usize,
}

impl Axes {
    fn add(&mut self, values: &[f64]) -> u32 {
        let bytes = f32_bytes(values);
        if let Some(&found) = self.index.get(&bytes) {
            return found;
        }
        let at = u32::try_from(self.values.len()).unwrap_or(u32::MAX);
        // "<base64>",
        self.bytes += base64_len(bytes.len()) + 3;
        self.index.insert(bytes.clone(), at);
        self.values.push(bytes);
        at
    }

    fn truncate(&mut self, count: usize, bytes: usize) {
        for dropped in self.values.drain(count..) {
            self.index.remove(&dropped);
        }
        self.bytes = bytes;
    }
}

fn call_curves(
    call: &Call,
    invocations: &HashMap<&str, &preparation_rust_proto::ledare::spec::PreparedInvocation>,
    reader: &Reader,
    axes: &mut Axes,
) -> proto::CallCurves {
    let mut found = proto::CallCurves {
        test: call.test.clone(),
        condition: call.condition,
        measure: call.measure.clone(),
        ..Default::default()
    };
    let Some(invocation) = invocations.get(call.id().as_str()) else {
        found.error = "the pool's plan has no such call".to_string();
        return found;
    };
    let shown = match reader.shown(invocation) {
        Ok(shown) => shown,
        Err(why) => {
            found.error = why;
            return found;
        }
    };
    let sessions: Vec<Result<Session, String>> = shown
        .iter()
        .map(|simulated| reader.session(simulated))
        .collect();
    // A call whose simulation failed gives its error in place of its
    // curves: an abort's words before those of an analysis that followed
    // one (`stages::worse`).
    let mut failed: Option<(usize, Failed)> = None;
    for (at, (simulated, session)) in shown.iter().zip(&sessions).enumerate() {
        if let Ok(session) = session
            && let Some(failure) = stages::failure(simulated, session)
        {
            let kept = failed.as_ref().map(|(_, kept)| kept.clone());
            if stages::worse(kept.clone(), failure) != kept {
                failed = Some((at, failure.clone()));
            }
        }
    }
    if let Some((at, failure)) = failed {
        found.error = stages::failed_error(&shown[at], &failure);
        return found;
    }
    for (simulated, session) in shown.iter().zip(sessions) {
        let session = match session {
            Ok(session) => session,
            Err(why) => {
                found.error = why;
                continue;
            }
        };
        let analyses = &simulated.simulation.analyses;
        let files: &[String] = simulated
            .located
            .outputs
            .as_option()
            .map(|outputs| outputs.analyses.as_slice())
            .unwrap_or_default();
        if files.len() != analyses.len() {
            found.error = format!(
                "a simulation of {} analyses, of which its index names {} plots",
                analyses.len(),
                files.len()
            );
            continue;
        }
        // Its readings of a voltage at a terminal or a port, by their
        // bindings, whose means its curves show.
        let reads = match reads_of(simulated) {
            Ok(reads) => reads,
            Err(why) => {
                found.error = why;
                continue;
            }
        };
        // Each analysis's plot opened as it is reached: one that doesn't
        // read is its call's sentence, and the others' curves are kept; a
        // file of no plot gives no curve, as a raw file of none.
        for (analysis, file) in analyses.iter().zip(files) {
            match session.plot(file) {
                Ok(Some(Opened::Plot(plot))) => match curves_of(analysis, &plot, axes, &reads) {
                    Ok(curves) => found.analyses.extend(curves),
                    Err(why) => found.error = why,
                },
                Ok(Some(Opened::Empty)) => {}
                Ok(None) => {
                    found.error = format!("{} has no output {file}", session.name());
                }
                Err(why) => found.error = why.to_string(),
            }
        }
    }
    found
}

/// Bytes of `values` as float32 little-endian.
fn f32_bytes(values: &[f64]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|v| (*v as f32).to_le_bytes())
        .collect()
}

/// The uint16 of a quantized series that isn't a value: a gap, a point that
/// had none (js/data.mjs, `valuesOf`).
pub(crate) const GAP: u16 = u16::MAX;

/// `values` as a series: one number where they are all one, else as uint16
/// between their least and greatest finite values, 0 to 65534, a value
/// that isn't finite a gap, 65535, which the script draws as one; or
/// float32 where `exact`, which holds a NaN as it is.
fn series(vector: &str, unit: &str, part: &str, values: &[f64], exact: bool) -> proto::Series {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let values_of = if finite.is_empty() {
        proto::series::Values::Constant(f64::NAN)
    } else if low == high && finite.len() == values.len() {
        proto::series::Values::Constant(low)
    } else if exact {
        proto::series::Values::F32(f32_bytes(values))
    } else {
        let span = high - low;
        let bytes = values
            .iter()
            .flat_map(|v| {
                let q = if v.is_finite() {
                    ((v - low) / span * 65534.0).round().clamp(0.0, 65534.0) as u16
                } else {
                    GAP
                };
                q.to_le_bytes()
            })
            .collect();
        proto::series::Values::Q16(Box::new(proto::Quantized {
            low,
            high,
            values: bytes,
            ..Default::default()
        }))
    };
    proto::Series {
        vector: vector.to_string(),
        unit: unit.to_string(),
        part: part.to_string(),
        values: Some(values_of),
        ..Default::default()
    }
}

/// The unit that a page shows of a vector of the unit `unit`, which its
/// plot's file states: none of a quantity of none, `1`.
fn unit_of(unit: &str) -> &str {
    if unit == "1" { "" } else { unit }
}

/// Which points of curves of `columns`, all of `n` points, a page keeps: all
/// of them up to `most`, else of each of as many buckets as keep at most
/// `most` points, each column's least and greatest, so that peaks and edges
/// survive; and the first and the last.
pub fn kept(columns: &[Vec<f64>], n: usize, most: usize) -> Vec<usize> {
    if n <= most {
        return (0..n).collect();
    }
    let mut buckets = most / 2;
    loop {
        let mut chosen = BTreeSet::from([0, n - 1]);
        for b in 0..buckets {
            let start = b * n / buckets;
            let end = ((b + 1) * n / buckets).max(start + 1);
            for column in columns {
                let slice = &column[start..end];
                let at = |better: fn(f64, f64) -> bool| {
                    let mut best = 0;
                    for (i, v) in slice.iter().enumerate() {
                        if v.is_finite() && (!slice[best].is_finite() || better(*v, slice[best])) {
                            best = i;
                        }
                    }
                    start + best
                };
                chosen.insert(at(|a, b| a < b));
                chosen.insert(at(|a, b| a > b));
            }
        }
        if chosen.len() <= most + 2 || buckets <= 1 {
            return chosen.into_iter().collect();
        }
        buckets = (buckets * 2 / 3).max(1);
    }
}

/// The rms of `density` summed from the first frequency up to each, as each
/// segment between two points a power law (exact of white and of 1/f
/// noise), or of a zero end linear in density.
pub fn summed(frequency: &[f64], density: &[f64]) -> Vec<f64> {
    let mut total = 0.0;
    let mut out = Vec::with_capacity(frequency.len());
    out.push(0.0);
    for k in 1..frequency.len().min(density.len()) {
        let (f0, f1, s0, s1) = (frequency[k - 1], frequency[k], density[k - 1], density[k]);
        total += segment_power(f0, f1, s0, s1);
        out.push(total.sqrt());
    }
    out
}

/// The integral of the density's square over one segment.
fn segment_power(f0: f64, f1: f64, s0: f64, s1: f64) -> f64 {
    if f1 <= f0 {
        return 0.0;
    }
    if s0 > 0.0 && s1 > 0.0 && f0 > 0.0 {
        // s(f) = s0 (f / f0)^a: the integral is s0² f0 ln(r) (e^x - 1) / x
        // with r = f1 / f0 and x = (2a + 1) ln(r) = 2 ln(s1 / s0) + ln(r).
        let log_r = (f1 / f0).ln();
        let x = 2.0 * (s1 / s0).ln() + log_r;
        let factor = if x.abs() < 1e-8 {
            1.0 + x / 2.0 + x * x / 6.0
        } else {
            x.exp_m1() / x
        };
        return s0 * s0 * f0 * log_r * factor;
    }
    (f1 - f0) / 3.0 * (s0 * s0 + s0 * s1 + s1 * s1)
}

/// What an analysis is, and its title, of the analyses that sweep
/// something: an AC analysis, a DC sweep of its source, a transient or
/// noise.
fn kind_of(analysis: &compile::Analysis) -> Option<(&'static str, String)> {
    use compile::analysis::Kind;
    match &analysis.kind {
        Some(Kind::Ac(_)) => Some(("ac", "AC analysis".to_string())),
        Some(Kind::Dc(dc)) => {
            let source = if dc.source.is_empty() {
                "its source"
            } else {
                dc.source.as_str()
            };
            Some(("dc", format!("DC sweep of {source}")))
        }
        Some(Kind::Tran(_)) => Some(("tran", "Transient analysis".to_string())),
        Some(Kind::Noise(_)) => Some(("noise", "Noise analysis".to_string())),
        Some(Kind::Op(_)) | None => None,
    }
}

/// A vector's values, copied out of its plot: real, or of a complex plot,
/// each its real and imaginary parts.
enum Copied {
    Real(Vec<f64>),
    Complex(Vec<(f64, f64)>),
}

/// The values of the vector at `index` of `plot`.
fn values_of(plot: &Waveforms, index: usize) -> Result<Copied, String> {
    Ok(match plot.vector(index).map_err(|e| e.to_string())? {
        Values::Real(series) => Copied::Real(series.to_vec()),
        Values::Complex { real, imaginary } => {
            Copied::Complex(real.to_vec().into_iter().zip(imaginary.to_vec()).collect())
        }
    })
}

/// A simulation's reading of a voltage at a device's terminal or an
/// instance's port, as its curve shows it: the label of its path's voltage,
/// the mean that it is in words, and each node's vector's label, none of the
/// testbench's ground, with its weight, in their order.
pub(crate) struct Read {
    pub vector: String,
    pub mean: String,
    pub terms: Vec<(Option<String>, f64)>,
}

/// The readings of `simulated`, by their bindings' labels (`stages::Labels`),
/// each with its path's voltage's label; or why its bindings don't give them.
fn reads_of(simulated: &Simulated) -> Result<Vec<Read>, String> {
    let labels = stages::Labels::of(simulated)?;
    labels
        .readings()
        .iter()
        .map(|(path, reading)| {
            let parts = circuit_references::Reference::split(path).parts();
            Ok(Read {
                vector: sim_label::label("voltage", &parts).map_err(|error| error.to_string())?,
                mean: reading.mean.clone(),
                terms: reading.terms.clone(),
            })
        })
        .collect()
}

/// The key of the series of a reading whose path's voltage is labelled
/// `label`, `mean:v(DUT/M1.d)`: no saved vector's label, which starts with
/// its quantity, `v(` or `i(`, so that a saved node of the reading's label
/// doesn't shadow its series in the curve tab, which chooses a series by
/// its key (`ReadingCurve.series`).
pub(crate) fn reading_key(label: &str) -> String {
    format!("mean:{label}")
}

/// The values of `read`, a reading, of `plot`: the weighted sum of its
/// nodes' vectors, each part apart, in their order, a node of the ground's
/// adding nothing, and none of weight 0 either, which the binding keeps:
/// its product of a negative value would be -0.0, which an AC curve's phase
/// (`atan2`) reads as 180°; a reading of the ground alone, or of no weight
/// elsewhere, zeros of `points` points, complex of a complex plot, so that
/// an AC analysis's curve of it has its magnitude and its phase as any
/// vector's.
fn read_of(plot: &Waveforms, read: &Read, points: usize) -> Result<Copied, String> {
    let mut real: Option<Vec<f64>> = None;
    let mut complex: Option<Vec<(f64, f64)>> = None;
    for (label, weight) in &read.terms {
        let Some(label) = label else {
            continue;
        };
        let index = plot.last(label).ok_or_else(|| {
            format!(
                "the plot has no vector {label} of the reading {}",
                read.vector
            )
        })?;
        if *weight == 0.0 {
            continue;
        }
        match values_of(plot, index)? {
            Copied::Real(values) => {
                let part: Vec<f64> = values.iter().map(|value| weight * value).collect();
                real = Some(match real {
                    None => part,
                    Some(sum) => sum.iter().zip(&part).map(|(a, b)| a + b).collect(),
                });
            }
            Copied::Complex(values) => {
                let part: Vec<(f64, f64)> = values
                    .iter()
                    .map(|(re, im)| (weight * re, weight * im))
                    .collect();
                complex = Some(match complex {
                    None => part,
                    Some(sum) => sum
                        .iter()
                        .zip(&part)
                        .map(|(a, b)| (a.0 + b.0, a.1 + b.1))
                        .collect(),
                });
            }
        }
    }
    Ok(match (complex, real) {
        (Some(values), _) => Copied::Complex(values),
        (None, Some(values)) => Copied::Real(values),
        (None, None) if plot.complex() => Copied::Complex(vec![(0.0, 0.0); points]),
        (None, None) => Copied::Real(vec![0.0; points]),
    })
}

/// The curves of `analysis`'s plot, `plot`: of each vector after its first
/// by its position, its first the x axis; and of each of `reads`, its
/// simulation's readings, its own series, the weighted mean of its nodes'
/// vectors, under its path's label, and its binding.
fn curves_of(
    analysis: &compile::Analysis,
    plot: &Waveforms,
    axes: &mut Axes,
    reads: &[Read],
) -> Result<Vec<proto::AnalysisCurve>, String> {
    let mut out = Vec::new();
    let Some((kind, title)) = kind_of(analysis) else {
        return Ok(out);
    };
    let vectors = plot.vectors();
    if vectors.len() < 2 || plot.points() < 2 {
        return Ok(out);
    }
    // The x axis, the first vector of its name, its real parts.
    let x = match plot.first(&vectors[0].name) {
        Some(index) => match values_of(plot, index)? {
            Copied::Real(values) => values,
            Copied::Complex(values) => values.into_iter().map(|(re, _)| re).collect(),
        },
        None => Vec::new(),
    };
    let (x_name, x_unit) = match kind {
        "dc" => (
            title.trim_start_matches("DC sweep of ").to_string(),
            unit_of(&vectors[0].unit).to_string(),
        ),
        "tran" => ("time".to_string(), "s".to_string()),
        _ => ("frequency".to_string(), "Hz".to_string()),
    };
    // Each vector's columns as stored, before thinning.
    let mut columns: Vec<(String, String, String, Vec<f64>, bool)> = Vec::new();
    for (index, variable) in vectors.iter().enumerate().skip(1) {
        match values_of(plot, index)? {
            Copied::Complex(values) => {
                let unit = unit_of(&variable.unit).to_string();
                let db: Vec<f64> = values
                    .iter()
                    .map(|(re, im)| 20.0 * re.hypot(*im).max(1e-30).log10())
                    .collect();
                columns.push((
                    variable.name.clone(),
                    format!("dB{unit}"),
                    "db".into(),
                    db,
                    false,
                ));
                columns.push((
                    variable.name.clone(),
                    "°".into(),
                    "phase".into(),
                    unwrapped(&values),
                    false,
                ));
            }
            Copied::Real(values) if kind == "noise" => {
                columns.push((
                    variable.name.clone(),
                    "V/Hz^(1/2)".into(),
                    String::new(),
                    values.clone(),
                    true,
                ));
                columns.push((
                    variable.name.clone(),
                    "V".into(),
                    "sum".into(),
                    summed(&x, &values),
                    true,
                ));
            }
            Copied::Real(values) => {
                columns.push((
                    variable.name.clone(),
                    unit_of(&variable.unit).to_string(),
                    String::new(),
                    values,
                    false,
                ));
            }
        }
    }
    // Each reading's own series, the weighted mean of its nodes, beside
    // the plot's; none of a noise analysis's plot, which holds no node.
    let mut readings = Vec::new();
    if kind != "noise" {
        for read in reads {
            let key = reading_key(&read.vector);
            match read_of(plot, read, x.len())? {
                Copied::Complex(values) => {
                    let db: Vec<f64> = values
                        .iter()
                        .map(|(re, im)| 20.0 * re.hypot(*im).max(1e-30).log10())
                        .collect();
                    columns.push((key.clone(), "dBV".into(), "db".into(), db, false));
                    columns.push((
                        key.clone(),
                        "°".into(),
                        "phase".into(),
                        unwrapped(&values),
                        false,
                    ));
                }
                Copied::Real(values) => {
                    columns.push((key.clone(), "V".into(), String::new(), values, false));
                }
            }
            readings.push(proto::ReadingCurve {
                series: key,
                vector: read.vector.clone(),
                mean: read.mean.clone(),
                nodes: (read.terms.iter())
                    .map(|(label, _)| label.clone().unwrap_or_default())
                    .collect(),
                weights: read.terms.iter().map(|(_, weight)| *weight).collect(),
                ..Default::default()
            });
        }
    }
    let all: Vec<Vec<f64>> = columns.iter().map(|c| c.3.clone()).collect();
    let points = kept(&all, x.len(), MOST_POINTS);
    let pick = |values: &[f64]| points.iter().map(|&i| values[i]).collect::<Vec<f64>>();
    let axis = axes.add(&pick(&x));
    out.push(proto::AnalysisCurve {
        kind: kind.to_string(),
        title,
        x_name,
        x_unit,
        axis,
        series: columns
            .iter()
            .map(|(vector, unit, part, values, exact)| {
                series(vector, unit, part, &pick(values), *exact)
            })
            .collect(),
        readings,
        ..Default::default()
    });
    Ok(out)
}

/// The phase of `values` in degrees, unwrapped along the sweep.
fn unwrapped(values: &[(f64, f64)]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(values.len());
    for (re, im) in values {
        let mut phase = im.atan2(*re).to_degrees();
        if let Some(previous) = out.last() {
            while phase - previous > 180.0 {
                phase -= 360.0;
            }
            while phase - previous < -180.0 {
                phase += 360.0;
            }
        }
        out.push(phase);
    }
    out
}

#[cfg(test)]
#[path = "curves_tests.rs"]
mod tests;
