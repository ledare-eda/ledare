// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared sign-off inheritance comparison for the sign-off judge, the sign-off
//! table, and the sign-off view (`docs/proposals/done/inherited_shortfalls.md`).
//!
//! A finding part (or stated single cut / matched-cut waiver) in a placed
//! child's cell belongs to that child, and is excluded from the parent's owned
//! findings and listing, only when all six inheritance rules hold:
//!
//! 1. **The holder**: a single direct (level-1) instance holds every atom of
//!    the part.
//! 2. **The exact child**: `(instance, field, child)` is present in the
//!    parent's verified `SignoffReport.tested_children` and matches a loaded
//!    direct child baseline on the same PDK.
//! 3. **The same finding**: each atom matches the child's own report in the
//!    child's top-cell frame (lifting nested child parts through their
//!    `CellTransform` so inheritance chains through arbitrary hierarchy depth).
//! 4. **The same effective inputs**: parent and child agree exactly on every
//!    estimate relevant to the check (declined status and overridden figures),
//!    and the child's raw finding still falls short under the child's own
//!    effective inputs.
//! 5. **No worse, without tolerance**: exact integer comparison for counts and
//!    nanometres (e.g. `parent.enclosure_nm >= child.enclosure_nm`).
//! 6. **A valid baseline**: the child did not opt out (`unchecked`), its report
//!    lists the check in `checked`, and it reports no `errors` for that check.
//!
//! Whenever any rule cannot be established, the part stays wholly the parent's.
//! Full-evidence invariants (unstated single cuts, matched-cut shared-cut deck
//! reconciliation, stale `no_matched_enclosures` statements with `cuts == 0`,
//! and report errors) are never inherited.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::Rect;
use exceptions_rust_proto::ledare::EffectiveInputs;
use num_bigint::BigUint;
use num_traits::{ToPrimitive, Zero};
use python_format::{format_g, true_divide, true_divide_wide};
use report_rust_proto::ledare::{
    CellTransform, ContactCoveragePart, FindingPart, LayerRect, SignoffFinding, SignoffReport,
    StatedCutPart, StatedMatchedCuts, StatedSingleCuts, finding_part,
};

use crate::falls_short;

const REDUNDANT_CUTS: &str = "redundant_cuts";
const WELL_BIAS: &str = "well_bias";
const MATCHED_CUTS: &str = "matched_cuts";
const TAP_CONTACTS: &str = "tap_contacts";
const CONTACT_COVERAGE: &str = "contact_coverage";
const ROUTING_OVER_RESISTORS: &str = "routing_over_resistors";
const MOS_CAPACITOR_AREA: &str = "mos_capacitor_area";
const SPEED_CRITICAL_FANOUT: &str = "speed_critical_fanout";

/// Returns whether `hazard` reads fill polygons (Rule 2: a placement whose
/// fill the parent pruned keeps its baseline only for checks that read no
/// fill). Fails closed (`true`) for any hazard not known to ignore fill.
pub(crate) fn check_reads_fill(hazard: &str) -> bool {
    !matches!(
        hazard,
        REDUNDANT_CUTS
            | WELL_BIAS
            | MATCHED_CUTS
            | TAP_CONTACTS
            | CONTACT_COVERAGE
            | ROUTING_OVER_RESISTORS
            | MOS_CAPACITOR_AREA
            | SPEED_CRITICAL_FANOUT
    )
}

/// Returns whether `parent_report.removed_fill` records pruned fill for direct
/// placement `instance` (matching exact path `instance`, any descendant
/// `"{instance}/..."`, or any array member `"{instance}[...]"`).
pub(crate) fn has_pruned_fill(parent_report: &SignoffReport, instance: &str) -> bool {
    if instance.is_empty() {
        return false;
    }
    parent_report.removed_fill.iter().any(|rf| {
        rf.path == instance
            || rf
                .path
                .strip_prefix(instance)
                .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('['))
    })
}

/// A loaded direct laid-out child's baseline on one PDK.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildBaseline<'a> {
    /// Declared child field name (matches `TestedChild.field`).
    pub field: &'a str,
    /// Child target label (matches `TestedChild.target`).
    pub target: &'a str,
    /// Child's reason-free `EffectiveInputs` on this PDK.
    pub inputs: &'a EffectiveInputs,
    /// Child's raw `SignoffReport` on this PDK.
    pub report: &'a SignoffReport,
}

/// Inputs to the shared inheritance comparison for a sign-off report.
#[derive(Clone, Debug, Default)]
pub struct InheritanceInputs<'a> {
    /// Parent's own reason-free `EffectiveInputs` on this PDK.
    /// When `None`, Rule 4 cannot be established and nothing is inherited.
    pub self_inputs: Option<&'a EffectiveInputs>,
    /// Loaded direct laid-out children's baselines.
    pub children: Vec<ChildBaseline<'a>>,
}

/// Per-child target summary of inherited entries on a report/line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedChildSummary {
    /// Child Bazel target label (e.g. `//blocks/inverter:inverter`).
    pub target: String,
    /// Direct (level-1) instance names of this child contributing inherited
    /// entries, sorted in natural order, each once.
    pub instances: Vec<String>,
    /// Number of inherited entries (one per table `Item`) attributed to
    /// `target`.
    pub count: i64,
}

/// Detail for a parent-owned finding whose measured figure worsened a
/// verified child's own finding at the same atoms, used to quote the child's
/// own figure beside the parent's in failure messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorseThanChild {
    /// Child Bazel target label.
    pub child: String,
    /// Direct instance holding the worsened part.
    pub instance: String,
    /// Formatted measurement from the child's own report (e.g. `"0.04"`,
    /// `"2.946"`, `"0.35"`, `"12"`, `"25"`, `"12000"`, `"11"`).
    pub child_value: String,
    /// Unit of the child measurement (e.g. `"um"`, `"%"`, `"squares"`,
    /// `"um^2"`, `"devices"`).
    pub unit: String,
}

impl WorseThanChild {
    /// Human-readable suffix appended to `Unlisted` / `Beyond` failure wording.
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

/// One inherited finding or statement extracted from a parent's report,
/// mapping 1-to-1 to an inherited `Item` in the sign-off table and view.
#[derive(Clone, Debug, PartialEq)]
pub enum InheritedEntry {
    /// An inherited finding (`well_bias`, `matched_cuts`, `tap_contacts`,
    /// `contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`,
    /// or `speed_critical_fanout`).
    Finding {
        instance: String,
        child: String,
        finding: Box<SignoffFinding>,
    },
    /// Inherited `redundant_cuts` stated single cuts for one `(item, child)`
    /// pair, with each cut's direct level-1 instance and top-cell-frame `Rect`.
    StatedSingleCuts {
        item: String,
        child: String,
        cuts: Vec<(String, Rect)>,
    },
    /// An inherited `matched_cuts` `no_matched_enclosures` waiver (`cuts > 0`).
    StatedMatchedCuts {
        instance: String,
        child: String,
        statement: StatedMatchedCuts,
    },
}

impl InheritedEntry {
    /// The child target owning this inherited entry.
    pub fn child(&self) -> &str {
        match self {
            InheritedEntry::Finding { child, .. }
            | InheritedEntry::StatedSingleCuts { child, .. }
            | InheritedEntry::StatedMatchedCuts { child, .. } => child,
        }
    }

    /// The item name as the check names it (`f.item`, `s.item`, or `""` for
    /// `StatedMatchedCuts`, which is not listed in exceptions files).
    pub fn item_name(&self) -> &str {
        match self {
            InheritedEntry::Finding { finding, .. } => &finding.item,
            InheritedEntry::StatedSingleCuts { item, .. } => item,
            InheritedEntry::StatedMatchedCuts { statement, .. } => &statement.path,
        }
    }
}

/// Result of running the shared inheritance comparison on a `SignoffReport`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InheritanceOutcome {
    /// Parent-owned residual report after excising inherited parts/statements.
    pub residual: SignoffReport,
    /// Per-child summaries in deterministic target order (only children with
    /// `count > 0`).
    pub inherited_children: Vec<InheritedChildSummary>,
    /// All inherited entries in deterministic order, 1-to-1 with table items.
    pub inherited_entries: Vec<InheritedEntry>,
    /// Map `(hazard, item) -> sorted unique child targets` for items that had
    /// inherited parts, so stale listings of wholly-inherited items name the
    /// child(ren).
    pub inherited_items: BTreeMap<(String, String), Vec<String>>,
    /// Map `(hazard, item) -> WorseThanChild` for items whose worst remaining
    /// part worsened a child's finding at the same atoms.
    pub worse_than_child: BTreeMap<(String, String), WorseThanChild>,
}

/// Exact canonical rectangle key `(x0, y0, x1, y1)` in nm.
type RectKey = (i64, i64, i64, i64);

/// Exact sorted rectangle key `(y0, x0, y1, x1)` in nm (matching report atom
/// sort order).
type SortedRectKey = (i64, i64, i64, i64);

fn rect_key(r: &Rect) -> RectKey {
    (r.x0, r.y0, r.x1, r.y1)
}

fn sorted_rect_key(r: &Rect) -> SortedRectKey {
    (r.y0, r.x0, r.y1, r.x1)
}

fn middle(a: i64, b: i64) -> i64 {
    (i128::from(a) + i128::from(b)).div_euclid(2) as i64
}

/// Parses a non-empty canonical ASCII decimal integer string as `BigUint`.
fn parse_biguint(raw: &str) -> Option<BigUint> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    BigUint::parse_bytes(raw.as_bytes(), 10)
}

/// Exact Python true division `n / d` for display formatting, falling back to
/// float division only past `signoff_exact::BITS`.
fn biguint_divided(n: &BigUint, d: &BigUint) -> f64 {
    if n.is_zero() || d.is_zero() {
        return 0.0;
    }
    if n.bits() <= signoff_exact::BITS && d.bits() <= signoff_exact::BITS {
        return signoff_exact::divided(n, d);
    }
    n.to_f64().unwrap_or(f64::INFINITY) / d.to_f64().unwrap_or(f64::INFINITY)
}

/// Prefixes a holder-frame device name with `instance` (matching
/// `signoff_items::device`: `"M1"` -> `"X1:M1"`, `"X2:M1"` -> `"X1/X2:M1"`).
fn lift_device(instance: &str, name: &str) -> String {
    if instance.is_empty() || name.is_empty() {
        name.to_owned()
    } else if name.contains(':') {
        format!("{instance}/{name}")
    } else {
        format!("{instance}:{name}")
    }
}

fn lift_and_sort_devices(devices: &[String], instance: &str) -> Vec<String> {
    let mut out: Vec<String> = devices.iter().map(|d| lift_device(instance, d)).collect();
    out.sort();
    out
}

fn lift_and_sort_natural_devices(devices: &[String], instance: &str) -> Vec<String> {
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, String)> = devices
        .iter()
        .map(|d| {
            let lifted = lift_device(instance, d);
            (signoff_items::natural(&lifted), lifted)
        })
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, d)| d).collect()
}

