// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared pool-check and electromigration inheritance comparison for the
//! sign-off judge, the sign-off table, and the sign-off view
//! (`docs/proposals/done/inherited_shortfalls.md`, Step 4).
//!
//! Covers all eight participating pool checks:
//! - `electromigration` (per over-limit `WireCurrent`)
//! - `voltages` (per failing `VoltageFinding` in `terminals` / `transients`,
//!   excluding `supplies`, `needs_statement`, and `stale_forward_bias`)
//! - `hot_carriers` (per failing `HotCarrierFinding`, with
//!   `aging_critical_from_child` required for `aging_critical`)
//! - `resistor_currents` and `preferred_resistor_currents` (per failing
//!   `ResistorCurrentFinding`)
//! - `poly_currents` and `narrow_poly` (per failing `PolyRun`)
//! - `high_voltage_wells` (per unmarked `WellPart` on a failing `WellFinding`)
//!
//! `diode_bias` is explicitly excluded: no listing accepts a forward-biased
//! diode over its figure, so every level judges every diode as today.
//!
//! All six inheritance rules are enforced identically for judge and table:
//! 1. **The holder**: a single direct (level-1) instance holds the atom.
//! 2. **The exact child**: `(instance, field, child)` is present in the
//!    parent's verified `SignoffReport.tested_children` and matches a unique
//!    loaded child baseline for `field` on the same PDK. Pool checks read no
//!    fill, so `SignoffReport.removed_fill` retains the baseline.
//! 3. **The same finding**: the atom matches a failing atom in the child's own
//!    report in the child's own top-cell frame. For geometric pool checks
//!    (`electromigration`, `poly_currents`/`narrow_poly`, `high_voltage_wells`),
//!    child-owned atoms (`instance.is_empty()`) are already in the child's
//!    top-cell frame, while nested child atoms (`!instance.is_empty()`) are
//!    lifted into the direct child's top-cell frame through their recorded
//!    `PlacementTransform` (enabling 3-level `Top -> Mid -> Leaf` chaining and
//!    failing closed if `transform` is unset, invalid, or overflows).
//! 4. **The same effective inputs**: parent and child agree exactly on every
//!    estimate (declined status and overridden figures) and every applicable
//!    `transient_figure` relevant to the finding, and the child's raw finding
//!    still falls short under the child's own `EffectiveInputs`. Transient
//!    voltage findings judged against an overridden `own_figure` fail closed
//!    because `past` duration is measured against the raw limit, not the
//!    overridden figure.
//! 5. **No worse, without tolerance**: exact comparison (`<=` / `>=`, finite)
//!    on every component (including both peak and duty/duration on `voltages`).
//! 6. **A valid baseline**: the child did not opt out (`unchecked`), its report
//!    is neither unchecked nor unanswered, and it reports no error.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::Rect;
use electromigration_report_rust_proto::ledare::{
    CrossSectionSpan, ElectromigrationReport, WireCurrent,
};
use exceptions_rust_proto::ledare::EffectiveInputs;
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellPart};
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Dict, Taken};
use placement_transform_rust_proto::ledare::PlacementTransform;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use pool_reading::InheritanceNotes;
use python_format::format_general;
use report_rust_proto::ledare::TestedChild;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

#[cfg(test)]
#[path = "pool_inheritance_tests.rs"]
mod tests;

/// A loaded direct laid-out child's baseline for one pool check on one PDK.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolChildBaseline<'a, R> {
    /// Declared child field name (matches `TestedChild.field`).
    pub field: &'a str,
    /// Child target label (matches `TestedChild.target`).
    pub target: &'a str,
    /// Child's reason-free `EffectiveInputs` on this PDK.
    pub inputs: &'a EffectiveInputs,
    /// Child's raw pool report on this PDK.
    pub report: &'a R,
}

/// Inputs to the shared pool-check inheritance comparison on one PDK.
#[derive(Clone, Debug)]
pub struct PoolInheritanceInputs<'a, R> {
    /// Verified direct laid-out children from parent's `SignoffReport.tested_children`.
    /// When empty, Rule 2 cannot be established and nothing is inherited.
    pub tested_children: &'a [TestedChild],
    /// Parent's own reason-free `EffectiveInputs` on this PDK.
    /// When `None`, Rule 4 cannot be established and nothing is inherited.
    pub self_inputs: Option<&'a EffectiveInputs>,
    /// Loaded direct laid-out children's baselines for this check on this PDK.
    pub children: Vec<PoolChildBaseline<'a, R>>,
}

impl<R> Default for PoolInheritanceInputs<'_, R> {
    fn default() -> Self {
        Self {
            tested_children: &[],
            self_inputs: None,
            children: Vec::new(),
        }
    }
}

/// Per-child target summary of inherited findings on a pool check or table row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedChildSummary {
    /// Child Bazel target label (e.g. `//blocks/inverter:inverter`).
    pub target: String,
    /// Direct (level-1) instance names of this child contributing inherited
    /// findings, sorted in canonical natural order, each once.
    pub instances: Vec<String>,
    /// Number of inherited findings (1-to-1 with table `Item`s) attributed to
    /// `target`.
    pub count: i64,
}

/// Detail for a parent-owned finding that worsened a verified child's own
/// finding at the same atom, used to quote the child's own figure beside the
/// parent's in failure messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorseThanChild {
    /// Child Bazel target label.
    pub child: String,
    /// Direct instance holding the worsened finding.
    pub instance: String,
    /// Formatted measurement from the child's own report.
    pub child_value: String,
    /// Optional unit of the child measurement.
    pub unit: String,
}

impl WorseThanChild {
    /// Human-readable suffix appended to unlisted / beyond failure wording
    /// (matching `answers_reading::inheritance::WorseThanChild::words`).
    pub fn words(&self) -> String {
        if self.unit.is_empty() {
            format!(
                " (worse than `{}`'s own sign-off, which measures {})",
                self.child, self.child_value
            )
        } else {
            format!(
                " (worse than `{}`'s own sign-off, which measures {} {})",
                self.child, self.child_value, self.unit
            )
        }
    }
}

/// Result of running the shared pool-check inheritance comparison on a report.
#[derive(Clone, Debug, PartialEq)]
pub struct PoolOutcome<R, I> {
    /// Parent-owned residual report after excising inherited findings/atoms.
    pub residual: R,
    /// Per-child summaries in deterministic target order (only children with
    /// `count > 0`).
    pub inherited_children: Vec<InheritedChildSummary>,
    /// Typed inherited records (1-to-1 with inherited table items).
    pub inherited: Vec<I>,
    /// Map `item -> sorted unique child targets` for stale-listing messages.
    pub inherited_items: BTreeMap<String, Vec<String>>,
    /// Map `item -> WorseThanChild` for items whose worst remaining finding
    /// worsened a verified child's baseline.
    pub worse_than_child: BTreeMap<String, WorseThanChild>,
}

impl<R: Default, I> Default for PoolOutcome<R, I> {
    fn default() -> Self {
        Self {
            residual: R::default(),
            inherited_children: Vec::new(),
            inherited: Vec::new(),
            inherited_items: BTreeMap::new(),
            worse_than_child: BTreeMap::new(),
        }
    }
}

impl<R, I> PoolOutcome<R, I> {
    /// Converts `inherited_items` and `worse_than_child` into the shared
    /// `pool_reading::InheritanceNotes` consumed by each check's
    /// `known_problems_with_notes` / `known_issues_with_notes`.
    pub fn notes(&self) -> InheritanceNotes {
        InheritanceNotes {
            inherited_items: self.inherited_items.clone(),
            worse_than_child: self
                .worse_than_child
                .iter()
                .map(|(k, w)| (k.clone(), w.words()))
                .collect(),
        }
    }
}

/// Canonical natural sort key alternating `Text` and `Number` (matching
/// `inheritance::natural_set` and `signoff_table::words::natural_set`).
fn natural_key(name: &str) -> Vec<signoff_items::NamePart> {
    let parts = signoff_items::natural(name);
    let mut key = Vec::with_capacity(parts.len() + 2);
    for part in parts {
        let number = matches!(part, signoff_items::NamePart::Number(..));
        if number == (key.len() % 2 == 0) {
            key.push(signoff_items::NamePart::Text(String::new()));
        }
        key.push(part);
    }
    if key.len() % 2 == 0 {
        key.push(signoff_items::NamePart::Text(String::new()));
    }
    key
}

/// Distinct `items` in canonical natural order, breaking ties (such as `"X01"`
/// and `"X1"`) by full-string code-point order.
pub fn natural_set(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, String)> = items
        .into_iter()
        .filter(|item| seen.insert(item.clone()))
        .map(|item| (natural_key(&item), item))
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// Summarizes `(child_target, direct_instance)` pairs into deterministic
/// `InheritedChildSummary` entries sorted by target label.
pub fn summarize_inherited<'a>(
    pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<InheritedChildSummary> {
    let mut by_target: BTreeMap<String, (Vec<String>, i64)> = BTreeMap::new();
    for (target, instance) in pairs {
        let entry = by_target.entry(target.to_owned()).or_default();
        if !instance.is_empty() {
            entry.0.push(instance.to_owned());
        }
        entry.1 += 1;
    }
    by_target
        .into_iter()
        .map(|(target, (instances, count))| InheritedChildSummary {
            target,
            instances: natural_set(instances),
            count,
        })
        .collect()
}

