// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared sign-off inheritance comparison for the sign-off judge, the sign-off
//! table, and the sign-off view (`docs/proposals/inherited_shortfalls.md`).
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
use python_format::{format_g, true_divide};
use report_rust_proto::ledare::{
    CellTransform, FindingPart, SignoffFinding, SignoffReport, StatedCutPart, StatedMatchedCuts,
    StatedSingleCuts, finding_part,
};

use crate::falls_short;

const REDUNDANT_CUTS: &str = "redundant_cuts";
const WELL_BIAS: &str = "well_bias";
const MATCHED_CUTS: &str = "matched_cuts";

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

/// Detail for a `matched_cuts` finding whose worst remaining part is worse than
/// the child's own report at the same cut, used to quote the child's own figure
/// beside the parent's in failure messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorseThanChild {
    /// Child Bazel target label.
    pub child: String,
    /// Direct instance holding the worsened cut.
    pub instance: String,
    /// Measured enclosure in the child's own report (nm).
    pub child_enclosure_nm: i64,
    /// Measured enclosure in the parent's report (nm).
    pub parent_enclosure_nm: i64,
}

impl WorseThanChild {
    /// Human-readable suffix appended to `Unlisted` / `Beyond` failure wording.
    pub fn words(&self) -> String {
        let child_um = format_g(true_divide(self.child_enclosure_nm.max(0), 1000));
        format!(
            " (worse than `{}`'s own sign-off, which measures {child_um} um)",
            self.child
        )
    }
}

/// One inherited finding or statement extracted from a parent's report,
/// mapping 1-to-1 to an inherited `Item` in the sign-off table and view.
#[derive(Clone, Debug, PartialEq)]
pub enum InheritedEntry {
    /// An inherited `well_bias` or `matched_cuts` finding.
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
    /// part worsened a child's matched cut.
    pub worse_than_child: BTreeMap<(String, String), WorseThanChild>,
}

/// Exact canonical rectangle key `(x0, y0, x1, y1)` in nm.
type RectKey = (i64, i64, i64, i64);

fn rect_key(r: &Rect) -> RectKey {
    (r.x0, r.y0, r.x1, r.y1)
}

fn middle(a: i64, b: i64) -> i64 {
    (i128::from(a) + i128::from(b)).div_euclid(2) as i64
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

/// Evaluates whether a child's raw finding still falls short under the child's
/// own `EffectiveInputs` (Rule 4: a raw finding declined or made passing by the
/// child's own effective inputs gives no baseline).
fn child_finding_falls_short(cf: &SignoffFinding, child_inputs: &EffectiveInputs) -> bool {
    if !cf.estimate.is_empty() {
        if child_inputs.declined.iter().any(|d| d == &cf.estimate) {
            return false;
        }
        if let Some(ovr) = child_inputs
            .overridden
            .iter()
            .find(|o| o.estimate == cf.estimate)
            && let Some(scalar) = ovr.figures.iter().find(|fig| fig.name.is_empty())
        {
            let figure = scalar.value;
            let ratio = if cf.at_least {
                if cf.value != 0.0 {
                    figure / cf.value
                } else {
                    f64::INFINITY
                }
            } else if figure != 0.0 {
                cf.value / figure
            } else {
                return false;
            };
            let mut adjusted = cf.clone();
            adjusted.limit = figure;
            adjusted.ratio = ratio;
            return falls_short(&adjusted);
        }
    }
    falls_short(cf)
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
            let lifted_sized_device =
                if cp.instance.is_empty() || !cp.sized || cp.sized_device.is_empty() {
                    cp.sized_device.clone()
                } else if cp.sized_device.contains(':') {
                    format!("{}/{}", cp.instance, cp.sized_device)
                } else {
                    format!("{}:{}", cp.instance, cp.sized_device)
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

/// Applies the shared Step 2 inheritance comparison to `report` for
/// `redundant_cuts`, `well_bias`, and `matched_cuts`.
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
    // 2. `well_bias` and `matched_cuts` findings (`report.findings`).
    // ------------------------------------------------------------------
    let mut matched_cut_cache: HashMap<&str, HashMap<MatchedCutKey, Option<i64>>> = HashMap::new();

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
                            let idx = matched_cut_cache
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
                                    child_enclosure_nm: child_enc,
                                    parent_enclosure_nm: pmc.enclosure_nm,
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
            _ => {
                // Other checks (including unstated `redundant_cuts` findings)
                // are not inherited in Step 2.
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