fn lift_and_sort_rects(
    rects: &[Rect],
    instance: &str,
    transform: Option<&CellTransform>,
) -> Option<Vec<SortedRectKey>> {
    let mut out = Vec::with_capacity(rects.len());
    for r in rects {
        let lifted = if instance.is_empty() {
            r.clone()
        } else {
            apply_cell_transform(transform, r)?
        };
        out.push(sorted_rect_key(&lifted));
    }
    out.sort_unstable();
    Some(out)
}

fn lift_and_sort_layer_rects(
    crossings: &[LayerRect],
    instance: &str,
    transform: Option<&CellTransform>,
) -> Option<Vec<(String, SortedRectKey)>> {
    let mut out = Vec::with_capacity(crossings.len());
    for c in crossings {
        let r = c.rect.as_option()?;
        let lifted = if instance.is_empty() {
            r.clone()
        } else {
            apply_cell_transform(transform, r)?
        };
        out.push((c.layer.clone(), sorted_rect_key(&lifted)));
    }
    out.sort_unstable();
    Some(out)
}

/// Computes the top-cell bounding box of `rects` lifted via `transform`.
fn top_bbox_of_rects(
    rects: &[Rect],
    instance: &str,
    transform: Option<&CellTransform>,
) -> Option<Rect> {
    let mut bbox: Option<Rect> = None;
    for r in rects {
        let lifted = if instance.is_empty() {
            r.clone()
        } else {
            apply_cell_transform(transform, r)?
        };
        bbox = Some(match bbox {
            None => lifted,
            Some(b) => Rect {
                x0: b.x0.min(lifted.x0),
                y0: b.y0.min(lifted.y0),
                x1: b.x1.max(lifted.x1),
                y1: b.y1.max(lifted.y1),
                ..Default::default()
            },
        });
    }
    bbox
}

/// Applies `CellTransform` (mirror about x if `mirror`, then CCW rotation by
/// `rotation` degrees, then translate by `(x, y)`), failing closed (`None`) on
/// missing transform, invalid rotation, or 64-bit overflow.
pub(crate) fn apply_cell_transform(t: Option<&CellTransform>, r: &Rect) -> Option<Rect> {
    let t = t?;
    let rot = t.rotation.rem_euclid(360);
    let transform_point = |x: i64, y: i64| -> Option<(i64, i64)> {
        let xi = i128::from(x);
        let yi = if t.mirror {
            -i128::from(y)
        } else {
            i128::from(y)
        };
        let (rx, ry) = match rot {
            0 => (xi, yi),
            90 => (-yi, xi),
            180 => (-xi, -yi),
            270 => (yi, -xi),
            _ => return None,
        };
        let tx = i64::try_from(rx + i128::from(t.x)).ok()?;
        let ty = i64::try_from(ry + i128::from(t.y)).ok()?;
        Some((tx, ty))
    };
    let (ax, ay) = transform_point(r.x0, r.y0)?;
    let (bx, by) = transform_point(r.x1, r.y1)?;
    Some(Rect {
        x0: ax.min(bx),
        y0: ay.min(by),
        x1: ax.max(bx),
        y1: ay.max(by),
        ..Default::default()
    })
}

/// Canonical natural sort key matching `table::words::natural` / Python's
/// `re.split(r"([0-9]+)", item)`: alternating `Text` (at even indices) and
/// `Number` (at odd indices, numeric value with no digit cap).
fn natural_key(item: &str) -> Vec<signoff_items::NamePart> {
    let parts = signoff_items::natural(item);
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
/// and `"X1"`) by full-string code-point order. Shared with
/// `signoff_table::words::natural_set` so `InheritedChildSummary.instances` and
/// `gate::consistent` always agree.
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

/// Atom key for one stated single cut in the child's top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StatedCutAtom {
    item: String,
    layer: String,
    rect: RectKey,
    block: String,
    subcell: String,
    cell: String,
    via: String,
    sized: bool,
    sized_device: String,
    sized_terminal: String,
}

/// Atom key for one failing `matched_cuts` part in the child's top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MatchedCutKey {
    item: String,
    cut_layer: String,
    conductor: String,
    cut: RectKey,
    required_nm: i64,
}

/// Atom key for one failing `tap_contacts` region in the child's top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TapContactsKey {
    item: String,
    devices: Vec<String>,
    contacts: Vec<SortedRectKey>,
    limit_bits: u64,
    at_least: bool,
    may_equal: bool,
    guideline: bool,
    estimate: String,
}

/// Atom key for one failing `contact_coverage` run in the child's top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ContactCoverageKey {
    item: String,
    layer: String,
    by_squares: bool,
    shapes: Vec<SortedRectKey>,
    segments: Vec<SortedRectKey>,
    cuts: Vec<SortedRectKey>,
    channels: Vec<SortedRectKey>,
    limit_half_nm: i64,
    limit_squares_bits: u64,
    effective_limit_bits: u64,
    guideline: bool,
    estimate: String,
}

/// Measured value of one failing `contact_coverage` run in a child's report.
#[derive(Clone, Copy, Debug)]
enum ContactCoverageVal {
    Diffusion(i64),
    Squares(f64),
}

impl ContactCoverageVal {
    fn same_exact(self, other: Self) -> bool {
        match (self, other) {
            (Self::Diffusion(a), Self::Diffusion(b)) => a == b,
            (Self::Squares(a), Self::Squares(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

/// Key for one covered `routing_over_resistors` strip in the child's top-cell
/// frame; crossings are stored in `ResistorRoutingBaseline` so parent strips
/// with a subset of crossings match under Rule 3.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ResistorRoutingKey {
    item: String,
    body: SortedRectKey,
    limit_bits: u64,
    at_least: bool,
    may_equal: bool,
    guideline: bool,
    estimate: String,
}

/// Measured child baseline for one `routing_over_resistors` strip.
struct ResistorRoutingBaseline {
    crossings: HashSet<(String, SortedRectKey)>,
    covered_area_nm2: BigUint,
    body_area_nm2: BigUint,
}

/// Key for a `mos_capacitor_area` finding in the child's top-cell frame;
/// devices and dummies are stored in `MosCapacitorBaseline` so parent findings
/// with a subset of child capacitors/dummies match under Rule 3.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MosCapacitorKey {
    item: String,
    limit_bits: u64,
    at_least: bool,
    may_equal: bool,
    guideline: bool,
    estimate: String,
}

/// Measured child baseline for `mos_capacitor_area`.
struct MosCapacitorBaseline {
    devices: HashSet<String>,
    dummies: HashSet<String>,
    area: BigUint,
}

/// Figure-and-net key for a `speed_critical_fanout` finding in the child's
/// top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SpeedCriticalKey {
    item: String,
    raw_limit: i64,
    limit_bits: u64,
    at_least: bool,
    may_equal: bool,
    guideline: bool,
    estimate: String,
}

/// Verdict of comparing a whole-finding check against a child baseline.
enum WholeMatch {
    Inherited { instance: String, child: String },
    Worse(WorseThanChild),
    Owned,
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
                && po
                    .figures
                    .iter()
                    .zip(&co.figures)
                    .all(|(pf, cf)| pf.name == cf.name && pf.value == cf.value)
        }
        _ => false,
    }
}

fn has_scalar_override(inputs: &EffectiveInputs, estimate: &str) -> bool {
    !estimate.is_empty()
        && inputs
            .overridden
            .iter()
            .any(|o| o.estimate == estimate && o.figures.iter().any(|fig| fig.name.is_empty()))
}

/// Evaluates a child's raw finding under the child's own `EffectiveInputs`
/// (Rule 4: applies scalar estimate overrides and returns `None` when the
/// estimate is declined, the override is invalid, or the finding no longer
/// falls short under the child's own effective inputs).
fn effective_child_finding(
    cf: &SignoffFinding,
    child_inputs: &EffectiveInputs,
) -> Option<SignoffFinding> {
    if !cf.estimate.is_empty() {
        if child_inputs.declined.iter().any(|d| d == &cf.estimate) {
            return None;
        }
        if let Some(ovr) = child_inputs
            .overridden
            .iter()
            .find(|o| o.estimate == cf.estimate)
            && let Some(scalar) = ovr.figures.iter().find(|fig| fig.name.is_empty())
        {
            let figure = scalar.value;
            if !figure.is_finite() || figure <= 0.0 {
                return None;
            }
            let ratio = if cf.at_least {
                if cf.value != 0.0 {
                    figure / cf.value
                } else {
                    f64::INFINITY
                }
            } else {
                cf.value / figure
            };
            let mut adjusted = cf.clone();
            adjusted.limit = figure;
            adjusted.ratio = ratio;
            return falls_short(&adjusted).then_some(adjusted);
        }
    }
    falls_short(cf).then(|| cf.clone())
}

/// Evaluates whether a child's raw finding still falls short under the child's
/// own `EffectiveInputs` (Rule 4).
fn child_finding_falls_short(cf: &SignoffFinding, child_inputs: &EffectiveInputs) -> bool {
    effective_child_finding(cf, child_inputs).is_some()
}

/// Checks Rules 1, 2, 4, and 6 for `(instance, field, child)` on `hazard`.
struct BaselineValidator<'a> {
    parent_report: &'a SignoffReport,
    self_inputs: &'a EffectiveInputs,
    tested: HashSet<(&'a str, &'a str, &'a str)>,
    /// Maps `field -> Some(baseline)` when unique, or `None` when duplicated.
    by_field: HashMap<&'a str, Option<&'a ChildBaseline<'a>>>,
}

impl<'a> BaselineValidator<'a> {
    fn new(
        parent_report: &'a SignoffReport,
        self_inputs: &'a EffectiveInputs,
        children: &'a [ChildBaseline<'a>],
    ) -> Self {
        let tested: HashSet<(&str, &str, &str)> = parent_report
            .tested_children
            .iter()
            .filter(|tc| !tc.instance.is_empty() && !tc.field.is_empty() && !tc.target.is_empty())
            .map(|tc| (tc.instance.as_str(), tc.field.as_str(), tc.target.as_str()))
            .collect();
        let mut by_field: HashMap<&str, Option<&ChildBaseline<'a>>> = HashMap::new();
        for cb in children {
            if cb.field.is_empty() || cb.target.is_empty() {
                continue;
            }
            by_field
                .entry(cb.field)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(cb));
        }
        Self {
            parent_report,
            self_inputs,
            tested,
            by_field,
        }
    }

    /// Returns the verified, valid child baseline for `(instance, field, child)`
    /// on `hazard` when Rules 1, 2, 4, and 6 all hold; `None` otherwise.
    fn valid_child(
        &self,
        instance: &str,
        field: &str,
        child: &str,
        hazard: &str,
    ) -> Option<&'a ChildBaseline<'a>> {
        if instance.is_empty() || field.is_empty() || child.is_empty() {
            return None;
        }
        // Rules 1 & 2: verified direct placement of declared child field.
        if !self.tested.contains(&(instance, field, child)) {
            return None;
        }
        // Rule 2 (pruned fill): a placement whose fill the parent pruned keeps
        // the child's baseline only for a check that reads no fill.
        if check_reads_fill(hazard) && has_pruned_fill(self.parent_report, instance) {
            return None;
        }
        let cb = (*self.by_field.get(field)?)?;
        if cb.target != child || cb.report.pdk != self.parent_report.pdk {
            return None;
        }
        // Rule 6: valid baseline on this PDK for `hazard`.
        if cb.inputs.unchecked.iter().any(|u| u == hazard)
            || !cb.report.checked.iter().any(|c| c == hazard)
            || cb.report.errors.iter().any(|e| e.hazard == hazard)
        {
            return None;
        }
        // Rule 4: parent and child agree on every estimate relevant to `hazard`.
        let mut estimates: HashSet<&str> = HashSet::new();
        for e in &self.parent_report.estimated {
            if e.hazard == hazard && !e.estimate.is_empty() {
                estimates.insert(e.estimate.as_str());
            }
        }
        for f in &self.parent_report.findings {
            if f.hazard == hazard && !f.estimate.is_empty() {
                estimates.insert(f.estimate.as_str());
            }
        }
        for e in &cb.report.estimated {
            if e.hazard == hazard && !e.estimate.is_empty() {
                estimates.insert(e.estimate.as_str());
            }
        }
        for f in &cb.report.findings {
            if f.hazard == hazard && !f.estimate.is_empty() {
                estimates.insert(f.estimate.as_str());
            }
        }
        for est in estimates {
            if !effective_estimate_matches(self.self_inputs, cb.inputs, est) {
                return None;
            }
        }
        Some(cb)
    }
}