fn record_inherited_item(
    map: &mut BTreeMap<String, BTreeSet<String>>,
    item: impl Into<String>,
    child: &str,
) {
    map.entry(item.into()).or_default().insert(child.to_owned());
}

fn finalize_inherited_items(
    map: BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, Vec<String>> {
    map.into_iter()
        .map(|(k, set)| (k, set.into_iter().collect()))
        .collect()
}

/// Normalizes finite float bits (`-0.0` -> `+0.0`); returns `None` for NaN so
/// NaN never matches anything.
fn finite_bits(v: f64) -> Option<u64> {
    v.is_finite().then(|| (v + 0.0).to_bits())
}

/// Exact canonical sorted rectangles `(x0, y0, x1, y1)` in nm.
type RectKey = (i64, i64, i64, i64);

fn sorted_rects(rects: &[Rect]) -> Vec<RectKey> {
    let mut out: Vec<RectKey> = rects.iter().map(|r| (r.x0, r.y0, r.x1, r.y1)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Applies `PlacementTransform` (mirror y first when `mirror`, then CCW
/// rotation by `rotation` in `{0, 90, 180, 270}`, then translate by `(x, y)`),
/// failing closed (`None`) on invalid rotation or 64-bit overflow.
fn transform_point(t: &PlacementTransform, x: i64, y: i64) -> Option<(i64, i64)> {
    let xi = i128::from(x);
    let yi = if t.mirror {
        -i128::from(y)
    } else {
        i128::from(y)
    };
    let (rx, ry) = match t.rotation {
        0 => (xi, yi),
        90 => (-yi, xi),
        180 => (-xi, -yi),
        270 => (yi, -xi),
        _ => return None,
    };
    let tx = i64::try_from(rx + i128::from(t.x)).ok()?;
    let ty = i64::try_from(ry + i128::from(t.y)).ok()?;
    Some((tx, ty))
}

fn apply_placement_rect(t: &PlacementTransform, r: &Rect) -> Option<RectKey> {
    let (ax, ay) = transform_point(t, r.x0, r.y0)?;
    let (bx, by) = transform_point(t, r.x1, r.y1)?;
    Some((ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)))
}

/// Returns canonically sorted `(x0, y0, x1, y1)` rectangles in the reporting
/// cell's top-cell frame: unchanged when `instance` is empty, or lifted through
/// `transform` when `instance` is non-empty (failing closed when `rects` is
/// empty or `transform` is unset/invalid/overflows).
fn lift_rects(
    rects: &[Rect],
    instance: &str,
    transform: Option<&PlacementTransform>,
) -> Option<Vec<RectKey>> {
    if rects.is_empty() {
        return None;
    }
    if instance.is_empty() {
        return Some(sorted_rects(rects));
    }
    let t = transform?;
    let mut out: Vec<RectKey> = rects
        .iter()
        .map(|r| apply_placement_rect(t, r))
        .collect::<Option<_>>()?;
    out.sort_unstable();
    out.dedup();
    Some(out)
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn canonical_rational(floor: i128, rem: u64, den: u64) -> Option<(i128, u64, u64)> {
    if den == 0 {
        return None;
    }
    let extra = rem / den;
    let rem = rem % den;
    let floor = floor.checked_add(i128::from(extra))?;
    if rem == 0 {
        Some((floor, 0, 1))
    } else {
        let g = gcd_u64(rem, den);
        Some((floor, rem / g, den / g))
    }
}

fn neg_rational(floor: i128, rem: u64, den: u64) -> Option<(i128, u64, u64)> {
    let (f, r, d) = canonical_rational(floor, rem, den)?;
    if r == 0 {
        Some((f.checked_neg()?, 0, 1))
    } else {
        Some((f.checked_neg()?.checked_sub(1)?, d - r, d))
    }
}

fn add_rational_i64(floor: i128, rem: u64, den: u64, offset: i64) -> Option<(i64, u64, u64)> {
    let (f, r, d) = canonical_rational(floor, rem, den)?;
    let out_f = i64::try_from(f.checked_add(i128::from(offset))?).ok()?;
    Some((out_f, r, d))
}

/// Returns whether parent and child have identical effective inputs on estimate
/// `est` (declined status and exact overridden figures, scalar and named).
fn effective_estimate_matches(
    parent: &EffectiveInputs,
    child: &EffectiveInputs,
    est: &str,
) -> bool {
    let p_decl = parent.declined.iter().any(|d| d == est);
    let c_decl = child.declined.iter().any(|d| d == est);
    if p_decl != c_decl {
        return false;
    }
    let p_ovr = parent.overridden.iter().find(|o| o.estimate == est);
    let c_ovr = child.overridden.iter().find(|o| o.estimate == est);
    match (p_ovr, c_ovr) {
        (None, None) => true,
        (Some(po), Some(co)) => {
            po.figures.len() == co.figures.len()
                && po.figures.iter().zip(&co.figures).all(|(pf, cf)| {
                    pf.name == cf.name
                        && finite_bits(pf.value).is_some()
                        && finite_bits(pf.value) == finite_bits(cf.value)
                })
        }
        _ => false,
    }
}

/// Returns whether parent and child have identical effective `transient_figure`
/// for `device_class` (both absent, or both present with identical `peak` and
/// `duty`).
fn effective_transient_matches(
    parent: &EffectiveInputs,
    child: &EffectiveInputs,
    device_class: &str,
) -> bool {
    let p_tf = parent
        .transient_figures
        .iter()
        .find(|tf| tf.device_class == device_class);
    let c_tf = child
        .transient_figures
        .iter()
        .find(|tf| tf.device_class == device_class);
    match (p_tf, c_tf) {
        (None, None) => true,
        (Some(p), Some(c)) => {
            finite_bits(p.peak).is_some()
                && finite_bits(p.duty).is_some()
                && finite_bits(p.peak) == finite_bits(c.peak)
                && finite_bits(p.duty) == finite_bits(c.duty)
        }
        _ => false,
    }
}

/// Converts a child's `EffectiveInputs` into a `listing::Taken` filtered to the
/// estimate names `relevant` referenced by one pool check's report.
fn effective_inputs_to_taken(inputs: &EffectiveInputs, relevant: &HashSet<&str>) -> Taken {
    let mut taken = Taken::default();
    for name in &inputs.declined {
        if relevant.contains(name.as_str()) {
            taken.declined.set(name, "declined".to_owned());
        }
    }
    for ovr in &inputs.overridden {
        if !relevant.contains(ovr.estimate.as_str()) {
            continue;
        }
        taken.overridden.set(&ovr.estimate, "override".to_owned());
        let mut figs: Dict<f64> = Dict::new();
        for fig in &ovr.figures {
            figs.set(&fig.name, fig.value);
        }
        taken.figures.set(&ovr.estimate, figs);
    }
    taken
}

/// Converts a child's `EffectiveInputs.transient_figures` into the `Dict`
/// expected by `voltages_reading::hold`.
fn effective_inputs_to_transients(
    inputs: &EffectiveInputs,
) -> Dict<voltages_reading::TransientFigure> {
    let mut out = Dict::new();
    for tf in &inputs.transient_figures {
        out.set(
            &tf.device_class,
            voltages_reading::TransientFigure {
                peak: tf.peak,
                duty: tf.duty,
                why: "effective".to_owned(),
            },
        );
    }
    out
}

/// Returns whether a child's `EffectiveInputs` opts out of `check` (either
/// directly or via `"electromigration"`, which pool checks follow).
fn child_opted_out(inputs: &EffectiveInputs, check: &str) -> bool {
    inputs
        .unchecked
        .iter()
        .any(|u| u == check || u == pool_reading::OPT_OUT)
}

/// Index of verified, prepared child baselines keyed by declared child `field`.
/// Duplicate fields fail closed (`None`) so ambiguity never inherits.
struct PreparedChildren<'a, T> {
    self_inputs: &'a EffectiveInputs,
    tested: HashSet<(&'a str, &'a str, &'a str)>,
    /// `field -> Some((target, inputs, prepared))`, or `None` if duplicated /
    /// invalid.
    by_field: HashMap<&'a str, Option<(&'a str, &'a EffectiveInputs, T)>>,
}

impl<'a, T> PreparedChildren<'a, T> {
    fn build<R>(
        parent_pdk: &str,
        check: &str,
        inputs: &'a PoolInheritanceInputs<'a, R>,
        mut prepare: impl FnMut(&'a PoolChildBaseline<'a, R>) -> Option<T>,
    ) -> Option<Self> {
        let self_inputs = inputs.self_inputs?;
        if parent_pdk.is_empty() || inputs.tested_children.is_empty() {
            return None;
        }
        let tested: HashSet<(&str, &str, &str)> = inputs
            .tested_children
            .iter()
            .filter(|tc| !tc.instance.is_empty() && !tc.field.is_empty() && !tc.target.is_empty())
            .map(|tc| (tc.instance.as_str(), tc.field.as_str(), tc.target.as_str()))
            .collect();
        if tested.is_empty() {
            return None;
        }
        let mut by_field: HashMap<&'a str, Option<(&'a str, &'a EffectiveInputs, T)>> =
            HashMap::new();
        for cb in &inputs.children {
            if cb.field.is_empty() || cb.target.is_empty() {
                continue;
            }
            if by_field.contains_key(cb.field) {
                // Duplicate baseline for the same field: fail closed.
                by_field.insert(cb.field, None);
                continue;
            }
            if child_opted_out(cb.inputs, check) {
                by_field.insert(cb.field, None);
                continue;
            }
            let prepared = prepare(cb).map(|t| (cb.target, cb.inputs, t));
            by_field.insert(cb.field, prepared);
        }
        Some(Self {
            self_inputs,
            tested,
            by_field,
        })
    }

    /// Resolves Rules 1, 2, and 6 for `(instance, field, child)`.
    fn resolve(
        &self,
        instance: &str,
        field: &str,
        child: &str,
    ) -> Option<(&'a EffectiveInputs, &T)> {
        if instance.is_empty() || field.is_empty() || child.is_empty() {
            return None;
        }
        if !self.tested.contains(&(instance, field, child)) {
            return None;
        }
        let &(target, inputs, ref prepared) = self.by_field.get(field)?.as_ref()?;
        if target != child {
            return None;
        }
        Some((inputs, prepared))
    }
}

// =========================================================================
// 1. Electromigration
// =========================================================================

/// One inherited over-limit wire/cut record in `ElectromigrationReport`,
/// indexing `parent_report.nets[net].layers[layer].over[over]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedWire {
    pub net: usize,
    pub layer: usize,
    pub over: usize,
    pub instance: String,
    pub child: String,
}

/// Exact canonical key for `CrossSectionSpan`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum SpanKey {
    AxisRational {
        axis: String,
        floor_nm: i64,
        rem: u64,
        den: u64,
        low_nm: i64,
        high_nm: i64,
    },
    AxisFloat {
        axis: String,
        at_bits: u64,
        low_nm: i64,
        high_nm: i64,
    },
    Diagonal {
        x0_nm: i64,
        y0_nm: i64,
        x1_nm: i64,
        y1_nm: i64,
    },
}

fn span_key(span: &CrossSectionSpan) -> Option<SpanKey> {
    match span.axis.as_str() {
        "x" | "y" => {
            let (low_nm, high_nm) = (span.low_nm.min(span.high_nm), span.low_nm.max(span.high_nm));
            if span.at_den > 0 {
                if span.at_rem >= span.at_den {
                    return None;
                }
                let (f, rem, den) =
                    canonical_rational(i128::from(span.at_floor_nm), span.at_rem, span.at_den)?;
                let floor_nm = i64::try_from(f).ok()?;
                Some(SpanKey::AxisRational {
                    axis: span.axis.clone(),
                    floor_nm,
                    rem,
                    den,
                    low_nm,
                    high_nm,
                })
            } else {
                Some(SpanKey::AxisFloat {
                    axis: span.axis.clone(),
                    at_bits: finite_bits(span.at_nm)?,
                    low_nm,
                    high_nm,
                })
            }
        }
        "diagonal" => {
            let ((x0_nm, y0_nm), (x1_nm, y1_nm)) =
                if (span.x0_nm, span.y0_nm) <= (span.x1_nm, span.y1_nm) {
                    ((span.x0_nm, span.y0_nm), (span.x1_nm, span.y1_nm))
                } else {
                    ((span.x1_nm, span.y1_nm), (span.x0_nm, span.y0_nm))
                };
            Some(SpanKey::Diagonal {
                x0_nm,
                y0_nm,
                x1_nm,
                y1_nm,
            })
        }
        _ => None,
    }
}

/// Lifts a `CrossSectionSpan` from a nested child's frame into the reporting
/// cell's top-cell frame via `t` (exact inverse of `measuring::transform_span_exact`).
fn transform_span_key(span: &CrossSectionSpan, t: &PlacementTransform) -> Option<SpanKey> {
    match span.axis.as_str() {
        axis @ ("x" | "y") => {
            let (low_nm, high_nm) = match axis {
                "x" => {
                    let (ax, ay) = transform_point(t, 0, span.low_nm)?;
                    let (bx, by) = transform_point(t, 0, span.high_nm)?;
                    match t.rotation {
                        0 | 180 => (ay.min(by), ay.max(by)),
                        90 | 270 => (ax.min(bx), ax.max(bx)),
                        _ => return None,
                    }
                }
                "y" => {
                    let (ax, ay) = transform_point(t, span.low_nm, 0)?;
                    let (bx, by) = transform_point(t, span.high_nm, 0)?;
                    match t.rotation {
                        0 | 180 => (ax.min(bx), ax.max(bx)),
                        90 | 270 => (ay.min(by), ay.max(by)),
                        _ => return None,
                    }
                }
                _ => unreachable!(),
            };
            if span.at_den > 0 {
                if span.at_rem >= span.at_den {
                    return None;
                }
                let exact =
                    canonical_rational(i128::from(span.at_floor_nm), span.at_rem, span.at_den)?;
                let (out_axis, (floor_nm, rem, den)) = match axis {
                    "x" => match t.rotation {
                        0 => ("x", add_rational_i64(exact.0, exact.1, exact.2, t.x)?),
                        90 => ("y", add_rational_i64(exact.0, exact.1, exact.2, t.y)?),
                        180 => {
                            let neg = neg_rational(exact.0, exact.1, exact.2)?;
                            ("x", add_rational_i64(neg.0, neg.1, neg.2, t.x)?)
                        }
                        270 => {
                            let neg = neg_rational(exact.0, exact.1, exact.2)?;
                            ("y", add_rational_i64(neg.0, neg.1, neg.2, t.y)?)
                        }
                        _ => return None,
                    },
                    "y" => {
                        let my = if t.mirror {
                            neg_rational(exact.0, exact.1, exact.2)?
                        } else {
                            exact
                        };
                        match t.rotation {
                            0 => ("y", add_rational_i64(my.0, my.1, my.2, t.y)?),
                            90 => {
                                let neg = neg_rational(my.0, my.1, my.2)?;
                                ("x", add_rational_i64(neg.0, neg.1, neg.2, t.x)?)
                            }
                            180 => {
                                let neg = neg_rational(my.0, my.1, my.2)?;
                                ("y", add_rational_i64(neg.0, neg.1, neg.2, t.y)?)
                            }
                            270 => ("x", add_rational_i64(my.0, my.1, my.2, t.x)?),
                            _ => return None,
                        }
                    }
                    _ => unreachable!(),
                };
                Some(SpanKey::AxisRational {
                    axis: out_axis.to_owned(),
                    floor_nm,
                    rem,
                    den,
                    low_nm,
                    high_nm,
                })
            } else {
                if !span.at_nm.is_finite() {
                    return None;
                }
                let at = span.at_nm;
                let (out_axis, out_at) = match axis {
                    "x" => match t.rotation {
                        0 => ("x", at + t.x as f64),
                        90 => ("y", at + t.y as f64),
                        180 => ("x", -at + t.x as f64),
                        270 => ("y", -at + t.y as f64),
                        _ => return None,
                    },
                    "y" => {
                        let my = if t.mirror { -at } else { at };
                        match t.rotation {
                            0 => ("y", my + t.y as f64),
                            90 => ("x", -my + t.x as f64),
                            180 => ("y", -my + t.y as f64),
                            270 => ("x", my + t.x as f64),
                            _ => return None,
                        }
                    }
                    _ => unreachable!(),
                };
                Some(SpanKey::AxisFloat {
                    axis: out_axis.to_owned(),
                    at_bits: finite_bits(out_at)?,
                    low_nm,
                    high_nm,
                })
            }
        }
        "diagonal" => {
            let (ax, ay) = transform_point(t, span.x0_nm, span.y0_nm)?;
            let (bx, by) = transform_point(t, span.x1_nm, span.y1_nm)?;
            let ((x0_nm, y0_nm), (x1_nm, y1_nm)) = if (ax, ay) <= (bx, by) {
                ((ax, ay), (bx, by))
            } else {
                ((bx, by), (ax, ay))
            };
            Some(SpanKey::Diagonal {
                x0_nm,
                y0_nm,
                x1_nm,
                y1_nm,
            })
        }
        _ => None,
    }
}

fn effective_em_figure(wire: &WireCurrent) -> &str {
    wire.judged_figure.as_deref().unwrap_or(&wire.figure)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct WireAtomKey {
    net: String,
    layer: String,
    cuts: i32,
    below: String,
    width_bits: u64,
    figure: String,
    limit_bits: u64,
    estimate: String,
    local_shapes: Vec<RectKey>,
    local_span: Option<SpanKey>,
}

fn wire_atom_key(
    net: &str,
    layer: &str,
    estimate: &str,
    wire: &WireCurrent,
    lift_if_placed: bool,
) -> Option<WireAtomKey> {
    let local_shapes = if lift_if_placed {
        lift_rects(
            &wire.local_shapes,
            &wire.instance,
            wire.transform.as_option(),
        )?
    } else {
        if wire.local_shapes.is_empty() {
            return None;
        }
        sorted_rects(&wire.local_shapes)
    };
    let (_, limit, _) = electromigration_reading::judged_of(wire);
    if !limit.is_finite() || limit <= 0.0 {
        return None;
    }
    let span_of = |s: &CrossSectionSpan| -> Option<SpanKey> {
        if lift_if_placed && !wire.instance.is_empty() {
            transform_span_key(s, wire.transform.as_option()?)
        } else {
            span_key(s)
        }
    };
    let local_span = if wire.cuts == 0 {
        // Metal cross-sections must carry an exact local_span so two distinct
        // cross-sections through the same drawn rectangle never alias.
        Some(span_of(wire.local_span.as_option()?)?)
    } else {
        match wire.local_span.as_option() {
            Some(s) => Some(span_of(s)?),
            None => None,
        }
    };
    Some(WireAtomKey {
        net: net.to_owned(),
        layer: layer.to_owned(),
        cuts: wire.cuts,
        below: wire.below.clone(),
        width_bits: finite_bits(wire.width_um)?,
        figure: effective_em_figure(wire).to_owned(),
        limit_bits: finite_bits(limit)?,
        estimate: estimate.to_owned(),
        local_shapes,
        local_span,
    })
}

struct PreparedEmChild {
    columns: BTreeSet<String>,
    estimated_derating_bits: Option<u64>,
    /// Keyed by `WireAtomKey` (in the direct child's top-cell frame, with
    /// nested child atoms lifted via `transform`) -> worst
    /// `(judged_value_ma, judged_ratio)` across matching over-limit wires.
    wires: HashMap<WireAtomKey, (f64, f64)>,
}

/// Shared inheritance comparison for `electromigration` (used identically by
/// `judge` and `table`). Expects `parent_report` to have already been marked by
/// `electromigration_reading::as_taken`.
pub fn inherit_electromigration(
    parent_report: &ElectromigrationReport,
    inputs: &PoolInheritanceInputs<'_, ElectromigrationReport>,
) -> PoolOutcome<ElectromigrationReport, InheritedWire> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let Some(prepared) = PreparedChildren::build(
        &parent_report.pdk,
        electromigration_reading::CHECK,
        inputs,
        |cb| {
            let raw = cb.report;
            if raw.pdk != parent_report.pdk
                || !raw.unchecked.is_empty()
                || !raw.error.is_empty()
                || !raw.steering.is_empty()
                || (raw.states.is_empty() && raw.activities.is_empty())
            {
                return None;
            }
            let relevant: HashSet<&str> =
                raw.estimated.iter().map(|e| e.estimate.as_str()).collect();
            let child_taken = effective_inputs_to_taken(cb.inputs, &relevant);
            let mut held = raw.clone();
            if electromigration_reading::as_taken(&mut held, &child_taken, &mut Vec::new()).is_err()
            {
                return None;
            }
            let cols = electromigration_reading::columns(&held);
            let mut wires: HashMap<WireAtomKey, (f64, f64)> = HashMap::new();
            for cnet in &held.nets {
                for clayer in &cnet.layers {
                    if !clayer.declined.is_empty() {
                        continue;
                    }
                    for cw in &clayer.over {
                        let Some(key) =
                            wire_atom_key(&cnet.net, &clayer.layer, &clayer.estimate, cw, true)
                        else {
                            continue;
                        };
                        let (c_val, _, c_ratio) = electromigration_reading::judged_of(cw);
                        if !c_val.is_finite() || !c_ratio.is_finite() {
                            continue;
                        }
                        wires
                            .entry(key)
                            .and_modify(|(bv, br)| {
                                if c_ratio > *br || (c_ratio == *br && c_val > *bv) {
                                    *bv = c_val;
                                    *br = c_ratio;
                                }
                            })
                            .or_insert((c_val, c_ratio));
                    }
                }
            }
            Some(PreparedEmChild {
                columns: cols,
                estimated_derating_bits: finite_bits(held.estimated_derating),
                wires,
            })
        },
    ) else {
        return outcome;
    };

    let parent_cols = electromigration_reading::columns(parent_report);
    let parent_derating_bits = finite_bits(parent_report.estimated_derating);
    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (n, pnet) in parent_report.nets.iter().enumerate() {
        for (l, player) in pnet.layers.iter().enumerate() {
            if !player.declined.is_empty() || player.over.is_empty() {
                continue;
            }
            let item_name = electromigration_reading::item(&pnet.net, &player.layer);
            let mut residual_over: Vec<(WireCurrent, Option<WorseThanChild>)> = Vec::new();
            let mut any_inherited = false;

            for (w, pw) in player.over.iter().enumerate() {
                let mut matched_inherited = false;
                let mut worse: Option<WorseThanChild> = None;

                if let Some((child_inputs, child_prep)) =
                    prepared.resolve(&pw.instance, &pw.field, &pw.child)
                    && !pw.instance_net.is_empty()
                {
                    let est_ok = (player.estimate.is_empty()
                        || effective_estimate_matches(
                            prepared.self_inputs,
                            child_inputs,
                            &player.estimate,
                        ))
                        && parent_cols.union(&child_prep.columns).all(|est| {
                            effective_estimate_matches(prepared.self_inputs, child_inputs, est)
                        })
                        && parent_derating_bits.is_some()
                        && parent_derating_bits == child_prep.estimated_derating_bits;

                    if est_ok
                        && let Some(key) = wire_atom_key(
                            &pw.instance_net,
                            &player.layer,
                            &player.estimate,
                            pw,
                            false,
                        )
                        && let Some(&(c_val, c_ratio)) = child_prep.wires.get(&key)
                    {
                        let (p_val, _, p_ratio) = electromigration_reading::judged_of(pw);
                        if p_val.is_finite()
                            && p_ratio.is_finite()
                            && p_val <= c_val
                            && p_ratio <= c_ratio
                        {
                            matched_inherited = true;
                            any_inherited = true;
                            outcome.inherited.push(InheritedWire {
                                net: n,
                                layer: l,
                                over: w,
                                instance: pw.instance.clone(),
                                child: pw.child.clone(),
                            });
                            record_inherited_item(&mut inherited_items, &item_name, &pw.child);
                        } else {
                            let unit = if pw.cuts != 0 {
                                "mA a cut"
                            } else {
                                "mA per um"
                            };
                            worse = Some(WorseThanChild {
                                child: pw.child.clone(),
                                instance: pw.instance.clone(),
                                child_value: format!(
                                    "{} of its limit ({} {unit})",
                                    format_general(c_ratio, 3),
                                    format_general(c_val, 3),
                                ),
                                unit: String::new(),
                            });
                        }
                    }
                }

                if !matched_inherited {
                    residual_over.push((pw.clone(), worse));
                }
            }

            // Pick the worst remaining wire (if any) to update `residual_layer`.
            let residual_layer = &mut outcome.residual.nets[n].layers[l];
            if any_inherited {
                residual_layer.over = residual_over.iter().map(|(w, _)| w.clone()).collect();
                if let Some((worst_idx, (worst_wire, _))) =
                    residual_over.iter().enumerate().reduce(|best, next| {
                        let br = electromigration_reading::judged_of(&best.1.0).2;
                        let nr = electromigration_reading::judged_of(&next.1.0).2;
                        if nr > br { next } else { best }
                    })
                {
                    *residual_layer.worst.get_or_insert_default() = worst_wire.clone();
                    if let Some(w_info) = &residual_over[worst_idx].1 {
                        outcome.worse_than_child.insert(item_name, w_info.clone());
                    }
                }
            } else if let Some((_, Some(w_info))) = residual_over.iter().reduce(|best, next| {
                let br = electromigration_reading::judged_of(&best.0).2;
                let nr = electromigration_reading::judged_of(&next.0).2;
                if nr > br { next } else { best }
            }) {
                outcome.worse_than_child.insert(item_name, w_info.clone());
            }
        }
    }

    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|w| (w.child.as_str(), w.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}

// =========================================================================
// 2. Voltages
// =========================================================================

/// One inherited failing `VoltageFinding` in `VoltagesReport`, identifying its
/// list (`Terminals` or `Transients` — never `Supplies`) and index in the
/// parent's original held report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedVoltage {
    pub list: voltages_reading::List,
    pub index: usize,
    pub instance: String,
    pub child: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct VoltageAtomKey {
    list: voltages_reading::List,
    device: String,
    item: String,
    kind: String,
    quantity: String,
    device_class: String,
    estimate: String,
    own_figure: bool,
    limit_bits: u64,
    transient_figure: Option<(u64, u64)>,
    cause_nodes: Vec<String>,
}

fn voltage_tf_key(f: &VoltageFinding) -> Option<Option<(u64, u64)>> {
    match f.transient_figure.as_option() {
        None => Some(None),
        Some(tf) => {
            if tf.met {
                return None;
            }
            Some(Some((finite_bits(tf.peak)?, finite_bits(tf.duty)?)))
        }
    }
}

fn parent_voltage_key(list: voltages_reading::List, f: &VoltageFinding) -> Option<VoltageAtomKey> {
    if f.local_device.is_empty() || f.local_item.is_empty() {
        return None;
    }
    if !f.limit_v.is_finite() || f.limit_v <= 0.0 {
        return None;
    }
    // Every parent cause must carry child-local cause node(s); fail closed if
    // any cause lacks local provenance.
    let mut cause_nodes = BTreeSet::new();
    for cause in &f.causes {
        if cause.local_causes.is_empty() {
            return None;
        }
        for lc in &cause.local_causes {
            if lc.node.is_empty() {
                return None;
            }
            cause_nodes.insert(lc.node.clone());
        }
    }
    Some(VoltageAtomKey {
        list,
        device: f.local_device.clone(),
        item: f.local_item.clone(),
        kind: f.kind.clone(),
        quantity: f.quantity.clone(),
        device_class: f.device_class.clone(),
        estimate: f.estimate.clone(),
        own_figure: f.own_figure,
        limit_bits: finite_bits(f.limit_v)?,
        transient_figure: voltage_tf_key(f)?,
        cause_nodes: cause_nodes.into_iter().collect(),
    })
}

fn child_voltage_key(list: voltages_reading::List, f: &VoltageFinding) -> Option<VoltageAtomKey> {
    if f.device.is_empty() || f.item.is_empty() {
        return None;
    }
    if !f.limit_v.is_finite() || f.limit_v <= 0.0 {
        return None;
    }
    let mut cause_nodes = BTreeSet::new();
    for cause in &f.causes {
        if cause.node.is_empty() {
            return None;
        }
        cause_nodes.insert(cause.node.clone());
    }
    Some(VoltageAtomKey {
        list,
        device: f.device.clone(),
        item: f.item.clone(),
        kind: f.kind.clone(),
        quantity: f.quantity.clone(),
        device_class: f.device_class.clone(),
        estimate: f.estimate.clone(),
        own_figure: f.own_figure,
        limit_bits: finite_bits(f.limit_v)?,
        transient_figure: voltage_tf_key(f)?,
        cause_nodes: cause_nodes.into_iter().collect(),
    })
}

#[derive(Clone, Debug)]
struct ChildVoltageValue {
    volts: f64,
    beyond_v: f64,
    ratio: f64,
    past: Option<(f64, f64)>, // (fraction, seconds)
}

impl ChildVoltageValue {
    fn from_finding(f: &VoltageFinding) -> Option<Self> {
        if !f.volts.is_finite() || !f.beyond_v.is_finite() || !f.ratio.is_finite() {
            return None;
        }
        let past = match f.past.as_option() {
            None => None,
            Some(p) => {
                if !p.fraction.is_finite() || !p.seconds.is_finite() {
                    return None;
                }
                Some((p.fraction, p.seconds))
            }
        };
        Some(Self {
            volts: f.volts,
            beyond_v: f.beyond_v,
            ratio: f.ratio,
            past,
        })
    }

    /// Rule 5 zero-tolerance comparison on both peak and duty/duration.
    fn covers(&self, p: &VoltageFinding) -> bool {
        if !p.volts.is_finite() || !p.beyond_v.is_finite() || !p.ratio.is_finite() {
            return false;
        }
        let peak_ok = p.volts <= self.volts && p.beyond_v <= self.beyond_v && p.ratio <= self.ratio;
        let duty_ok = match (p.past.as_option(), self.past) {
            (None, None) => true,
            (None, Some(_)) | (Some(_), None) => false,
            (Some(pp), Some((cf, cs))) => {
                pp.fraction.is_finite()
                    && pp.seconds.is_finite()
                    && pp.fraction <= cf
                    && pp.seconds <= cs
            }
        };
        peak_ok && duty_ok
    }

    fn worse_message(&self, p: &VoltageFinding) -> String {
        let duty_worse = match (p.past.as_option(), self.past) {
            (None, None) => false,
            (None, Some(_)) | (Some(_), None) => true,
            (Some(pp), Some((cf, cs))) => !(pp.fraction <= cf && pp.seconds <= cs),
        };
        let peak = format!(
            "{} V ({} of its figure)",
            format_general(self.volts, 4),
            format_general(self.ratio, 3)
        );
        if duty_worse {
            match self.past {
                Some((cf, cs)) => format!(
                    "{peak}, past its figure for {} of a period ({})",
                    voltages_reading::percent(cf),
                    voltages_reading::duration(cs)
                ),
                None => format!("{peak} with no time past its figure"),
            }
        } else {
            peak
        }
    }
}

struct PreparedVoltageChild {
    findings: HashMap<VoltageAtomKey, Vec<ChildVoltageValue>>,
}

/// Shared inheritance comparison for `voltages` (used identically by `judge`
/// and `table`). Expects `parent_report` to have already been held via
/// `voltages_reading::hold` + `apply_held`.
///
/// Full-evidence invariants (`supplies`, `needs_statement` unstated forward
/// bias on a latchup-marked PDK, `stale_forward_bias`, and `error`) are never
/// inherited.
pub fn inherit_voltages(
    parent_report: &VoltagesReport,
    inputs: &PoolInheritanceInputs<'_, VoltagesReport>,
) -> PoolOutcome<VoltagesReport, InheritedVoltage> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let Some(prepared) =
        PreparedChildren::build(&parent_report.pdk, voltages_reading::CHECK, inputs, |cb| {
            let raw = cb.report;
            if raw.pdk != parent_report.pdk
                || !raw.unchecked.is_empty()
                || !raw.error.is_empty()
                || raw.unanswered
            {
                return None;
            }
            let relevant: HashSet<&str> = raw
                .estimated
                .iter()
                .map(|e| e.estimate.as_str())
                .chain(raw.junction_diodes.iter().map(|d| d.estimate.as_str()))
                .collect();
            let child_taken = effective_inputs_to_taken(cb.inputs, &relevant);
            let child_transients = effective_inputs_to_transients(cb.inputs);
            let held_res = voltages_reading::hold(raw, &child_taken, &child_transients);
            if held_res.refused.is_some() {
                return None;
            }
            let mut held = raw.clone();
            voltages_reading::apply_held(&mut held, &held_res.events);

            let mut findings: HashMap<VoltageAtomKey, Vec<ChildVoltageValue>> = HashMap::new();
            for list in [
                voltages_reading::List::Terminals,
                voltages_reading::List::Transients,
            ] {
                let slice = match list {
                    voltages_reading::List::Terminals => &held.terminals,
                    voltages_reading::List::Transients => &held.transients,
                    voltages_reading::List::Supplies => unreachable!(),
                };
                for cf in slice {
                    if !cf.over
                        || !cf.unchecked.is_empty()
                        || !cf.stated.is_empty()
                        || (list == voltages_reading::List::Transients && cf.own_figure)
                        || voltages_reading::needs_statement(&held, cf)
                    {
                        continue;
                    }
                    let (Some(key), Some(val)) = (
                        child_voltage_key(list, cf),
                        ChildVoltageValue::from_finding(cf),
                    ) else {
                        continue;
                    };
                    findings.entry(key).or_default().push(val);
                }
            }
            Some(PreparedVoltageChild { findings })
        })
    else {
        return outcome;
    };

    // Map `item -> covering parent node names` from the original held report so
    // stale node-cause entries (`"mid: overshoot"`) also name the child(ren).
    let orig_coverage: HashMap<String, Vec<String>> = voltages_reading::coverage(parent_report)
        .into_iter()
        .map(|(item, causes)| {
            let nodes = causes
                .into_iter()
                .map(|(list, idx, c)| {
                    let slice = match list {
                        voltages_reading::List::Supplies => &parent_report.supplies,
                        voltages_reading::List::Terminals => &parent_report.terminals,
                        voltages_reading::List::Transients => &parent_report.transients,
                    };
                    slice[idx].causes[c].node.clone()
                })
                .collect();
            (item, nodes)
        })
        .collect();

    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut residual_terminals = Vec::with_capacity(parent_report.terminals.len());
    let mut residual_transients = Vec::with_capacity(parent_report.transients.len());

    for list in [
        voltages_reading::List::Terminals,
        voltages_reading::List::Transients,
    ] {
        let slice = match list {
            voltages_reading::List::Terminals => &parent_report.terminals,
            voltages_reading::List::Transients => &parent_report.transients,
            voltages_reading::List::Supplies => unreachable!(),
        };
        let target_vec = match list {
            voltages_reading::List::Terminals => &mut residual_terminals,
            voltages_reading::List::Transients => &mut residual_transients,
            voltages_reading::List::Supplies => unreachable!(),
        };
        for (idx, pf) in slice.iter().enumerate() {
            let mut inherited = false;
            if pf.over
                && pf.unchecked.is_empty()
                && pf.stated.is_empty()
                && !(list == voltages_reading::List::Transients && pf.own_figure)
                && !voltages_reading::needs_statement(parent_report, pf)
                && let Some((child_inputs, child_prep)) =
                    prepared.resolve(&pf.instance, &pf.field, &pf.child)
            {
                let est_ok = pf.estimate.is_empty()
                    || effective_estimate_matches(prepared.self_inputs, child_inputs, &pf.estimate);
                // Transient figures apply to overshoot transients (not forward
                // bias junctions).
                let tf_applies = list == voltages_reading::List::Transients
                    && !pf.quantity.starts_with("forward");
                let tf_ok = !tf_applies
                    || effective_transient_matches(
                        prepared.self_inputs,
                        child_inputs,
                        &pf.device_class,
                    );
                if est_ok
                    && tf_ok
                    && let Some(key) = parent_voltage_key(list, pf)
                    && let Some(candidates) = child_prep.findings.get(&key)
                {
                    if candidates.iter().any(|cv| cv.covers(pf)) {
                        inherited = true;
                        outcome.inherited.push(InheritedVoltage {
                            list,
                            index: idx,
                            instance: pf.instance.clone(),
                            child: pf.child.clone(),
                        });
                        record_inherited_item(&mut inherited_items, &pf.item, &pf.child);
                        if let Ok(what) = voltages_reading::cause(pf)
                            && let Some(nodes) = orig_coverage.get(&pf.item)
                        {
                            for node in nodes {
                                record_inherited_item(
                                    &mut inherited_items,
                                    format!("{node}: {what}"),
                                    &pf.child,
                                );
                            }
                        }
                    } else if let Some(best_cv) = candidates.iter().reduce(|a, b| {
                        if b.ratio > a.ratio || (b.ratio == a.ratio && b.volts > a.volts) {
                            b
                        } else {
                            a
                        }
                    }) {
                        outcome.worse_than_child.insert(
                            pf.item.clone(),
                            WorseThanChild {
                                child: pf.child.clone(),
                                instance: pf.instance.clone(),
                                child_value: best_cv.worse_message(pf),
                                unit: String::new(),
                            },
                        );
                    }
                }
            }
            if !inherited {
                target_vec.push(pf.clone());
            }
        }
    }

    outcome.residual.terminals = residual_terminals;
    outcome.residual.transients = residual_transients;
    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|v| (v.child.as_str(), v.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}

// =========================================================================
// 3. Hot carriers
// =========================================================================

/// One inherited failing `HotCarrierFinding` in `HotCarriersReport`, indexing
/// `(parent_report.devices[device], which)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedHotCarrier {
    pub device: usize,
    pub which: hot_carriers_reading::Which,
    pub instance: String,
    pub child: String,
}

fn which_tag(which: hot_carriers_reading::Which) -> u8 {
    match which {
        hot_carriers_reading::Which::Drain => 0,
        hot_carriers_reading::Which::Bidirectional => 1,
        hot_carriers_reading::Which::AgingCritical => 2,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HotCarrierAtomKey {
    device: String,
    which: u8,
    device_class: String,
    kind: String,
    limit_bits: u64,
    floor_bits: u64,
    estimates: Vec<String>,
}

struct PreparedHotCarriersChild {
    estimated: BTreeSet<String>,
    /// Keyed by `HotCarrierAtomKey` -> `(value, ratio, beyond_v)`.
    findings: HashMap<HotCarrierAtomKey, (f64, f64, f64)>,
}

/// Shared inheritance comparison for `hot_carriers` (used identically by
/// `judge` and `table`). Expects `parent_report` to have already been marked by
/// `hot_carriers_reading::as_taken`.
pub fn inherit_hot_carriers(
    parent_report: &HotCarriersReport,
    inputs: &PoolInheritanceInputs<'_, HotCarriersReport>,
) -> PoolOutcome<HotCarriersReport, InheritedHotCarrier> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let Some(prepared) = PreparedChildren::build(
        &parent_report.pdk,
        hot_carriers_reading::CHECK,
        inputs,
        |cb| {
            let raw = cb.report;
            if raw.pdk != parent_report.pdk
                || !raw.unchecked.is_empty()
                || !raw.error.is_empty()
                || raw.unanswered
            {
                return None;
            }
            let relevant: HashSet<&str> =
                raw.estimated.iter().map(|e| e.estimate.as_str()).collect();
            let child_taken = effective_inputs_to_taken(cb.inputs, &relevant);
            let mut held = raw.clone();
            if hot_carriers_reading::as_taken(&mut held, &child_taken, &mut Vec::new()).is_err() {
                return None;
            }
            let estimated: BTreeSet<String> =
                held.estimated.iter().map(|e| e.estimate.clone()).collect();
            let mut findings = HashMap::new();
            for cdev in &held.devices {
                let Some(floor_bits) = finite_bits(cdev.floor_ua) else {
                    continue;
                };
                for which in hot_carriers_reading::of(cdev) {
                    let cf = hot_carriers_reading::finding(cdev, which);
                    if !cf.over || !cf.unchecked.is_empty() {
                        continue;
                    }
                    if !cf.limit.is_finite()
                        || cf.limit <= 0.0
                        || !cf.value.is_finite()
                        || !cf.ratio.is_finite()
                        || !cf.beyond_v.is_finite()
                    {
                        continue;
                    }
                    let Some(limit_bits) = finite_bits(cf.limit) else {
                        continue;
                    };
                    let mut ests = cf.estimates.clone();
                    ests.sort();
                    ests.dedup();
                    let key = HotCarrierAtomKey {
                        device: cdev.device.clone(),
                        which: which_tag(which),
                        device_class: cdev.device_class.clone(),
                        kind: cdev.kind.clone(),
                        limit_bits,
                        floor_bits,
                        estimates: ests,
                    };
                    findings.insert(key, (cf.value, cf.ratio, cf.beyond_v));
                }
            }
            Some(PreparedHotCarriersChild {
                estimated,
                findings,
            })
        },
    ) else {
        return outcome;
    };

    let parent_estimated: BTreeSet<String> = parent_report
        .estimated
        .iter()
        .map(|e| e.estimate.clone())
        .collect();
    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (d, pdev) in parent_report.devices.iter().enumerate() {
        let Some(floor_bits) = finite_bits(pdev.floor_ua) else {
            continue;
        };
        let Some((child_inputs, child_prep)) =
            prepared.resolve(&pdev.instance, &pdev.field, &pdev.child)
        else {
            continue;
        };
        if pdev.local_device.is_empty() {
            continue;
        }
        let report_ests_ok = parent_estimated
            .union(&child_prep.estimated)
            .all(|est| effective_estimate_matches(prepared.self_inputs, child_inputs, est));
        if !report_ests_ok {
            continue;
        }

        for which in hot_carriers_reading::of(pdev) {
            if which == hot_carriers_reading::Which::AgingCritical
                && !pdev.aging_critical_from_child
            {
                // Parent itself declared aging_critical without the child doing so.
                continue;
            }
            let pf = hot_carriers_reading::finding(pdev, which);
            if !pf.over || !pf.unchecked.is_empty() {
                continue;
            }
            if !pf.limit.is_finite() || pf.limit <= 0.0 {
                continue;
            }
            if !pf
                .estimates
                .iter()
                .all(|est| effective_estimate_matches(prepared.self_inputs, child_inputs, est))
            {
                continue;
            }
            let Some(limit_bits) = finite_bits(pf.limit) else {
                continue;
            };
            let mut ests = pf.estimates.clone();
            ests.sort();
            ests.dedup();
            let key = HotCarrierAtomKey {
                device: pdev.local_device.clone(),
                which: which_tag(which),
                device_class: pdev.device_class.clone(),
                kind: pdev.kind.clone(),
                limit_bits,
                floor_bits,
                estimates: ests,
            };
            let Some(&(c_val, c_ratio, c_beyond)) = child_prep.findings.get(&key) else {
                continue;
            };
            if pf.value.is_finite()
                && pf.ratio.is_finite()
                && pf.beyond_v.is_finite()
                && pf.value <= c_val
                && pf.ratio <= c_ratio
                && pf.beyond_v <= c_beyond
            {
                outcome.inherited.push(InheritedHotCarrier {
                    device: d,
                    which,
                    instance: pdev.instance.clone(),
                    child: pdev.child.clone(),
                });
                record_inherited_item(&mut inherited_items, &pf.item, &pdev.child);
                // Clear `over` on the residual finding so judge & `to_list`
                // skip it while stale parent listings see `!it.over` + child.
                let res_dev = &mut outcome.residual.devices[d];
                let res_f = match which {
                    hot_carriers_reading::Which::Drain => res_dev.drain.get_or_insert_default(),
                    hot_carriers_reading::Which::Bidirectional => {
                        res_dev.bidirectional.get_or_insert_default()
                    }
                    hot_carriers_reading::Which::AgingCritical => {
                        res_dev.aging_critical.get_or_insert_default()
                    }
                };
                res_f.over = false;
            } else {
                outcome.worse_than_child.insert(
                    pf.item.clone(),
                    WorseThanChild {
                        child: pdev.child.clone(),
                        instance: pdev.instance.clone(),
                        child_value: format!(
                            "{} V ({} of its figure)",
                            format_general(c_val, 4),
                            format_general(c_ratio, 3)
                        ),
                        unit: String::new(),
                    },
                );
            }
        }
    }

    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|h| (h.child.as_str(), h.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}

// =========================================================================
// 4 & 5. Resistor currents & Preferred resistor currents
// =========================================================================

/// One inherited failing `ResistorCurrentFinding` in `ResistorCurrentsReport`,
/// indexing `parent_report.resistors[index]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedResistor {
    pub index: usize,
    pub instance: String,
    pub child: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ResistorAtomKey {
    item: String,
    device_class: String,
    limit_bits: u64,
    width_bits: u64,
}

struct PreparedResistorChild {
    /// Keyed by `ResistorAtomKey` -> `(ma_per_um, ratio, beyond_ma_per_um)`.
    resistors: HashMap<ResistorAtomKey, (f64, f64, f64)>,
}

/// Shared inheritance comparison for `resistor_currents` and
/// `preferred_resistor_currents` (used identically by `judge` and `table`).
pub fn inherit_resistor_currents(
    parent_report: &ResistorCurrentsReport,
    check: &str,
    inputs: &PoolInheritanceInputs<'_, ResistorCurrentsReport>,
) -> PoolOutcome<ResistorCurrentsReport, InheritedResistor> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let Some(prepared) = PreparedChildren::build(&parent_report.pdk, check, inputs, |cb| {
        let raw = cb.report;
        if raw.pdk != parent_report.pdk
            || !raw.unchecked.is_empty()
            || !raw.error.is_empty()
            || raw.unanswered
        {
            return None;
        }
        let mut resistors = HashMap::new();
        for cf in &raw.resistors {
            if !cf.over || !cf.unchecked.is_empty() {
                continue;
            }
            if !cf.limit_ma_per_um.is_finite()
                || cf.limit_ma_per_um <= 0.0
                || !cf.ma_per_um.is_finite()
                || !cf.ratio.is_finite()
                || !cf.beyond_ma_per_um.is_finite()
            {
                continue;
            }
            let (Some(limit_bits), Some(width_bits)) =
                (finite_bits(cf.limit_ma_per_um), finite_bits(cf.width_um))
            else {
                continue;
            };
            let key = ResistorAtomKey {
                item: cf.item.clone(),
                device_class: cf.device_class.clone(),
                limit_bits,
                width_bits,
            };
            resistors.insert(key, (cf.ma_per_um, cf.ratio, cf.beyond_ma_per_um));
        }
        Some(PreparedResistorChild { resistors })
    }) else {
        return outcome;
    };

    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (idx, pf) in parent_report.resistors.iter().enumerate() {
        if !pf.over || !pf.unchecked.is_empty() || pf.local_item.is_empty() {
            continue;
        }
        let Some((_, child_prep)) = prepared.resolve(&pf.instance, &pf.field, &pf.child) else {
            continue;
        };
        if !pf.limit_ma_per_um.is_finite() || pf.limit_ma_per_um <= 0.0 {
            continue;
        }
        let (Some(limit_bits), Some(width_bits)) =
            (finite_bits(pf.limit_ma_per_um), finite_bits(pf.width_um))
        else {
            continue;
        };
        let key = ResistorAtomKey {
            item: pf.local_item.clone(),
            device_class: pf.device_class.clone(),
            limit_bits,
            width_bits,
        };
        let Some(&(c_val, c_ratio, c_beyond)) = child_prep.resistors.get(&key) else {
            continue;
        };
        if pf.ma_per_um.is_finite()
            && pf.ratio.is_finite()
            && pf.beyond_ma_per_um.is_finite()
            && pf.ma_per_um <= c_val
            && pf.ratio <= c_ratio
            && pf.beyond_ma_per_um <= c_beyond
        {
            outcome.inherited.push(InheritedResistor {
                index: idx,
                instance: pf.instance.clone(),
                child: pf.child.clone(),
            });
            record_inherited_item(&mut inherited_items, &pf.item, &pf.child);
            outcome.residual.resistors[idx].over = false;
        } else {
            outcome.worse_than_child.insert(
                pf.item.clone(),
                WorseThanChild {
                    child: pf.child.clone(),
                    instance: pf.instance.clone(),
                    child_value: format!(
                        "{} uA/um ({} of its figure)",
                        format_general(c_val * 1e3, 4),
                        format_general(c_ratio, 3)
                    ),
                    unit: String::new(),
                },
            );
        }
    }

    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|r| (r.child.as_str(), r.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}

// =========================================================================
// 6 & 7. Poly currents & Narrow poly
// =========================================================================

/// One inherited failing `PolyRun` in `PolyCurrentsReport`, indexing
/// `parent_report.nets[net].runs[run]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedPolyRun {
    pub net: usize,
    pub run: usize,
    pub instance: String,
    pub child: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PolyRunAtomKey {
    net: String,
    limit_bits: u64,
    local_shapes: Vec<RectKey>,
}

#[derive(Clone, Copy, Debug)]
struct ChildPolyRunValue {
    ma_per_um: f64,
    drop_mv: f64,
    narrowest_um: f64,
    ratio: f64,
}

struct PreparedPolyChild {
    estimated: BTreeSet<String>,
    drop_limit_bits: Option<u64>,
    least_um_bits: Option<u64>,
    runs: HashMap<PolyRunAtomKey, Vec<ChildPolyRunValue>>,
}

/// Shared inheritance comparison for `poly_currents` and `narrow_poly` (used
/// identically by `judge` and `table`). Expects `parent_report` to have already
/// been marked by `poly_currents_reading::as_taken`.
pub fn inherit_poly_currents(
    parent_report: &PolyCurrentsReport,
    check: &str,
    inputs: &PoolInheritanceInputs<'_, PolyCurrentsReport>,
) -> PoolOutcome<PolyCurrentsReport, InheritedPolyRun> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let narrow = check == poly_currents_reading::NARROW;
    let Some(prepared) = PreparedChildren::build(&parent_report.pdk, check, inputs, |cb| {
        let raw = cb.report;
        if raw.pdk != parent_report.pdk
            || !raw.unchecked.is_empty()
            || !raw.error.is_empty()
            || raw.unanswered
        {
            return None;
        }
        let relevant: HashSet<&str> = raw.estimated.iter().map(|e| e.estimate.as_str()).collect();
        let child_taken = effective_inputs_to_taken(cb.inputs, &relevant);
        let mut held = raw.clone();
        if poly_currents_reading::as_taken(&mut held, &child_taken, check, &mut Vec::new()).is_err()
        {
            return None;
        }
        let estimated: BTreeSet<String> =
            held.estimated.iter().map(|e| e.estimate.clone()).collect();
        let mut runs: HashMap<PolyRunAtomKey, Vec<ChildPolyRunValue>> = HashMap::new();
        for cnet in &held.nets {
            if !cnet.limit.is_finite() || cnet.limit <= 0.0 {
                continue;
            }
            let Some(limit_bits) = finite_bits(cnet.limit) else {
                continue;
            };
            for cr in &cnet.runs {
                if !cr.over || (narrow && !cr.critical) {
                    continue;
                }
                let Some(local_shapes) =
                    lift_rects(&cr.local_shapes, &cr.instance, cr.transform.as_option())
                else {
                    continue;
                };
                let (c_ma_um, c_drop) = poly_currents_reading::judged_of(cr);
                if !c_ma_um.is_finite()
                    || !c_drop.is_finite()
                    || !cr.narrowest_um.is_finite()
                    || !cr.ratio.is_finite()
                {
                    continue;
                }
                let key = PolyRunAtomKey {
                    net: cnet.item.clone(),
                    limit_bits,
                    local_shapes,
                };
                runs.entry(key).or_default().push(ChildPolyRunValue {
                    ma_per_um: c_ma_um,
                    drop_mv: c_drop,
                    narrowest_um: cr.narrowest_um,
                    ratio: cr.ratio,
                });
            }
        }
        Some(PreparedPolyChild {
            estimated,
            drop_limit_bits: finite_bits(held.drop_limit_mv),
            least_um_bits: finite_bits(held.least_um),
            runs,
        })
    }) else {
        return outcome;
    };

    let parent_estimated: BTreeSet<String> = parent_report
        .estimated
        .iter()
        .map(|e| e.estimate.clone())
        .collect();
    let parent_drop_limit_bits = finite_bits(parent_report.drop_limit_mv);
    let parent_least_um_bits = finite_bits(parent_report.least_um);
    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (n, pnet) in parent_report.nets.iter().enumerate() {
        if !pnet.over {
            continue;
        }
        let mut residual_runs = Vec::with_capacity(pnet.runs.len());
        let mut worst_residual_worse: Option<(f64, WorseThanChild)> = None;
        let mut any_inherited = false;

        for (r, pr) in pnet.runs.iter().enumerate() {
            let mut matched_inherited = false;
            if pr.over
                && (!narrow || pr.critical)
                && !pr.instance_net.is_empty()
                && !pr.local_shapes.is_empty()
                && pnet.limit.is_finite()
                && pnet.limit > 0.0
                && let Some((child_inputs, child_prep)) =
                    prepared.resolve(&pr.instance, &pr.field, &pr.child)
            {
                let est_ok = parent_estimated
                    .union(&child_prep.estimated)
                    .all(|est| effective_estimate_matches(prepared.self_inputs, child_inputs, est));
                let narrow_ok = !narrow
                    || (parent_drop_limit_bits.is_some()
                        && parent_drop_limit_bits == child_prep.drop_limit_bits
                        && parent_least_um_bits.is_some()
                        && parent_least_um_bits == child_prep.least_um_bits);
                if est_ok
                    && narrow_ok
                    && let Some(limit_bits) = finite_bits(pnet.limit)
                {
                    let key = PolyRunAtomKey {
                        net: pr.instance_net.clone(),
                        limit_bits,
                        local_shapes: sorted_rects(&pr.local_shapes),
                    };
                    if let Some(candidates) = child_prep.runs.get(&key) {
                        let (p_ma_um, p_drop) = poly_currents_reading::judged_of(pr);
                        let covers = |cv: &ChildPolyRunValue| {
                            if narrow {
                                pr.narrowest_um.is_finite()
                                    && pr.ratio.is_finite()
                                    && p_drop.is_finite()
                                    && pr.narrowest_um >= cv.narrowest_um
                                    && pr.ratio <= cv.ratio
                                    && p_drop <= cv.drop_mv
                            } else {
                                p_ma_um.is_finite()
                                    && pr.ratio.is_finite()
                                    && p_ma_um <= cv.ma_per_um
                                    && pr.ratio <= cv.ratio
                            }
                        };
                        if candidates.iter().any(covers) {
                            matched_inherited = true;
                            any_inherited = true;
                            outcome.inherited.push(InheritedPolyRun {
                                net: n,
                                run: r,
                                instance: pr.instance.clone(),
                                child: pr.child.clone(),
                            });
                            record_inherited_item(&mut inherited_items, &pnet.item, &pr.child);
                        } else if let Some(best_cv) = candidates
                            .iter()
                            .reduce(|a, b| if b.ratio > a.ratio { b } else { a })
                        {
                            let child_value = if narrow {
                                format!(
                                    "{} um ({} of its figure, drop {} uV)",
                                    format_general(best_cv.narrowest_um, 4),
                                    format_general(best_cv.ratio, 3),
                                    format_general(best_cv.drop_mv * 1e3, 4),
                                )
                            } else {
                                format!(
                                    "{} uA/um ({} of its figure)",
                                    format_general(best_cv.ma_per_um * 1e3, 4),
                                    format_general(best_cv.ratio, 3),
                                )
                            };
                            let replace = worst_residual_worse
                                .as_ref()
                                .is_none_or(|(br, _)| pr.ratio > *br);
                            if replace {
                                worst_residual_worse = Some((
                                    pr.ratio,
                                    WorseThanChild {
                                        child: pr.child.clone(),
                                        instance: pr.instance.clone(),
                                        child_value,
                                        unit: String::new(),
                                    },
                                ));
                            }
                        }
                    }
                }
            }
            if !matched_inherited {
                residual_runs.push(pr.clone());
            }
        }

        if any_inherited {
            let res_net = &mut outcome.residual.nets[n];
            res_net.runs = residual_runs;
            res_net.over = res_net.runs.iter().any(|r| r.over);
            res_net.ratio = res_net
                .runs
                .iter()
                .filter(|r| r.critical || !narrow)
                .map(|r| r.ratio)
                .reduce(|best, next| if next > best { next } else { best })
                .unwrap_or(0.0);
        }
        if outcome.residual.nets[n].over
            && let Some((_, w_info)) = worst_residual_worse
        {
            outcome.worse_than_child.insert(pnet.item.clone(), w_info);
        }
    }

    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|r| (r.child.as_str(), r.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}

// =========================================================================
// 8. High-voltage wells
// =========================================================================

/// One inherited unmarked `WellPart` on a failing `WellFinding`, indexing
/// `parent_report.wells[finding].parts[part]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedWellPart {
    pub finding: usize,
    pub part: usize,
    pub instance: String,
    pub child: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct WellPartAtomKey {
    net: String,
    above_v_bits: u64,
    rects: Vec<RectKey>,
}

struct PreparedWellsChild {
    rule_well: String,
    rule_marker: String,
    /// Keyed by `WellPartAtomKey` -> `(volts, beyond_v)`.
    parts: HashMap<WellPartAtomKey, (f64, f64)>,
}

/// Lower-left corner `(min_x0_um, min_y0_um)` of `part`'s rectangles in the
/// reporting cell's top-cell frame. When `part.instance` is non-empty, lifts
/// `part.rects` through `part.transform` into the parent frame; returns `None`
/// if `rects` is empty or `transform` is unset, invalid, or overflows.
pub fn well_part_parent_origin_um(part: &WellPart) -> Option<(f64, f64)> {
    let rects = lift_rects(&part.rects, &part.instance, part.transform.as_option())?;
    let x0 = rects.iter().map(|r| r.0).min()?;
    let y0 = rects.iter().map(|r| r.1).min()?;
    Some((x0 as f64 / 1000.0, y0 as f64 / 1000.0))
}

/// Shared inheritance comparison for `high_voltage_wells` (used identically by
/// `judge` and `table`).
pub fn inherit_high_voltage_wells(
    parent_report: &HighVoltageWellsReport,
    inputs: &PoolInheritanceInputs<'_, HighVoltageWellsReport>,
) -> PoolOutcome<HighVoltageWellsReport, InheritedWellPart> {
    let mut outcome = PoolOutcome {
        residual: parent_report.clone(),
        ..PoolOutcome::default()
    };
    let parent_rule = parent_report.rule.as_option();
    let parent_rule_well = parent_rule.map_or("", |r| r.well.as_str());
    let parent_rule_marker = parent_rule.map_or("", |r| r.marker.as_str());

    let Some(prepared) = PreparedChildren::build(
        &parent_report.pdk,
        high_voltage_wells_reading::CHECK,
        inputs,
        |cb| {
            let raw = cb.report;
            if raw.pdk != parent_report.pdk
                || !raw.unchecked.is_empty()
                || !raw.error.is_empty()
                || raw.unanswered
            {
                return None;
            }
            let crule = raw.rule.as_option();
            let rule_well = crule.map_or("", |r| r.well.as_str()).to_owned();
            let rule_marker = crule.map_or("", |r| r.marker.as_str()).to_owned();
            let mut parts: HashMap<WellPartAtomKey, (f64, f64)> = HashMap::new();
            for cf in &raw.wells {
                if !cf.falls_short || !cf.high {
                    continue;
                }
                if !cf.volts.is_finite() || !cf.beyond_v.is_finite() {
                    continue;
                }
                let Some(above_v_bits) = finite_bits(cf.above_v) else {
                    continue;
                };
                for cp in &cf.parts {
                    if cp.marked {
                        continue;
                    }
                    let Some(rects) = lift_rects(&cp.rects, &cp.instance, cp.transform.as_option())
                    else {
                        continue;
                    };
                    let key = WellPartAtomKey {
                        net: cf.item.clone(),
                        above_v_bits,
                        rects,
                    };
                    parts
                        .entry(key)
                        .and_modify(|(bv, bb)| {
                            if cf.volts > *bv || (cf.volts == *bv && cf.beyond_v > *bb) {
                                *bv = cf.volts;
                                *bb = cf.beyond_v;
                            }
                        })
                        .or_insert((cf.volts, cf.beyond_v));
                }
            }
            Some(PreparedWellsChild {
                rule_well,
                rule_marker,
                parts,
            })
        },
    ) else {
        return outcome;
    };

    let mut inherited_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (f_idx, pf) in parent_report.wells.iter().enumerate() {
        if !pf.falls_short || !pf.high || pf.parts.is_empty() {
            continue;
        }
        let Some(above_v_bits) = finite_bits(pf.above_v) else {
            continue;
        };
        let mut own_unmarked = 0usize;
        let mut first_own_origin: Option<(f64, f64)> = None;
        let mut residual_parts = Vec::with_capacity(pf.parts.len());
        let mut any_inherited = false;
        let mut worse_info: Option<WorseThanChild> = None;

        for (p_idx, part) in pf.parts.iter().enumerate() {
            if part.marked {
                residual_parts.push(part.clone());
                continue;
            }
            let mut matched_inherited = false;
            if !part.local_net.is_empty()
                && !part.rects.is_empty()
                && let Some((_, child_prep)) =
                    prepared.resolve(&part.instance, &part.field, &part.child)
                && child_prep.rule_well == parent_rule_well
                && child_prep.rule_marker == parent_rule_marker
            {
                let key = WellPartAtomKey {
                    net: part.local_net.clone(),
                    above_v_bits,
                    rects: sorted_rects(&part.rects),
                };
                if let Some(&(c_volts, c_beyond)) = child_prep.parts.get(&key) {
                    if pf.volts.is_finite()
                        && pf.beyond_v.is_finite()
                        && pf.volts <= c_volts
                        && pf.beyond_v <= c_beyond
                    {
                        matched_inherited = true;
                        any_inherited = true;
                        outcome.inherited.push(InheritedWellPart {
                            finding: f_idx,
                            part: p_idx,
                            instance: part.instance.clone(),
                            child: part.child.clone(),
                        });
                        record_inherited_item(&mut inherited_items, &pf.item, &part.child);
                    } else if worse_info.is_none() {
                        worse_info = Some(WorseThanChild {
                            child: part.child.clone(),
                            instance: part.instance.clone(),
                            child_value: format!("{} V", format_general(c_volts, 4)),
                            unit: String::new(),
                        });
                    }
                }
            }
            if !matched_inherited {
                own_unmarked += 1;
                if own_unmarked == 1 {
                    first_own_origin = well_part_parent_origin_um(part);
                }
                residual_parts.push(part.clone());
            }
        }

        if any_inherited {
            let res_wf = &mut outcome.residual.wells[f_idx];
            res_wf.parts = residual_parts;
            res_wf.falls_short = own_unmarked > 0;
            if own_unmarked > 0
                && let Some((x_um, y_um)) = first_own_origin
            {
                res_wf.x_um = x_um;
                res_wf.y_um = y_um;
            }
        }
        if outcome.residual.wells[f_idx].falls_short
            && let Some(w_info) = worse_info
        {
            outcome.worse_than_child.insert(pf.item.clone(), w_info);
        }
    }

    outcome.inherited_children = summarize_inherited(
        outcome
            .inherited
            .iter()
            .map(|w| (w.child.as_str(), w.instance.as_str())),
    );
    outcome.inherited_items = finalize_inherited_items(inherited_items);
    outcome
}