/// Builds the set of stated single-cut atoms in a child's top-cell frame.
fn index_child_stated_cuts(child_report: &SignoffReport) -> HashSet<StatedCutAtom> {
    let mut atoms = HashSet::new();
    for cs in &child_report.stated {
        let Ok(expected) = usize::try_from(cs.cuts) else {
            continue;
        };
        let total: usize = cs.parts.iter().map(|p| p.cuts.len()).sum();
        if cs.parts.is_empty() || total != expected {
            continue;
        }
        for cp in &cs.parts {
            let lifted_block = if cp.instance.is_empty() {
                cp.block.clone()
            } else if cp.block.is_empty() {
                cp.instance.clone()
            } else {
                format!("{}/{}", cp.instance, cp.block)
            };
            let lifted_sized_device = if !cp.sized {
                cp.sized_device.clone()
            } else {
                lift_device(&cp.instance, &cp.sized_device)
            };
            for cut in &cp.cuts {
                let lifted_rect = if cp.instance.is_empty() {
                    cut.clone()
                } else {
                    let Some(r) = apply_cell_transform(cp.transform.as_option(), cut) else {
                        continue;
                    };
                    r
                };
                atoms.insert(StatedCutAtom {
                    item: cs.item.clone(),
                    layer: cp.layer.clone(),
                    rect: rect_key(&lifted_rect),
                    block: lifted_block.clone(),
                    subcell: cp.subcell.clone(),
                    cell: cp.cell.clone(),
                    via: cp.via.clone(),
                    sized: cp.sized,
                    sized_device: lifted_sized_device.clone(),
                    sized_terminal: cp.sized_terminal.clone(),
                });
            }
        }
    }
    atoms
}

/// Builds a map of failing `matched_cuts` parts in a child's top-cell frame:
/// `MatchedCutKey -> Some(enclosure_nm)` (or `None` on conflicting duplicates,
/// failing closed).
fn index_child_matched_cuts(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> HashMap<MatchedCutKey, Option<i64>> {
    let mut index: HashMap<MatchedCutKey, Option<i64>> = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != MATCHED_CUTS || !child_finding_falls_short(cf, child_inputs) {
            continue;
        }
        for cp in &cf.parts {
            let Some(finding_part::Detail::MatchedCut(cmc)) = &cp.detail else {
                continue;
            };
            let Some(cut) = cmc.cut.as_option() else {
                continue;
            };
            if cmc.enclosure_nm >= cmc.required_nm {
                continue;
            }
            let lifted_rect = if cp.instance.is_empty() {
                cut.clone()
            } else {
                let Some(r) = apply_cell_transform(cp.transform.as_option(), cut) else {
                    continue;
                };
                r
            };
            let key = MatchedCutKey {
                item: cf.item.clone(),
                cut_layer: cmc.cut_layer.clone(),
                conductor: cmc.conductor.clone(),
                cut: rect_key(&lifted_rect),
                required_nm: cmc.required_nm,
            };
            index
                .entry(key)
                .and_modify(|slot| {
                    if *slot != Some(cmc.enclosure_nm) {
                        *slot = None;
                    }
                })
                .or_insert(Some(cmc.enclosure_nm));
        }
    }
    index
}

/// Reconstructs a `matched_cuts` `SignoffFinding` from a non-empty list of
/// `(FindingPart, top_rect)` pairs using the exact worst-part selection and
/// formatting of `cells/matched.rs`.
fn reconstruct_matched_finding(
    template: &SignoffFinding,
    parts: &[(FindingPart, Rect)],
) -> (SignoffFinding, usize) {
    let mut best_idx = 0usize;
    let mut best_ratio = f64::NEG_INFINITY;
    let mut best_pos = (i64::MAX, i64::MAX);
    let mut best_val = 0i64;
    let mut best_req = 0i64;
    let mut best_cond = "";
    let mut best_cut_layer = "";

    let custom_limit = !template.estimate.is_empty();

    for (idx, (part, top_rect)) in parts.iter().enumerate() {
        let Some(finding_part::Detail::MatchedCut(mc)) = &part.detail else {
            continue;
        };
        let value_um = true_divide(mc.enclosure_nm.max(0), 1000);
        let ratio = if custom_limit {
            if value_um != 0.0 {
                template.limit / value_um
            } else {
                f64::INFINITY
            }
        } else if mc.enclosure_nm > 0 {
            true_divide(mc.required_nm, mc.enclosure_nm)
        } else {
            f64::INFINITY
        };
        let pos = (top_rect.y0, top_rect.x0);
        if idx == 0 || ratio > best_ratio || (ratio == best_ratio && pos < best_pos) {
            best_idx = idx;
            best_ratio = ratio;
            best_pos = pos;
            best_val = mc.enclosure_nm;
            best_req = mc.required_nm;
            best_cond = mc.conductor.as_str();
            best_cut_layer = mc.cut_layer.as_str();
        }
    }

    let (_, best_rect) = &parts[best_idx];
    let context = if best_val < 0 {
        format!("{best_cond} doesn't cover a {best_cut_layer}")
    } else {
        format!(
            "{best_cond} reaches {} um past a {best_cut_layer} on its narrowest side",
            format_g(true_divide(best_val, 1000))
        )
    };
    let limit = if custom_limit {
        template.limit
    } else {
        true_divide(best_req, 1000)
    };
    let reconstructed = SignoffFinding {
        x_um: Some(true_divide(middle(best_rect.x0, best_rect.x1), 1000)),
        y_um: Some(true_divide(middle(best_rect.y0, best_rect.y1), 1000)),
        value: true_divide(best_val.max(0), 1000),
        limit,
        ratio: best_ratio,
        context,
        parts: parts.iter().map(|(p, _)| p.clone()).collect(),
        ..template.clone()
    };
    (reconstructed, best_idx)
}

type TapContactsIndex = HashMap<TapContactsKey, Option<(BigUint, BigUint)>>;
type ContactCoverageIndex = HashMap<ContactCoverageKey, Option<ContactCoverageVal>>;
type ResistorRoutingIndex = HashMap<ResistorRoutingKey, Option<ResistorRoutingBaseline>>;
type MosCapacitorIndex = HashMap<MosCapacitorKey, Option<MosCapacitorBaseline>>;
type SpeedCriticalIndex = HashMap<SpeedCriticalKey, Option<(Vec<String>, i64)>>;

#[derive(Default)]
struct ChildCaches<'a> {
    matched_cuts: HashMap<&'a str, HashMap<MatchedCutKey, Option<i64>>>,
    tap_contacts: HashMap<&'a str, TapContactsIndex>,
    contact_coverage: HashMap<&'a str, ContactCoverageIndex>,
    resistor_routing: HashMap<&'a str, ResistorRoutingIndex>,
    mos_capacitor: HashMap<&'a str, MosCapacitorIndex>,
    speed_critical: HashMap<&'a str, SpeedCriticalIndex>,
}

fn contact_coverage_part_valid(cc: &ContactCoveragePart) -> bool {
    if cc.shapes.is_empty() || cc.segments.is_empty() {
        return false;
    }
    if cc.by_squares {
        cc.squares.is_finite()
            && cc.squares > 0.0
            && cc.limit_squares.is_finite()
            && cc.limit_squares > 0.0
    } else {
        cc.span_half_nm > 0 && cc.limit_half_nm > 0
    }
}

fn contact_coverage_part_value(cc: &ContactCoveragePart) -> f64 {
    if cc.by_squares {
        cc.squares
    } else {
        true_divide(cc.span_half_nm, 2000)
    }
}

fn contact_coverage_raw_limit(cc: &ContactCoveragePart) -> f64 {
    if cc.by_squares {
        cc.limit_squares
    } else {
        true_divide(cc.limit_half_nm, 2000)
    }
}

/// Returns true when a scalar estimate override tightened `f.limit` below the
/// raw check limit on a finding whose raw value already failed the raw limit.
/// In that case `cells::ranked_with_parts` only recorded runs exceeding the
/// raw limit, so a parent-owned run between `f.limit` and `raw_limit` could
/// be absent from `f.parts`; fail closed to parent ownership.
fn contact_coverage_parts_may_be_incomplete(f: &SignoffFinding, overridden: bool) -> bool {
    if !overridden {
        return false;
    }
    f.parts.iter().any(|pp| {
        matches!(
            &pp.detail,
            Some(finding_part::Detail::ContactCoverage(cc))
                if {
                    let raw_limit = contact_coverage_raw_limit(cc);
                    raw_limit > 0.0 && f.limit < raw_limit && f.value / raw_limit > 1.0
                }
        )
    })
}

fn contact_coverage_part_fails(cc: &ContactCoveragePart, eff_limit: f64, overridden: bool) -> bool {
    if !eff_limit.is_finite() || eff_limit <= 0.0 {
        return false;
    }
    let val = contact_coverage_part_value(cc);
    let ratio = val / eff_limit;
    if ratio.is_nan() || ratio <= 1.0 {
        return false;
    }
    if overridden {
        true
    } else if cc.by_squares {
        cc.squares > cc.limit_squares
    } else {
        cc.span_half_nm > cc.limit_half_nm
    }
}

fn index_child_tap_contacts(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> TapContactsIndex {
    let mut index: TapContactsIndex = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != TAP_CONTACTS || cf.parts.len() != 1 {
            continue;
        }
        let Some(eff_cf) = effective_child_finding(cf, child_inputs) else {
            continue;
        };
        let cp = &cf.parts[0];
        let Some(finding_part::Detail::TapContacts(ctp)) = &cp.detail else {
            continue;
        };
        if ctp.devices.is_empty() {
            continue;
        }
        let (Some(child_tap), Some(child_chan)) = (
            parse_biguint(&ctp.tap_contact_area_nm2),
            parse_biguint(&ctp.channel_area_nm2),
        ) else {
            continue;
        };
        if child_chan.is_zero() {
            continue;
        }
        let Some(contacts) =
            lift_and_sort_rects(&ctp.contacts, &cp.instance, cp.transform.as_option())
        else {
            continue;
        };
        let key = TapContactsKey {
            item: cf.item.clone(),
            devices: lift_and_sort_devices(&ctp.devices, &cp.instance),
            contacts,
            limit_bits: eff_cf.limit.to_bits(),
            at_least: eff_cf.at_least,
            may_equal: eff_cf.may_equal,
            guideline: eff_cf.guideline,
            estimate: eff_cf.estimate,
        };
        index
            .entry(key)
            .and_modify(|slot| {
                if slot
                    .as_ref()
                    .is_some_and(|(t, c)| *t != child_tap || *c != child_chan)
                {
                    *slot = None;
                }
            })
            .or_insert(Some((child_tap, child_chan)));
    }
    index
}

fn index_child_contact_coverage(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> ContactCoverageIndex {
    let mut index: ContactCoverageIndex = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != CONTACT_COVERAGE {
            continue;
        }
        let Some(eff_cf) = effective_child_finding(cf, child_inputs) else {
            continue;
        };
        let overridden = has_scalar_override(child_inputs, &cf.estimate);
        for cp in &cf.parts {
            let Some(finding_part::Detail::ContactCoverage(ccc)) = &cp.detail else {
                continue;
            };
            if !contact_coverage_part_valid(ccc)
                || !contact_coverage_part_fails(ccc, eff_cf.limit, overridden)
            {
                continue;
            }
            let tr = cp.transform.as_option();
            let (Some(shapes), Some(segments), Some(cuts), Some(channels)) = (
                lift_and_sort_rects(&ccc.shapes, &cp.instance, tr),
                lift_and_sort_rects(&ccc.segments, &cp.instance, tr),
                lift_and_sort_rects(&ccc.cuts, &cp.instance, tr),
                lift_and_sort_rects(&ccc.channels, &cp.instance, tr),
            ) else {
                continue;
            };
            let (limit_half_nm, limit_squares_bits, val) = if ccc.by_squares {
                (
                    0,
                    ccc.limit_squares.to_bits(),
                    ContactCoverageVal::Squares(ccc.squares),
                )
            } else {
                (
                    ccc.limit_half_nm,
                    0,
                    ContactCoverageVal::Diffusion(ccc.span_half_nm),
                )
            };
            let key = ContactCoverageKey {
                item: cf.item.clone(),
                layer: ccc.layer.clone(),
                by_squares: ccc.by_squares,
                shapes,
                segments,
                cuts,
                channels,
                limit_half_nm,
                limit_squares_bits,
                effective_limit_bits: eff_cf.limit.to_bits(),
                guideline: eff_cf.guideline,
                estimate: eff_cf.estimate.clone(),
            };
            index
                .entry(key)
                .and_modify(|slot| {
                    if slot.is_some_and(|prev| !prev.same_exact(val)) {
                        *slot = None;
                    }
                })
                .or_insert(Some(val));
        }
    }
    index
}

fn index_child_resistor_routing(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> ResistorRoutingIndex {
    let mut index: ResistorRoutingIndex = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != ROUTING_OVER_RESISTORS {
            continue;
        }
        let Some(eff_cf) = effective_child_finding(cf, child_inputs) else {
            continue;
        };
        for cp in &cf.parts {
            let Some(finding_part::Detail::ResistorRouting(crr)) = &cp.detail else {
                continue;
            };
            let Some(raw_body) = crr.body.as_option() else {
                continue;
            };
            let (Some(child_cov), Some(child_body)) = (
                parse_biguint(&crr.covered_area_nm2),
                parse_biguint(&crr.body_area_nm2),
            ) else {
                continue;
            };
            if child_body.is_zero() {
                continue;
            }
            let lifted_body = if cp.instance.is_empty() {
                raw_body.clone()
            } else {
                let Some(r) = apply_cell_transform(cp.transform.as_option(), raw_body) else {
                    continue;
                };
                r
            };
            let Some(crossings_vec) =
                lift_and_sort_layer_rects(&crr.crossings, &cp.instance, cp.transform.as_option())
            else {
                continue;
            };
            if crossings_vec.is_empty() {
                continue;
            }
            let crossings: HashSet<(String, SortedRectKey)> = crossings_vec.into_iter().collect();
            let key = ResistorRoutingKey {
                item: cf.item.clone(),
                body: sorted_rect_key(&lifted_body),
                limit_bits: eff_cf.limit.to_bits(),
                at_least: eff_cf.at_least,
                may_equal: eff_cf.may_equal,
                guideline: eff_cf.guideline,
                estimate: eff_cf.estimate.clone(),
            };
            index
                .entry(key)
                .and_modify(|slot| {
                    if slot.as_ref().is_some_and(|prev| {
                        prev.crossings != crossings
                            || prev.covered_area_nm2 != child_cov
                            || prev.body_area_nm2 != child_body
                    }) {
                        *slot = None;
                    }
                })
                .or_insert(Some(ResistorRoutingBaseline {
                    crossings,
                    covered_area_nm2: child_cov,
                    body_area_nm2: child_body,
                }));
        }
    }
    index
}

fn index_child_mos_capacitor(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> MosCapacitorIndex {
    let mut index: MosCapacitorIndex = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != MOS_CAPACITOR_AREA || cf.parts.len() != 1 {
            continue;
        }
        let Some(eff_cf) = effective_child_finding(cf, child_inputs) else {
            continue;
        };
        let cp = &cf.parts[0];
        let Some(finding_part::Detail::MosCapacitor(cmp)) = &cp.detail else {
            continue;
        };
        if cmp.devices.is_empty() && cmp.dummies.is_empty() {
            continue;
        }
        let Some(child_area) = parse_biguint(&cmp.total_area_nm2) else {
            continue;
        };
        let devices: HashSet<String> = lift_and_sort_devices(&cmp.devices, &cp.instance)
            .into_iter()
            .collect();
        let dummies: HashSet<String> = lift_and_sort_devices(&cmp.dummies, &cp.instance)
            .into_iter()
            .collect();
        let key = MosCapacitorKey {
            item: cf.item.clone(),
            limit_bits: eff_cf.limit.to_bits(),
            at_least: eff_cf.at_least,
            may_equal: eff_cf.may_equal,
            guideline: eff_cf.guideline,
            estimate: eff_cf.estimate,
        };
        index
            .entry(key)
            .and_modify(|slot| {
                if slot.as_ref().is_some_and(|prev| {
                    prev.devices != devices || prev.dummies != dummies || prev.area != child_area
                }) {
                    *slot = None;
                }
            })
            .or_insert(Some(MosCapacitorBaseline {
                devices,
                dummies,
                area: child_area,
            }));
    }
    index
}

fn index_child_speed_critical_fanout(
    child_report: &SignoffReport,
    child_inputs: &EffectiveInputs,
) -> SpeedCriticalIndex {
    let mut index: SpeedCriticalIndex = HashMap::new();
    for cf in &child_report.findings {
        if cf.hazard != SPEED_CRITICAL_FANOUT || cf.parts.len() != 1 {
            continue;
        }
        let Some(eff_cf) = effective_child_finding(cf, child_inputs) else {
            continue;
        };
        let cp = &cf.parts[0];
        let Some(finding_part::Detail::SpeedCriticalFanout(csf)) = &cp.detail else {
            continue;
        };
        if csf.fanout <= 0 || csf.limit <= 0 || csf.devices.is_empty() {
            continue;
        }
        let lifted = lift_and_sort_natural_devices(&csf.devices, &cp.instance);
        let key = SpeedCriticalKey {
            item: cf.item.clone(),
            raw_limit: csf.limit,
            limit_bits: eff_cf.limit.to_bits(),
            at_least: eff_cf.at_least,
            may_equal: eff_cf.may_equal,
            guideline: eff_cf.guideline,
            estimate: eff_cf.estimate,
        };
        index
            .entry(key)
            .and_modify(|slot| {
                if slot
                    .as_ref()
                    .is_some_and(|(devs, fan)| *devs != lifted || *fan != csf.fanout)
                {
                    *slot = None;
                }
            })
            .or_insert(Some((lifted, csf.fanout)));
    }
    index
}

/// Selects the layout-view focus rectangle for a split `contact_coverage`
/// finding part: the longest segment of `part` in the parent's top-cell
/// coordinate frame (breaking ties deterministically by `sorted_rect_key`),
/// falling back to `fallback` if `segments` is empty or cannot be lifted.
///
/// Using the longest segment's center instead of adding per-run focus
/// coordinates to `ContactCoveragePart` avoids churning `report.proto`,
/// `cells.rs`, text goldens, and binary report baselines for a UI-only pan/zoom
/// coordinate, while guaranteeing the focus point lies on drawn geometry of the
/// run (even for L- or T-shaped runs whose bounding-box center is empty space).
fn contact_coverage_focus_rect(part: &FindingPart, fallback: &Rect) -> Rect {
    let Some(finding_part::Detail::ContactCoverage(cc)) = &part.detail else {
        return fallback.clone();
    };
    let mut best: Option<(i128, SortedRectKey, Rect)> = None;
    for seg in &cc.segments {
        let Some(lifted) = (if part.instance.is_empty() {
            Some(seg.clone())
        } else {
            apply_cell_transform(part.transform.as_option(), seg)
        }) else {
            continue;
        };
        let dx = (i128::from(lifted.x1) - i128::from(lifted.x0)).abs();
        let dy = (i128::from(lifted.y1) - i128::from(lifted.y0)).abs();
        let len = dx.max(dy);
        let key = sorted_rect_key(&lifted);
        let better = match &best {
            None => true,
            Some((best_len, best_key, _)) => {
                len > *best_len || (len == *best_len && key < *best_key)
            }
        };
        if better {
            best = Some((len, key, lifted));
        }
    }
    best.map_or_else(|| fallback.clone(), |(_, _, r)| r)
}

/// Reconstructs a `contact_coverage` `SignoffFinding` from a non-empty list of
/// `(FindingPart, top_segments_bbox)` pairs.
fn reconstruct_contact_coverage_finding(
    template: &SignoffFinding,
    parts: &[(FindingPart, Rect)],
) -> (SignoffFinding, usize) {
    let mut best_idx = 0usize;
    let mut best_ratio = f64::NEG_INFINITY;
    let mut best_value = 0.0f64;
    let mut best_pos = (i64::MAX, i64::MAX, i64::MAX, i64::MAX);

    for (idx, (part, top_bbox)) in parts.iter().enumerate() {
        let Some(finding_part::Detail::ContactCoverage(cc)) = &part.detail else {
            continue;
        };
        let value = contact_coverage_part_value(cc);
        let ratio = value / template.limit;
        let pos = sorted_rect_key(top_bbox);
        if idx == 0 || ratio > best_ratio || (ratio == best_ratio && pos < best_pos) {
            best_idx = idx;
            best_ratio = ratio;
            best_value = value;
            best_pos = pos;
        }
    }

    let (best_part, best_bbox) = &parts[best_idx];
    let focus = contact_coverage_focus_rect(best_part, best_bbox);
    let reconstructed = SignoffFinding {
        x_um: Some(true_divide_wide(
            i128::from(focus.x0) + i128::from(focus.x1),
            2000,
        )),
        y_um: Some(true_divide_wide(
            i128::from(focus.y0) + i128::from(focus.y1),
            2000,
        )),
        value: best_value,
        ratio: best_ratio,
        parts: parts.iter().map(|(p, _)| p.clone()).collect(),
        ..template.clone()
    };
    (reconstructed, best_idx)
}

fn record_inherited_item(
    map: &mut BTreeMap<(String, String), Vec<String>>,
    hazard: &str,
    item: &str,
    child: &str,
) {
    let list = map.entry((hazard.to_owned(), item.to_owned())).or_default();
    if !list.iter().any(|c| c == child) {
        list.push(child.to_owned());
        list.sort();
    }
}

/// Applies the shared sign-off inheritance comparison to `report` for
/// `redundant_cuts`, `well_bias`, `matched_cuts`, `tap_contacts`,
/// `contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`, and
/// `speed_critical_fanout`.
///
/// Expects `report` to already have `apply_taken` applied for the parent's own
/// estimates. Never touches unstated single cuts (`redundant_cuts` findings),
/// `matched_cut_guidelines`, stale `stated_matched_cuts` (`cuts == 0`), or
/// `report.errors`.
pub fn apply_inheritance(
    report: &SignoffReport,
    inputs: &InheritanceInputs<'_>,
) -> InheritanceOutcome {
    let Some(self_inputs) = inputs.self_inputs else {
        return InheritanceOutcome {
            residual: report.clone(),
            ..Default::default()
        };
    };
    if inputs.children.is_empty() || report.tested_children.is_empty() {
        return InheritanceOutcome {
            residual: report.clone(),
            ..Default::default()
        };
    }

    let validator = BaselineValidator::new(report, self_inputs, &inputs.children);
    let mut residual = SignoffReport {
        findings: Vec::with_capacity(report.findings.len()),
        stated: Vec::with_capacity(report.stated.len()),
        stated_matched_cuts: Vec::with_capacity(report.stated_matched_cuts.len()),
        ..report.clone()
    };
    let mut inherited_entries: Vec<InheritedEntry> = Vec::new();
    let mut inherited_items: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut worse_than_child: BTreeMap<(String, String), WorseThanChild> = BTreeMap::new();

    // ------------------------------------------------------------------
    // 1. `redundant_cuts`: stated single cuts (`report.stated`).
    //    Unstated single cuts (`report.findings` with hazard ==
    //    `redundant_cuts`) are never inherited.
    // ------------------------------------------------------------------
    let mut stated_cut_cache: HashMap<&str, HashSet<StatedCutAtom>> = HashMap::new();
    // Preserve first-seen order of `(item, child)` pairs while grouping cuts.
    let mut inherited_stated_order: Vec<(String, String)> = Vec::new();
    let mut inherited_stated_cuts: HashMap<(String, String), Vec<(String, Rect)>> = HashMap::new();

    for s in &report.stated {
        let valid_counts = usize::try_from(s.cuts).ok().is_some_and(|expected| {
            !s.parts.is_empty() && s.parts.iter().map(|p| p.cuts.len()).sum::<usize>() == expected
        });
        if !valid_counts {
            residual.stated.push(s.clone());
            continue;
        }

        let mut any_inherited = false;
        let mut owned_parts: Vec<StatedCutPart> = Vec::new();
        let mut owned_top_rects: Vec<Rect> = Vec::new();
        let mut pending_inherited: Vec<(String, String, Rect)> = Vec::new();
        let mut lift_failed = false;

        for part in &s.parts {
            let child_atoms = validator
                .valid_child(&part.instance, &part.field, &part.child, REDUNDANT_CUTS)
                .map(|cb| {
                    stated_cut_cache
                        .entry(cb.field)
                        .or_insert_with(|| index_child_stated_cuts(cb.report))
                });

            let mut part_owned_cuts: Vec<Rect> = Vec::new();
            for cut in &part.cuts {
                let top_rect = if part.instance.is_empty() {
                    Some(cut.clone())
                } else {
                    apply_cell_transform(part.transform.as_option(), cut)
                };
                let is_inherited = if let (Some(atoms), Some(_)) = (child_atoms.as_ref(), &top_rect)
                {
                    let atom = StatedCutAtom {
                        item: part.local_item.clone(),
                        layer: part.layer.clone(),
                        rect: rect_key(cut),
                        block: part.block.clone(),
                        subcell: part.subcell.clone(),
                        cell: part.cell.clone(),
                        via: part.via.clone(),
                        sized: part.sized,
                        sized_device: part.sized_device.clone(),
                        sized_terminal: part.sized_terminal.clone(),
                    };
                    atoms.contains(&atom)
                } else {
                    false
                };

                if is_inherited {
                    any_inherited = true;
                    pending_inherited.push((
                        part.child.clone(),
                        part.instance.clone(),
                        top_rect.expect("verified above"),
                    ));
                } else {
                    part_owned_cuts.push(cut.clone());
                    if let Some(tr) = top_rect {
                        owned_top_rects.push(tr);
                    } else {
                        lift_failed = true;
                    }
                }
            }
            if !part_owned_cuts.is_empty() {
                owned_parts.push(StatedCutPart {
                    cuts: part_owned_cuts,
                    ..part.clone()
                });
            }
        }

        if !any_inherited || (!owned_parts.is_empty() && lift_failed) {
            // Either nothing matched a child, or an owned part couldn't lift
            // its cuts back into top-cell frame: fail closed on `s`.
            residual.stated.push(s.clone());
            continue;
        }

        for (child, instance, top_rect) in pending_inherited {
            record_inherited_item(&mut inherited_items, REDUNDANT_CUTS, &s.item, &child);
            let key = (s.item.clone(), child);
            let entry = inherited_stated_cuts.entry(key.clone()).or_insert_with(|| {
                inherited_stated_order.push(key);
                Vec::new()
            });
            entry.push((instance, top_rect));
        }

        if !owned_parts.is_empty() {
            let owned_count: usize = owned_parts.iter().map(|p| p.cuts.len()).sum();
            let Ok(cuts_i32) = i32::try_from(owned_count) else {
                residual.stated.push(s.clone());
                continue;
            };
            let at: Vec<String> = owned_parts
                .iter()
                .map(|p| p.via.as_str())
                .filter(|v| !v.is_empty())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(str::to_owned)
                .collect();
            owned_top_rects.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
            residual.stated.push(StatedSingleCuts {
                item: s.item.clone(),
                cuts: cuts_i32,
                why: s.why.clone(),
                at,
                singles: owned_top_rects,
                parts: owned_parts,
                ..Default::default()
            });
        }
    }

    for key in inherited_stated_order {
        let mut cuts = inherited_stated_cuts.remove(&key).unwrap_or_default();
        cuts.sort_by(|(ia, ra), (ib, rb)| {
            (ra.y0, ra.x0, ra.y1, ra.x1)
                .cmp(&(rb.y0, rb.x0, rb.y1, rb.x1))
                .then_with(|| natural_key(ia).cmp(&natural_key(ib)))
        });
        inherited_entries.push(InheritedEntry::StatedSingleCuts {
            item: key.0,
            child: key.1,
            cuts,
        });
    }

    // ------------------------------------------------------------------
    // 2. Step 2 & Step 3 findings (`report.findings`):
    //    `well_bias`, `matched_cuts`, `tap_contacts`, `contact_coverage`,
    //    `routing_over_resistors`, `mos_capacitor_area`,
    //    `speed_critical_fanout`.
    // ------------------------------------------------------------------
    let mut caches = ChildCaches::default();

    for f in &report.findings {
        match f.hazard.as_str() {
            WELL_BIAS => {
                if let Some((instance, child)) = match_well_bias(f, &validator) {
                    record_inherited_item(&mut inherited_items, WELL_BIAS, &f.item, &child);
                    inherited_entries.push(InheritedEntry::Finding {
                        instance,
                        child,
                        finding: Box::new(f.clone()),
                    });
                } else {
                    residual.findings.push(f.clone());
                }
            }
            MATCHED_CUTS => {
                if !falls_short(f) || f.parts.is_empty() {
                    residual.findings.push(f.clone());
                    continue;
                }
                let mut valid_parts = true;
                for pp in &f.parts {
                    if !matches!(&pp.detail, Some(finding_part::Detail::MatchedCut(mc)) if mc.cut.is_set())
                    {
                        valid_parts = false;
                        break;
                    }
                }
                if !valid_parts {
                    residual.findings.push(f.clone());
                    continue;
                }

                enum PartStatus {
                    Inherited {
                        instance: String,
                        child: String,
                        part: FindingPart,
                        top_rect: Rect,
                    },
                    Owned {
                        part: FindingPart,
                        top_rect: Option<Rect>,
                        worse: Option<WorseThanChild>,
                    },
                }

                let mut statuses: Vec<PartStatus> = Vec::with_capacity(f.parts.len());
                for pp in &f.parts {
                    let Some(finding_part::Detail::MatchedCut(pmc)) = &pp.detail else {
                        unreachable!("validated above");
                    };
                    let cut = pmc.cut.as_option().expect("validated above");
                    let top_rect = if pp.instance.is_empty() {
                        Some(cut.clone())
                    } else {
                        apply_cell_transform(pp.transform.as_option(), cut)
                    };
                    let matched = validator
                        .valid_child(&pp.instance, &pp.field, &pp.child, MATCHED_CUTS)
                        .and_then(|cb| {
                            let idx = caches
                                .matched_cuts
                                .entry(cb.field)
                                .or_insert_with(|| index_child_matched_cuts(cb.report, cb.inputs));
                            let key = MatchedCutKey {
                                item: pp.local_item.clone(),
                                cut_layer: pmc.cut_layer.clone(),
                                conductor: pmc.conductor.clone(),
                                cut: rect_key(cut),
                                required_nm: pmc.required_nm,
                            };
                            idx.get(&key).copied().flatten()
                        });
                    match (matched, top_rect) {
                        (Some(child_enc), Some(tr)) if pmc.enclosure_nm >= child_enc => {
                            statuses.push(PartStatus::Inherited {
                                instance: pp.instance.clone(),
                                child: pp.child.clone(),
                                part: pp.clone(),
                                top_rect: tr,
                            });
                        }
                        (Some(child_enc), tr) if pmc.enclosure_nm < child_enc => {
                            statuses.push(PartStatus::Owned {
                                part: pp.clone(),
                                top_rect: tr,
                                worse: Some(WorseThanChild {
                                    child: pp.child.clone(),
                                    instance: pp.instance.clone(),
                                    child_value: format_g(true_divide(child_enc.max(0), 1000)),
                                    unit: "um".to_owned(),
                                }),
                            });
                        }
                        (_, tr) => {
                            statuses.push(PartStatus::Owned {
                                part: pp.clone(),
                                top_rect: tr,
                                worse: None,
                            });
                        }
                    }
                }

                let any_inherited = statuses
                    .iter()
                    .any(|s| matches!(s, PartStatus::Inherited { .. }));
                let any_owned = statuses
                    .iter()
                    .any(|s| matches!(s, PartStatus::Owned { .. }));

                if !any_owned {
                    // All parts inherited! Group by `(instance, child)` in
                    // first-seen order (normally exactly one holder per item).
                    let mut holder_order: Vec<(String, String)> = Vec::new();
                    let mut by_holder: HashMap<(String, String), Vec<(FindingPart, Rect)>> =
                        HashMap::new();
                    for status in statuses {
                        if let PartStatus::Inherited {
                            instance,
                            child,
                            part,
                            top_rect,
                        } = status
                        {
                            record_inherited_item(
                                &mut inherited_items,
                                MATCHED_CUTS,
                                &f.item,
                                &child,
                            );
                            let key = (instance, child);
                            let list = by_holder.entry(key.clone()).or_insert_with(|| {
                                holder_order.push(key);
                                Vec::new()
                            });
                            list.push((part, top_rect));
                        }
                    }
                    if holder_order.len() == 1 {
                        let (instance, child) = holder_order.remove(0);
                        inherited_entries.push(InheritedEntry::Finding {
                            instance,
                            child,
                            finding: Box::new(f.clone()),
                        });
                    } else {
                        for key in holder_order {
                            let parts = by_holder.remove(&key).unwrap_or_default();
                            let (reconstructed, _) = reconstruct_matched_finding(f, &parts);
                            inherited_entries.push(InheritedEntry::Finding {
                                instance: key.0,
                                child: key.1,
                                finding: Box::new(reconstructed),
                            });
                        }
                    }
                } else if !any_inherited {
                    // No parts inherited; keep `f` verbatim, and attach
                    // `WorseThanChild` if the worst cut is worse than child.
                    residual.findings.push(f.clone());
                    type OwnedPart = ((FindingPart, Rect), Option<WorseThanChild>);
                    let owned_with_rects: Option<Vec<OwnedPart>> = statuses
                        .into_iter()
                        .map(|s| match s {
                            PartStatus::Owned {
                                part,
                                top_rect,
                                worse,
                            } => top_rect.map(|tr| ((part, tr), worse)),
                            PartStatus::Inherited { .. } => unreachable!(),
                        })
                        .collect();
                    if let Some(owned) = owned_with_rects {
                        let pairs: Vec<(FindingPart, Rect)> =
                            owned.iter().map(|(pr, _)| pr.clone()).collect();
                        let (_, best_idx) = reconstruct_matched_finding(f, &pairs);
                        if let Some(w) = &owned[best_idx].1 {
                            worse_than_child
                                .insert((MATCHED_CUTS.to_owned(), f.item.clone()), w.clone());
                        }
                    }
                } else {
                    // Mixed: drop inherited parts, reconstruct residual from
                    // owned parts. If any owned part lacks a valid top_rect,
                    // fail closed on `f`.
                    let mut owned_pairs: Vec<(FindingPart, Rect)> = Vec::new();
                    let mut owned_worse: Vec<Option<WorseThanChild>> = Vec::new();
                    let mut holder_order: Vec<(String, String)> = Vec::new();
                    let mut inherited_by_holder: HashMap<
                        (String, String),
                        Vec<(FindingPart, Rect)>,
                    > = HashMap::new();
                    let mut lift_failed = false;

                    for status in statuses {
                        match status {
                            PartStatus::Owned {
                                part,
                                top_rect: Some(tr),
                                worse,
                            } => {
                                owned_pairs.push((part, tr));
                                owned_worse.push(worse);
                            }
                            PartStatus::Owned { top_rect: None, .. } => {
                                lift_failed = true;
                                break;
                            }
                            PartStatus::Inherited {
                                instance,
                                child,
                                part,
                                top_rect,
                            } => {
                                let key = (instance, child);
                                let list =
                                    inherited_by_holder.entry(key.clone()).or_insert_with(|| {
                                        holder_order.push(key);
                                        Vec::new()
                                    });
                                list.push((part, top_rect));
                            }
                        }
                    }

                    if lift_failed {
                        residual.findings.push(f.clone());
                    } else {
                        let (reconstructed, best_idx) =
                            reconstruct_matched_finding(f, &owned_pairs);
                        residual.findings.push(reconstructed);
                        if let Some(w) = &owned_worse[best_idx] {
                            worse_than_child
                                .insert((MATCHED_CUTS.to_owned(), f.item.clone()), w.clone());
                        }
                        for key in holder_order {
                            record_inherited_item(
                                &mut inherited_items,
                                MATCHED_CUTS,
                                &f.item,
                                &key.1,
                            );
                            let parts = inherited_by_holder.remove(&key).unwrap_or_default();
                            let (inh_finding, _) = reconstruct_matched_finding(f, &parts);
                            inherited_entries.push(InheritedEntry::Finding {
                                instance: key.0,
                                child: key.1,
                                finding: Box::new(inh_finding),
                            });
                        }
                    }
                }
            }
            TAP_CONTACTS => match match_tap_contacts(f, &validator, &mut caches) {
                WholeMatch::Inherited { instance, child } => {
                    record_inherited_item(&mut inherited_items, TAP_CONTACTS, &f.item, &child);
                    inherited_entries.push(InheritedEntry::Finding {
                        instance,
                        child,
                        finding: Box::new(f.clone()),
                    });
                }
                WholeMatch::Worse(w) => {
                    residual.findings.push(f.clone());
                    worse_than_child.insert((TAP_CONTACTS.to_owned(), f.item.clone()), w);
                }
                WholeMatch::Owned => residual.findings.push(f.clone()),
            },
            CONTACT_COVERAGE => apply_contact_coverage_finding(
                f,
                &validator,
                &mut caches,
                &mut residual.findings,
                &mut inherited_entries,
                &mut inherited_items,
                &mut worse_than_child,
            ),
            ROUTING_OVER_RESISTORS => match match_resistor_routing(f, &validator, &mut caches) {
                WholeMatch::Inherited { instance, child } => {
                    record_inherited_item(
                        &mut inherited_items,
                        ROUTING_OVER_RESISTORS,
                        &f.item,
                        &child,
                    );
                    inherited_entries.push(InheritedEntry::Finding {
                        instance,
                        child,
                        finding: Box::new(f.clone()),
                    });
                }
                WholeMatch::Worse(w) => {
                    residual.findings.push(f.clone());
                    worse_than_child.insert((ROUTING_OVER_RESISTORS.to_owned(), f.item.clone()), w);
                }
                WholeMatch::Owned => residual.findings.push(f.clone()),
            },
            MOS_CAPACITOR_AREA => match match_mos_capacitor_area(f, &validator, &mut caches) {
                WholeMatch::Inherited { instance, child } => {
                    record_inherited_item(
                        &mut inherited_items,
                        MOS_CAPACITOR_AREA,
                        &f.item,
                        &child,
                    );
                    inherited_entries.push(InheritedEntry::Finding {
                        instance,
                        child,
                        finding: Box::new(f.clone()),
                    });
                }
                WholeMatch::Worse(w) => {
                    residual.findings.push(f.clone());
                    worse_than_child.insert((MOS_CAPACITOR_AREA.to_owned(), f.item.clone()), w);
                }
                WholeMatch::Owned => residual.findings.push(f.clone()),
            },
            SPEED_CRITICAL_FANOUT => {
                match match_speed_critical_fanout(f, &validator, &mut caches) {
                    WholeMatch::Inherited { instance, child } => {
                        record_inherited_item(
                            &mut inherited_items,
                            SPEED_CRITICAL_FANOUT,
                            &f.item,
                            &child,
                        );
                        inherited_entries.push(InheritedEntry::Finding {
                            instance,
                            child,
                            finding: Box::new(f.clone()),
                        });
                    }
                    WholeMatch::Worse(w) => {
                        residual.findings.push(f.clone());
                        worse_than_child
                            .insert((SPEED_CRITICAL_FANOUT.to_owned(), f.item.clone()), w);
                    }
                    WholeMatch::Owned => residual.findings.push(f.clone()),
                }
            }
            _ => {
                // Own-cells-only checks, unfinished-rule checks, and unstated
                // `redundant_cuts` findings are never inherited.
                residual.findings.push(f.clone());
            }
        }
    }

    // ------------------------------------------------------------------
    // 3. `matched_cuts`: stated waivers (`report.stated_matched_cuts`).
    //    Stale waivers (`cuts == 0`) are never inherited.
    // ------------------------------------------------------------------
    for s in &report.stated_matched_cuts {
        if s.cuts <= 0 {
            residual.stated_matched_cuts.push(s.clone());
            continue;
        }
        let matched = validator
            .valid_child(&s.instance, &s.field, &s.child, MATCHED_CUTS)
            .is_some_and(|cb| {
                cb.report.stated_matched_cuts.iter().any(|cs| {
                    cs.cuts > 0
                        && s.cuts <= cs.cuts
                        && cs.path == s.local_path
                        && cs.devices == s.local_devices
                        && cs.why == s.why
                })
            });
        if matched {
            inherited_entries.push(InheritedEntry::StatedMatchedCuts {
                instance: s.instance.clone(),
                child: s.child.clone(),
                statement: s.clone(),
            });
        } else {
            residual.stated_matched_cuts.push(s.clone());
        }
    }

    // Build deterministic per-child summaries from `inherited_entries`.
    let mut summary_map: BTreeMap<String, (HashSet<String>, i64)> = BTreeMap::new();
    for entry in &inherited_entries {
        let slot = summary_map
            .entry(entry.child().to_owned())
            .or_insert_with(|| (HashSet::new(), 0));
        slot.1 += 1;
        match entry {
            InheritedEntry::Finding { instance, .. }
            | InheritedEntry::StatedMatchedCuts { instance, .. } => {
                slot.0.insert(instance.clone());
            }
            InheritedEntry::StatedSingleCuts { cuts, .. } => {
                for (inst, _) in cuts {
                    slot.0.insert(inst.clone());
                }
            }
        }
    }
    let inherited_children: Vec<InheritedChildSummary> = summary_map
        .into_iter()
        .map(|(target, (inst_set, count))| InheritedChildSummary {
            target,
            instances: natural_set(inst_set),
            count,
        })
        .collect();

    InheritanceOutcome {
        residual,
        inherited_children,
        inherited_entries,
        inherited_items,
        worse_than_child,
    }
}

/// Checks whether a `well_bias` finding `f` matches a verified child's own
/// `well_bias` finding under Rules 1–6.
fn match_well_bias(
    f: &SignoffFinding,
    validator: &BaselineValidator<'_>,
) -> Option<(String, String)> {
    if !falls_short(f) || f.parts.len() != 1 {
        return None;
    }
    let pp = &f.parts[0];
    let Some(finding_part::Detail::WellBias(pwb)) = &pp.detail else {
        return None;
    };
    // A body or second ring on a port of `instance` is fed by the parent and
    // never inherited; only strictly internal nets of `instance` match.
    if pwb.port_fed || !pwb.actual_role.is_empty() {
        return None;
    }
    let cb = validator.valid_child(&pp.instance, &pp.field, &pp.child, WELL_BIAS)?;
    let matches_child = cb.report.findings.iter().any(|cf| {
        if cf.hazard != WELL_BIAS
            || !child_finding_falls_short(cf, cb.inputs)
            || cf.item != pp.local_item
            || cf.guideline != f.guideline
            || cf.estimate != f.estimate
            || cf.nets.len() != 1
            || cf.nets[0] != pwb.local_net
            || cf.parts.len() != 1
        {
            return false;
        }
        let Some(finding_part::Detail::WellBias(cwb)) = &cf.parts[0].detail else {
            return false;
        };
        cwb.n_well == pwb.n_well
            && cwb.second_ring == pwb.second_ring
            && cwb.rule == pwb.rule
            && cwb.wanted_role == pwb.wanted_role
            && cwb.actual_role.is_empty()
            && cwb.around == pwb.around
    });
    matches_child.then(|| (pp.instance.clone(), pp.child.clone()))
}

/// Checks whether a whole `tap_contacts` region finding `f` matches a verified
/// child's own finding under Rules 1–6 (exact sorted devices, lifted sorted
/// contact rectangles, exact BigUint ratio comparison, matching figure/inputs).
fn match_tap_contacts<'a>(
    f: &SignoffFinding,
    validator: &BaselineValidator<'a>,
    caches: &mut ChildCaches<'a>,
) -> WholeMatch {
    if !falls_short(f) || f.parts.len() != 1 {
        return WholeMatch::Owned;
    }
    let pp = &f.parts[0];
    let Some(finding_part::Detail::TapContacts(ptp)) = &pp.detail else {
        return WholeMatch::Owned;
    };
    if ptp.devices.is_empty() {
        return WholeMatch::Owned;
    }
    let (Some(parent_tap), Some(parent_chan)) = (
        parse_biguint(&ptp.tap_contact_area_nm2),
        parse_biguint(&ptp.channel_area_nm2),
    ) else {
        return WholeMatch::Owned;
    };
    if parent_chan.is_zero() {
        return WholeMatch::Owned;
    }
    let Some(contacts) = lift_and_sort_rects(&ptp.contacts, "", None) else {
        return WholeMatch::Owned;
    };
    let Some(cb) = validator.valid_child(&pp.instance, &pp.field, &pp.child, TAP_CONTACTS) else {
        return WholeMatch::Owned;
    };
    let idx = caches
        .tap_contacts
        .entry(cb.field)
        .or_insert_with(|| index_child_tap_contacts(cb.report, cb.inputs));
    let key = TapContactsKey {
        item: pp.local_item.clone(),
        devices: lift_and_sort_devices(&ptp.devices, ""),
        contacts,
        limit_bits: f.limit.to_bits(),
        at_least: f.at_least,
        may_equal: f.may_equal,
        guideline: f.guideline,
        estimate: f.estimate.clone(),
    };
    let Some((child_tap, child_chan)) = idx.get(&key).and_then(Option::as_ref) else {
        return WholeMatch::Owned;
    };
    // Exact zero-tolerance ratio comparison for `at_least` (`tap / chan`):
    // no worse iff parent_tap / parent_chan >= child_tap / child_chan.
    if &parent_tap * child_chan >= child_tap * &parent_chan {
        WholeMatch::Inherited {
            instance: pp.instance.clone(),
            child: pp.child.clone(),
        }
    } else {
        let child_pct = biguint_divided(child_tap, child_chan) * 100.0;
        WholeMatch::Worse(WorseThanChild {
            child: pp.child.clone(),
            instance: pp.instance.clone(),
            child_value: format_g(child_pct),
            unit: "%".to_owned(),
        })
    }
}

/// Applies per-part inheritance and splitting to a `contact_coverage` finding.
fn apply_contact_coverage_finding<'a>(
    f: &SignoffFinding,
    validator: &BaselineValidator<'a>,
    caches: &mut ChildCaches<'a>,
    residual_findings: &mut Vec<SignoffFinding>,
    inherited_entries: &mut Vec<InheritedEntry>,
    inherited_items: &mut BTreeMap<(String, String), Vec<String>>,
    worse_than_child: &mut BTreeMap<(String, String), WorseThanChild>,
) {
    if !falls_short(f) || f.parts.is_empty() {
        residual_findings.push(f.clone());
        return;
    }
    let mut all_valid = true;
    for pp in &f.parts {
        if !matches!(
            &pp.detail,
            Some(finding_part::Detail::ContactCoverage(cc)) if contact_coverage_part_valid(cc)
        ) {
            all_valid = false;
            break;
        }
    }
    if !all_valid {
        residual_findings.push(f.clone());
        return;
    }

    let overridden = has_scalar_override(validator.self_inputs, &f.estimate);
    if contact_coverage_parts_may_be_incomplete(f, overridden) {
        residual_findings.push(f.clone());
        return;
    }
    let failing_parts: Vec<&FindingPart> = f
        .parts
        .iter()
        .filter(|pp| {
            let Some(finding_part::Detail::ContactCoverage(cc)) = &pp.detail else {
                unreachable!("validated above");
            };
            contact_coverage_part_fails(cc, f.limit, overridden)
        })
        .collect();
    if failing_parts.is_empty() {
        residual_findings.push(f.clone());
        return;
    }

    enum PartStatus {
        Inherited {
            instance: String,
            child: String,
            part: FindingPart,
            top_bbox: Rect,
        },
        Owned {
            part: FindingPart,
            top_bbox: Option<Rect>,
            worse: Option<WorseThanChild>,
        },
    }

    let mut statuses: Vec<PartStatus> = Vec::with_capacity(failing_parts.len());
    for pp in &failing_parts {
        let Some(finding_part::Detail::ContactCoverage(pcc)) = &pp.detail else {
            unreachable!("validated above");
        };
        let top_bbox = top_bbox_of_rects(&pcc.segments, &pp.instance, pp.transform.as_option());
        let matched = validator
            .valid_child(&pp.instance, &pp.field, &pp.child, CONTACT_COVERAGE)
            .and_then(|cb| {
                let idx = caches
                    .contact_coverage
                    .entry(cb.field)
                    .or_insert_with(|| index_child_contact_coverage(cb.report, cb.inputs));
                let shapes = lift_and_sort_rects(&pcc.shapes, "", None)?;
                let segments = lift_and_sort_rects(&pcc.segments, "", None)?;
                let cuts = lift_and_sort_rects(&pcc.cuts, "", None)?;
                let channels = lift_and_sort_rects(&pcc.channels, "", None)?;
                let (limit_half_nm, limit_squares_bits) = if pcc.by_squares {
                    (0, pcc.limit_squares.to_bits())
                } else {
                    (pcc.limit_half_nm, 0)
                };
                let key = ContactCoverageKey {
                    item: pp.local_item.clone(),
                    layer: pcc.layer.clone(),
                    by_squares: pcc.by_squares,
                    shapes,
                    segments,
                    cuts,
                    channels,
                    limit_half_nm,
                    limit_squares_bits,
                    effective_limit_bits: f.limit.to_bits(),
                    guideline: f.guideline,
                    estimate: f.estimate.clone(),
                };
                idx.get(&key).copied().flatten()
            });

        match (matched, top_bbox) {
            (Some(ContactCoverageVal::Diffusion(child_span)), Some(tb))
                if !pcc.by_squares && pcc.span_half_nm <= child_span =>
            {
                statuses.push(PartStatus::Inherited {
                    instance: pp.instance.clone(),
                    child: pp.child.clone(),
                    part: (*pp).clone(),
                    top_bbox: tb,
                });
            }
            (Some(ContactCoverageVal::Diffusion(child_span)), tb)
                if !pcc.by_squares && pcc.span_half_nm > child_span =>
            {
                statuses.push(PartStatus::Owned {
                    part: (*pp).clone(),
                    top_bbox: tb,
                    worse: Some(WorseThanChild {
                        child: pp.child.clone(),
                        instance: pp.instance.clone(),
                        child_value: format_g(true_divide(child_span, 2000)),
                        unit: "um".to_owned(),
                    }),
                });
            }
            (Some(ContactCoverageVal::Squares(child_sq)), Some(tb))
                if pcc.by_squares && pcc.squares <= child_sq =>
            {
                statuses.push(PartStatus::Inherited {
                    instance: pp.instance.clone(),
                    child: pp.child.clone(),
                    part: (*pp).clone(),
                    top_bbox: tb,
                });
            }
            (Some(ContactCoverageVal::Squares(child_sq)), tb)
                if pcc.by_squares && pcc.squares > child_sq =>
            {
                statuses.push(PartStatus::Owned {
                    part: (*pp).clone(),
                    top_bbox: tb,
                    worse: Some(WorseThanChild {
                        child: pp.child.clone(),
                        instance: pp.instance.clone(),
                        child_value: format_g(child_sq),
                        unit: "squares".to_owned(),
                    }),
                });
            }
            (_, tb) => {
                statuses.push(PartStatus::Owned {
                    part: (*pp).clone(),
                    top_bbox: tb,
                    worse: None,
                });
            }
        }
    }

    let any_inherited = statuses
        .iter()
        .any(|s| matches!(s, PartStatus::Inherited { .. }));
    let any_owned = statuses
        .iter()
        .any(|s| matches!(s, PartStatus::Owned { .. }));

    if !any_owned {
        let mut holder_order: Vec<(String, String)> = Vec::new();
        let mut by_holder: HashMap<(String, String), Vec<(FindingPart, Rect)>> = HashMap::new();
        for status in statuses {
            if let PartStatus::Inherited {
                instance,
                child,
                part,
                top_bbox,
            } = status
            {
                record_inherited_item(inherited_items, CONTACT_COVERAGE, &f.item, &child);
                let key = (instance, child);
                let list = by_holder.entry(key.clone()).or_insert_with(|| {
                    holder_order.push(key);
                    Vec::new()
                });
                list.push((part, top_bbox));
            }
        }
        if holder_order.len() == 1 && failing_parts.len() == f.parts.len() {
            let (instance, child) = holder_order.remove(0);
            inherited_entries.push(InheritedEntry::Finding {
                instance,
                child,
                finding: Box::new(f.clone()),
            });
        } else {
            for key in holder_order {
                let parts = by_holder.remove(&key).unwrap_or_default();
                let (reconstructed, _) = reconstruct_contact_coverage_finding(f, &parts);
                inherited_entries.push(InheritedEntry::Finding {
                    instance: key.0,
                    child: key.1,
                    finding: Box::new(reconstructed),
                });
            }
        }
    } else if !any_inherited {
        residual_findings.push(f.clone());
        if statuses.len() == 1 {
            if let PartStatus::Owned { worse: Some(w), .. } = &statuses[0] {
                worse_than_child.insert((CONTACT_COVERAGE.to_owned(), f.item.clone()), w.clone());
            }
            return;
        }
        type OwnedPart = ((FindingPart, Rect), Option<WorseThanChild>);
        let owned_with_boxes: Option<Vec<OwnedPart>> = statuses
            .into_iter()
            .map(|s| match s {
                PartStatus::Owned {
                    part,
                    top_bbox,
                    worse,
                } => top_bbox.map(|tb| ((part, tb), worse)),
                PartStatus::Inherited { .. } => unreachable!(),
            })
            .collect();
        if let Some(owned) = owned_with_boxes {
            let pairs: Vec<(FindingPart, Rect)> = owned.iter().map(|(pr, _)| pr.clone()).collect();
            let (_, best_idx) = reconstruct_contact_coverage_finding(f, &pairs);
            if let Some(w) = &owned[best_idx].1 {
                worse_than_child.insert((CONTACT_COVERAGE.to_owned(), f.item.clone()), w.clone());
            }
        }
    } else {
        let mut owned_pairs: Vec<(FindingPart, Rect)> = Vec::new();
        let mut owned_worse: Vec<Option<WorseThanChild>> = Vec::new();
        let mut holder_order: Vec<(String, String)> = Vec::new();
        let mut inherited_by_holder: HashMap<(String, String), Vec<(FindingPart, Rect)>> =
            HashMap::new();
        let mut lift_failed = false;

        for status in statuses {
            match status {
                PartStatus::Owned {
                    part,
                    top_bbox: Some(tb),
                    worse,
                } => {
                    owned_pairs.push((part, tb));
                    owned_worse.push(worse);
                }
                PartStatus::Owned { top_bbox: None, .. } => {
                    lift_failed = true;
                    break;
                }
                PartStatus::Inherited {
                    instance,
                    child,
                    part,
                    top_bbox,
                } => {
                    let key = (instance, child);
                    let list = inherited_by_holder.entry(key.clone()).or_insert_with(|| {
                        holder_order.push(key);
                        Vec::new()
                    });
                    list.push((part, top_bbox));
                }
            }
        }

        if lift_failed {
            residual_findings.push(f.clone());
        } else {
            let (reconstructed, best_idx) = reconstruct_contact_coverage_finding(f, &owned_pairs);
            residual_findings.push(reconstructed);
            if let Some(w) = &owned_worse[best_idx] {
                worse_than_child.insert((CONTACT_COVERAGE.to_owned(), f.item.clone()), w.clone());
            }
            for key in holder_order {
                record_inherited_item(inherited_items, CONTACT_COVERAGE, &f.item, &key.1);
                let parts = inherited_by_holder.remove(&key).unwrap_or_default();
                let (inh_finding, _) = reconstruct_contact_coverage_finding(f, &parts);
                inherited_entries.push(InheritedEntry::Finding {
                    instance: key.0,
                    child: key.1,
                    finding: Box::new(inh_finding),
                });
            }
        }
    }
}

/// Checks whether a whole `routing_over_resistors` finding `f` matches a
/// verified child's own finding under Rules 1–6 (all covered strips held by
/// the same direct instance, matching lifted body, parent crossings contained
/// in the child's crossings per Rule 3, and exact BigUint coverage ratio no
/// worse).
fn match_resistor_routing<'a>(
    f: &SignoffFinding,
    validator: &BaselineValidator<'a>,
    caches: &mut ChildCaches<'a>,
) -> WholeMatch {
    if !falls_short(f) || f.parts.is_empty() {
        return WholeMatch::Owned;
    }
    let first = &f.parts[0];
    let (instance, field, child, local_item) = (
        first.instance.as_str(),
        first.field.as_str(),
        first.child.as_str(),
        first.local_item.as_str(),
    );
    if !f.parts.iter().all(|pp| {
        pp.instance == instance
            && pp.field == field
            && pp.child == child
            && pp.local_item == local_item
    }) {
        return WholeMatch::Owned;
    }
    let Some(cb) = validator.valid_child(instance, field, child, ROUTING_OVER_RESISTORS) else {
        return WholeMatch::Owned;
    };
    let idx = caches
        .resistor_routing
        .entry(cb.field)
        .or_insert_with(|| index_child_resistor_routing(cb.report, cb.inputs));

    let mut all_inherited = true;
    let mut worst_worse: Option<(BigUint, BigUint, WorseThanChild)> = None;

    for pp in &f.parts {
        let Some(finding_part::Detail::ResistorRouting(prr)) = &pp.detail else {
            return WholeMatch::Owned;
        };
        let Some(raw_body) = prr.body.as_option() else {
            return WholeMatch::Owned;
        };
        let (Some(parent_cov), Some(parent_body)) = (
            parse_biguint(&prr.covered_area_nm2),
            parse_biguint(&prr.body_area_nm2),
        ) else {
            return WholeMatch::Owned;
        };
        if parent_body.is_zero() {
            return WholeMatch::Owned;
        }
        let Some(crossings) = lift_and_sort_layer_rects(&prr.crossings, "", None) else {
            return WholeMatch::Owned;
        };
        if crossings.is_empty() {
            return WholeMatch::Owned;
        }
        let key = ResistorRoutingKey {
            item: local_item.to_owned(),
            body: sorted_rect_key(raw_body),
            limit_bits: f.limit.to_bits(),
            at_least: f.at_least,
            may_equal: f.may_equal,
            guideline: f.guideline,
            estimate: f.estimate.clone(),
        };
        let Some(baseline) = idx.get(&key).and_then(Option::as_ref) else {
            all_inherited = false;
            continue;
        };
        if !crossings.iter().all(|c| baseline.crossings.contains(c)) {
            all_inherited = false;
            continue;
        }
        // Exact zero-tolerance ratio comparison (`covered / body`):
        // no worse iff parent_cov / parent_body <= child_cov / child_body.
        if &parent_cov * &baseline.body_area_nm2 > &baseline.covered_area_nm2 * &parent_body {
            all_inherited = false;
            let child_pct = biguint_divided(
                &(&baseline.covered_area_nm2 * 100u8),
                &baseline.body_area_nm2,
            );
            let candidate = WorseThanChild {
                child: child.to_owned(),
                instance: instance.to_owned(),
                child_value: format_g(child_pct),
                unit: "%".to_owned(),
            };
            let is_worse = worst_worse
                .as_ref()
                .is_none_or(|(bc, bb, _)| &parent_cov * bb > bc * &parent_body);
            if is_worse {
                worst_worse = Some((parent_cov, parent_body, candidate));
            }
        }
    }

    if all_inherited {
        WholeMatch::Inherited {
            instance: instance.to_owned(),
            child: child.to_owned(),
        }
    } else if let Some((_, _, w)) = worst_worse {
        WholeMatch::Worse(w)
    } else {
        WholeMatch::Owned
    }
}

/// Checks whether a whole `mos_capacitor_area` finding `f` matches a verified
/// child's own finding under Rules 1–6 (parent devices and dummies contained
/// in the child's sets per Rule 3, exact BigUint `total_area_nm2` comparison,
/// and matching effective figure/inputs).
fn match_mos_capacitor_area<'a>(
    f: &SignoffFinding,
    validator: &BaselineValidator<'a>,
    caches: &mut ChildCaches<'a>,
) -> WholeMatch {
    if !falls_short(f) || f.parts.len() != 1 {
        return WholeMatch::Owned;
    }
    let pp = &f.parts[0];
    let Some(finding_part::Detail::MosCapacitor(pmp)) = &pp.detail else {
        return WholeMatch::Owned;
    };
    if pmp.devices.is_empty() && pmp.dummies.is_empty() {
        return WholeMatch::Owned;
    }
    let Some(parent_area) = parse_biguint(&pmp.total_area_nm2) else {
        return WholeMatch::Owned;
    };
    let Some(cb) = validator.valid_child(&pp.instance, &pp.field, &pp.child, MOS_CAPACITOR_AREA)
    else {
        return WholeMatch::Owned;
    };
    let idx = caches
        .mos_capacitor
        .entry(cb.field)
        .or_insert_with(|| index_child_mos_capacitor(cb.report, cb.inputs));
    let key = MosCapacitorKey {
        item: pp.local_item.clone(),
        limit_bits: f.limit.to_bits(),
        at_least: f.at_least,
        may_equal: f.may_equal,
        guideline: f.guideline,
        estimate: f.estimate.clone(),
    };
    let Some(baseline) = idx.get(&key).and_then(Option::as_ref) else {
        return WholeMatch::Owned;
    };
    if !pmp.devices.iter().all(|d| baseline.devices.contains(d))
        || !pmp.dummies.iter().all(|d| baseline.dummies.contains(d))
    {
        return WholeMatch::Owned;
    }
    if parent_area <= baseline.area {
        WholeMatch::Inherited {
            instance: pp.instance.clone(),
            child: pp.child.clone(),
        }
    } else {
        let child_um2 = biguint_divided(&baseline.area, &BigUint::from(1_000_000u64));
        WholeMatch::Worse(WorseThanChild {
            child: pp.child.clone(),
            instance: pp.instance.clone(),
            child_value: format_g(child_um2),
            unit: "um^2".to_owned(),
        })
    }
}

/// Checks whether a whole `speed_critical_fanout` finding `f` matches a
/// verified child's own finding under Rules 1–6 (exact lifted natural-order
/// devices, exact `fanout` and `limit`, matching effective figure/inputs).
fn match_speed_critical_fanout<'a>(
    f: &SignoffFinding,
    validator: &BaselineValidator<'a>,
    caches: &mut ChildCaches<'a>,
) -> WholeMatch {
    if !falls_short(f) || f.parts.len() != 1 {
        return WholeMatch::Owned;
    }
    let pp = &f.parts[0];
    let Some(finding_part::Detail::SpeedCriticalFanout(psf)) = &pp.detail else {
        return WholeMatch::Owned;
    };
    if psf.fanout <= 0 || psf.limit <= 0 || psf.devices.is_empty() {
        return WholeMatch::Owned;
    }
    let Some(cb) = validator.valid_child(&pp.instance, &pp.field, &pp.child, SPEED_CRITICAL_FANOUT)
    else {
        return WholeMatch::Owned;
    };
    let idx = caches
        .speed_critical
        .entry(cb.field)
        .or_insert_with(|| index_child_speed_critical_fanout(cb.report, cb.inputs));
    let key = SpeedCriticalKey {
        item: pp.local_item.clone(),
        raw_limit: psf.limit,
        limit_bits: f.limit.to_bits(),
        at_least: f.at_least,
        may_equal: f.may_equal,
        guideline: f.guideline,
        estimate: f.estimate.clone(),
    };
    let Some((child_devices, child_fanout)) = idx.get(&key).and_then(Option::as_ref) else {
        return WholeMatch::Owned;
    };
    let parent_devices = lift_and_sort_natural_devices(&psf.devices, "");
    let parent_count_ok = i64::try_from(parent_devices.len()).ok() == Some(psf.fanout);
    let child_count_ok = i64::try_from(child_devices.len()).ok() == Some(*child_fanout);
    if parent_devices == *child_devices
        && parent_count_ok
        && child_count_ok
        && psf.fanout <= *child_fanout
    {
        return WholeMatch::Inherited {
            instance: pp.instance.clone(),
            child: pp.child.clone(),
        };
    }
    let parent_set: HashSet<&str> = parent_devices.iter().map(String::as_str).collect();
    if child_devices
        .iter()
        .all(|d| parent_set.contains(d.as_str()))
        && psf.fanout > *child_fanout
    {
        return WholeMatch::Worse(WorseThanChild {
            child: pp.child.clone(),
            instance: pp.instance.clone(),
            child_value: child_fanout.to_string(),
            unit: "devices".to_owned(),
        });
    }
    WholeMatch::Owned
}
