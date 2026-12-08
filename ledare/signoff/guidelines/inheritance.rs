// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared package-deck guideline and G13 inheritance comparison for the
//! sign-off judge, the sign-off table, and the sign-off view
//! (`docs/proposals/done/inherited_shortfalls.md`, Step 5).
//!
//! A package-deck guideline marker (of any non-`package.judged` guideline ID,
//! including unexplained `DFM.2` and `BLOCK`-drawn `DMF.5`) or an unexplained
//! `G13LineFinding` belongs to a verified direct child, and is excluded from
//! the parent's owned findings and `guideline_decline` pins, only when all six
//! inheritance rules hold:
//!
//! 1. **The holder**: a single verified direct (level-1) placement holds the
//!    marker (unambiguously matching under exact `T⁻¹` for flat markers, or
//!    placing the unique cell for deep `variant == ""` markers; deep-mode
//!    `variant != ""` markers always fail closed).
//! 2. **The exact child (+ pruned fill)**: `(instance, field, target)` is in
//!    `SignoffReport.tested_children`, matches a unique direct child baseline
//!    on the same PDK, and matches a unique direct placement `(instance, cell,
//!    transform)` in `DrcReport.placements`. Because `drc_actions` runs
//!    KLayout guideline decks on the filled GDS, any placement with
//!    `SignoffReport.removed_fill` gets no baseline for package-deck
//!    guidelines, while `G13` (which reads drawn `cells.binpb` only, no fill)
//!    keeps its baseline.
//! 3. **The same finding**: exact canonical KLayout `Place.value` geometry
//!    (`box`, `polygon`, `edge`, `edge-pair`) in exact integer femtometres
//!    after `T⁻¹`, matched 1-to-1 against the child's standalone `DrcReport`
//!    markers in the child's own frame (`variant == ""`), or exact
//!    `G13LineFinding` key match against an unexplained child `G13LineFinding`.
//!    For `DFM.2` (`package.relaxed_widths`), the child's matched marker must
//!    also be unexplained by `stated_width_why`; for `DMF.5`
//!    (`package.end_pads`), the child's matched marker must also have
//!    `source == BLOCK` and empty `stated_pad_why`, and no parent-scope
//!    `end_pad_landings` entry may land on that cut.
//! 4. **The same figure**: same PDK guideline deck output (`child.pdk ==
//!    parent.pdk`, exact `(guideline, output_name)`).
//! 5. **No worse, without tolerance**: exact integer geometry and G13 width
//!    equality (no rounding tolerance).
//! 6. **A valid baseline**: the child did not opt out of `drc` (`unchecked`),
//!    its standalone `DrcReport` matches the PDK, passes `grouped_at`, and ran
//!    the guideline deck (`!guidelines.is_empty()`).
//!
//! Full-evidence invariants (`matched_cut_guidelines` deck reconciliation,
//! `DMF.5` `UNKNOWN` landing provenance, `DMF.5` `GENERATED` landings with no
//! recorded blocker, and `unflagged_ends`) are never inherited.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::Rect;
use drc_proto::drc::Place;
use drc_report_rust_proto::ledare::{DirectPlacement, DrcReport};
use exceptions_rust_proto::ledare::EffectiveInputs;
use placement_transform_rust_proto::ledare::PlacementTransform;
use report_rust_proto::ledare::{G13LineFinding, SignoffReport};

use crate::{
    BLOCK, Finding, G13_EXPLAINED, Package, at_cut, corners, finding, grouped_at, pad_cut,
    pad_metal, stated_pad_why, stated_width_why,
};

#[cfg(test)]
#[path = "inheritance_tests.rs"]
mod tests;

/// Exact fixed-point scale for KLayout µm marker strings: 1 µm = 10^9 fm,
/// 1 nm = 10^6 fm. Fits comfortably in `i128` for all 64-bit nm layouts while
/// preserving up to 9 decimal places of µm with zero floating-point drift.
const UM_TO_FM: i128 = 1_000_000_000;
const NM_TO_FM: i128 = 1_000_000;
const FM_DECIMALS: i32 = 9;

/// Exact 2D point in femtometres `(x_fm, y_fm)`.
type Pt = (i128, i128);

/// Canonicalized exact KLayout geometric primitive (`Place.value`) in integer
/// femtometres, invariant under polygon cyclic shifts / winding reversals,
/// box corner ordering, edge endpoint ordering, and symmetric `edge-pair`
/// edge ordering.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CanonicalGeom {
    Box(i128, i128, i128, i128),
    Polygon {
        outer: Vec<Pt>,
        holes: Vec<Vec<Pt>>,
    },
    Edge(Pt, Pt),
    EdgePair {
        symmetric: bool,
        edges: [(Pt, Pt); 2],
    },
}

/// A loaded direct laid-out child's baseline for package-deck guideline and
/// G13 inheritance on one PDK.
#[derive(Clone, Debug, PartialEq)]
pub struct GuidelineChildBaseline<'a> {
    /// Declared child field name (matches `TestedChild.field`).
    pub field: &'a str,
    /// Child target label (matches `TestedChild.target`).
    pub target: &'a str,
    /// Child's reason-free `EffectiveInputs` on this PDK.
    pub inputs: &'a EffectiveInputs,
    /// Child's standalone `DrcReport` on this PDK, if available.
    pub drc: Option<&'a DrcReport>,
    /// Child's standalone `SignoffReport` on this PDK, if available.
    pub signoff: Option<&'a SignoffReport>,
}

/// Inputs to the shared package-deck guideline and G13 inheritance engine.
#[derive(Clone, Debug, Default)]
pub struct GuidelineInheritanceInputs<'a> {
    /// Parent's own reason-free `EffectiveInputs` on this PDK.
    /// When `None`, inheritance is disabled (fail closed).
    pub self_inputs: Option<&'a EffectiveInputs>,
    /// Loaded direct laid-out children's baselines.
    pub children: Vec<GuidelineChildBaseline<'a>>,
}

/// Per-child target summary of inherited findings on a guideline or G13 line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InheritedChildSummary {
    /// Child Bazel target label (e.g. `//blocks/cdac:cdac`).
    pub target: String,
    /// Direct (level-1) instance names of this child contributing inherited
    /// findings, sorted in canonical natural order, each once.
    pub instances: Vec<String>,
    /// Number of inherited findings attributed to `target`.
    pub count: i64,
}

/// Provenance for one inherited package-deck guideline marker.
#[derive(Clone, Debug, PartialEq)]
pub struct InheritedMarker {
    /// Direct (level-1) instance name owning this inherited marker.
    pub instance: String,
    /// Verified direct child Bazel target label.
    pub child: String,
    /// Placement transform of `instance` in the parent top cell.
    pub transform: PlacementTransform,
}

/// Provenance for one inherited unexplained `G13LineFinding`.
#[derive(Clone, Debug, PartialEq)]
pub struct InheritedG13 {
    /// Verified direct child Bazel target label.
    pub child: String,
    /// Direct (level-1) instances placing that child, in canonical natural
    /// order.
    pub instances: Vec<String>,
    /// Per-instance top-cell transformed bounding box (present when
    /// `g13.cell == placement.cell` and transforming `g13.line` succeeds).
    pub top_boxes: Vec<(String, Option<Rect>)>,
}

/// Shared inheritance classification produced once and consumed identically by
/// the sign-off judge, the sign-off table, and the sign-off view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuidelineInheritanceOutcome {
    /// Map `(output_idx, violation_idx)` in `parent_drc.guidelines` ->
    /// inherited provenance.
    pub inherited_markers: HashMap<(usize, usize), InheritedMarker>,
    /// Per-guideline ID summaries (`guideline_id -> Vec<InheritedChildSummary>`)
    /// sorted by `target`.
    pub inherited_by_guideline: BTreeMap<String, Vec<InheritedChildSummary>>,
    /// Map `g13_line_idx` in `parent_signoff.g13_lines` -> inherited G13
    /// provenance.
    pub inherited_g13: HashMap<usize, InheritedG13>,
    /// Per-child summaries of inherited G13 findings across all G13 kinds,
    /// sorted by `target`.
    pub inherited_g13_children: Vec<InheritedChildSummary>,
    /// Combined per-child summaries across all inherited package-deck
    /// guideline findings and G13 findings, sorted by `target` (for judge
    /// `"drc: takes ..."` stdout).
    pub all_inherited_children: Vec<InheritedChildSummary>,
}

/// Canonical natural sort key matching `table::words::natural` /
/// `answers_reading::inheritance::natural_key`.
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

/// Distinct `items` in canonical natural order, breaking ties by code-point
/// order (matching `answers_reading::natural_set` and
/// `signoff_table::words::natural_set`).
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

/// Returns whether `parent_signoff.removed_fill` records pruned fill for
/// direct placement `instance` (matching exact path `instance`, any descendant
/// `"{instance}/..."`, or any array member `"{instance}[...]"`).
pub(crate) fn has_pruned_fill(parent_signoff: &SignoffReport, instance: &str) -> bool {
    if instance.is_empty() {
        return false;
    }
    parent_signoff.removed_fill.iter().any(|rf| {
        rf.path == instance
            || rf
                .path
                .strip_prefix(instance)
                .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('['))
    })
}

/// Returns whether a drawing `scope` lies inside direct placement `instance`
/// (exact match or descendant `"{instance}/..."`).
fn scope_in_instance(scope: &str, instance: &str) -> bool {
    scope == instance
        || scope
            .strip_prefix(instance)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Returns whether `finding` is an unexplained `G13LineFinding` (requiring a
/// `G13` decline unless inherited).
pub fn is_unexplained_g13(finding: &G13LineFinding) -> bool {
    finding.why.is_empty() || !G13_EXPLAINED.contains(&finding.statement.as_str())
}

/// Parses an ASCII decimal number string in µm into exact integer femtometres
/// (`1 um = 10^9 fm`), failing closed (`None`) on invalid syntax, exponent
/// overflow, precision finer than 1 fm, or `i128` overflow.
pub fn parse_um_to_fm(raw: &str) -> Option<i128> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (false, r)
    } else {
        (false, s)
    };
    if rest.is_empty() {
        return None;
    }
    let (mantissa, exp): (&str, i32) = match rest.find(['e', 'E']) {
        Some(pos) => {
            let m = &rest[..pos];
            let e_str = &rest[pos + 1..];
            if e_str.is_empty() {
                return None;
            }
            let (e_neg, e_digits) = if let Some(r) = e_str.strip_prefix('-') {
                (true, r)
            } else if let Some(r) = e_str.strip_prefix('+') {
                (false, r)
            } else {
                (false, e_str)
            };
            if e_digits.is_empty() || !e_digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let e_abs = e_digits.parse::<i32>().ok()?;
            let e_val = if e_neg { e_abs.checked_neg()? } else { e_abs };
            if !(-30..=30).contains(&e_val) {
                return None;
            }
            (m, e_val)
        }
        None => (rest, 0),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => {
            if f.contains('.') {
                return None;
            }
            (i, f)
        }
        None => (mantissa, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let frac_trimmed = frac_part.trim_end_matches('0');
    let frac_len = i32::try_from(frac_trimmed.len()).ok()?;
    let int_trimmed = int_part.trim_start_matches('0');

    // Check if value is zero.
    if int_trimmed.is_empty() && frac_trimmed.is_empty() {
        return Some(0);
    }

    let mut digits = String::with_capacity(int_trimmed.len() + frac_trimmed.len());
    digits.push_str(int_trimmed);
    digits.push_str(frac_trimmed);
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }

    // Trailing zeros in the combined digits can absorb negative scale (e.g.
    // "100e-11" = 1e-9 um = 1 fm).
    let trailing_zeros = i32::try_from(digits.len() - digits.trim_end_matches('0').len()).ok()?;
    let sig_digits = digits.trim_end_matches('0');
    let scale = exp
        .checked_add(FM_DECIMALS)?
        .checked_sub(frac_len)?
        .checked_add(trailing_zeros)?;
    if scale < 0 {
        return None;
    }

    let mut value: i128 = 0;
    for b in sig_digits.bytes() {
        value = value.checked_mul(10)?.checked_add(i128::from(b - b'0'))?;
    }
    let scale_u32 = u32::try_from(scale).ok()?;
    let pow10 = 10_i128.checked_pow(scale_u32)?;
    let scaled = value.checked_mul(pow10)?;
    if neg {
        scaled.checked_neg()
    } else {
        Some(scaled)
    }
}

/// Applies the inverse of `t` (`T⁻¹`) to an exact point `(x_fm, y_fm)` in
/// femtometres. Fails closed (`None`) on invalid rotation or `i128` overflow.
pub fn inv_transform_pt(pt: Pt, t: &PlacementTransform) -> Option<Pt> {
    let rot = t.rotation.rem_euclid(360);
    let tx = i128::from(t.x).checked_mul(NM_TO_FM)?;
    let ty = i128::from(t.y).checked_mul(NM_TO_FM)?;
    let dx = pt.0.checked_sub(tx)?;
    let dy = pt.1.checked_sub(ty)?;
    let (rx, mut ry) = match rot {
        0 => (dx, dy),
        90 => (dy, dx.checked_neg()?),
        180 => (dx.checked_neg()?, dy.checked_neg()?),
        270 => (dy.checked_neg()?, dx),
        _ => return None,
    };
    if t.mirror {
        ry = ry.checked_neg()?;
    }
    Some((rx, ry))
}

/// Applies the forward transform `t` to a `Rect` in integer nm (mirror y first
/// if `t.mirror`, then CCW rotation by `t.rotation` in `{0, 90, 180, 270}`,
/// then translate by `(t.x, t.y)`), failing closed (`None`) on invalid
/// rotation or `i64` overflow.
pub fn apply_placement_transform_rect(t: &PlacementTransform, r: &Rect) -> Option<Rect> {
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
        let tx = i64::try_from(rx.checked_add(i128::from(t.x))?).ok()?;
        let ty = i64::try_from(ry.checked_add(i128::from(t.y))?).ok()?;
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

/// Parses `"x,y"` into an exact femtometre point and applies `inv` if `Some`.
fn parse_pt(raw: &str, inv: Option<&PlacementTransform>) -> Option<Pt> {
    let (xs, ys) = raw.split_once(',')?;
    if ys.contains(',') {
        return None;
    }
    let pt = (parse_um_to_fm(xs)?, parse_um_to_fm(ys)?);
    match inv {
        Some(t) => inv_transform_pt(pt, t),
        None => Some(pt),
    }
}

/// Parses `"(p0;p1)"` into exactly two points.
fn parse_two_pts(raw: &str, inv: Option<&PlacementTransform>) -> Option<(Pt, Pt)> {
    let inner = raw.trim().strip_prefix('(')?.strip_suffix(')')?;
    let (a, b) = inner.split_once(';')?;
    if b.contains(';') {
        return None;
    }
    Some((parse_pt(a, inv)?, parse_pt(b, inv)?))
}

/// Canonicalizes a closed polygon ring under cyclic shifts and winding
/// reversal, stripping an optional repeated closing vertex. Requires at least
/// 3 vertices.
fn canonicalize_ring(mut pts: Vec<Pt>) -> Option<Vec<Pt>> {
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    if pts.len() < 3 {
        return None;
    }
    let min_pt = *pts.iter().min()?;
    let n = pts.len();
    let mut best: Option<Vec<Pt>> = None;
    for dir in [false, true] {
        let seq: Vec<Pt> = if dir {
            pts.iter().copied().rev().collect()
        } else {
            pts.clone()
        };
        for start in 0..n {
            if seq[start] != min_pt {
                continue;
            }
            let mut candidate = Vec::with_capacity(n);
            candidate.extend_from_slice(&seq[start..]);
            candidate.extend_from_slice(&seq[..start]);
            if best.as_ref().is_none_or(|cur| candidate < *cur) {
                best = Some(candidate);
            }
        }
    }
    best
}

/// Parses and canonicalizes a KLayout `Place.value` geometric string
/// (`box: ...`, `polygon: ...`, `edge: ...`, `edge-pair: ...`), applying
/// `T⁻¹` when `inv` is `Some`. Fails closed (`None`) on any unrecognized,
/// empty, malformed, or overflowing value.
pub fn parse_and_canonicalize(
    value: &str,
    inv: Option<&PlacementTransform>,
) -> Option<CanonicalGeom> {
    let trimmed = value.trim();
    if let Some(body) = trimmed.strip_prefix("box:") {
        let (p0, p1) = parse_two_pts(body, inv)?;
        return Some(CanonicalGeom::Box(
            p0.0.min(p1.0),
            p0.1.min(p1.1),
            p0.0.max(p1.0),
            p0.1.max(p1.1),
        ));
    }
    if let Some(body) = trimmed.strip_prefix("polygon:") {
        let inner = body.trim().strip_prefix('(')?.strip_suffix(')')?;
        if inner.is_empty() {
            return None;
        }
        let mut rings = inner.split('/');
        let outer_raw = rings.next()?;
        let parse_ring = |ring_str: &str| -> Option<Vec<Pt>> {
            let mut pts = Vec::new();
            for part in ring_str.split(';') {
                pts.push(parse_pt(part, inv)?);
            }
            canonicalize_ring(pts)
        };
        let outer = parse_ring(outer_raw)?;
        let mut holes = Vec::new();
        for hole_raw in rings {
            holes.push(parse_ring(hole_raw)?);
        }
        holes.sort();
        return Some(CanonicalGeom::Polygon { outer, holes });
    }
    if let Some(body) = trimmed.strip_prefix("edge:") {
        let (p0, p1) = parse_two_pts(body, inv)?;
        let (a, b) = if p0 <= p1 { (p0, p1) } else { (p1, p0) };
        return Some(CanonicalGeom::Edge(a, b));
    }
    if let Some(body) = trimmed.strip_prefix("edge-pair:") {
        let body = body.trim();
        let has_pipe = body.contains('|');
        let has_slash = body.contains('/');
        if has_pipe == has_slash {
            return None;
        }
        let (symmetric, e1_raw, e2_raw) = if has_pipe {
            let (a, b) = body.split_once('|')?;
            if b.contains('|') {
                return None;
            }
            (true, a, b)
        } else {
            let (a, b) = body.split_once('/')?;
            if b.contains('/') {
                return None;
            }
            (false, a, b)
        };
        let canon_edge = |raw: &str| -> Option<(Pt, Pt)> {
            let (p0, p1) = parse_two_pts(raw, inv)?;
            Some(if p0 <= p1 { (p0, p1) } else { (p1, p0) })
        };
        let e1 = canon_edge(e1_raw)?;
        let e2 = canon_edge(e2_raw)?;
        let edges = if symmetric && e2 < e1 {
            [e2, e1]
        } else {
            [e1, e2]
        };
        return Some(CanonicalGeom::EdgePair { symmetric, edges });
    }
    let _ = UM_TO_FM;
    None
}

/// Canonical geometry multiset of a violation's `places` under `inv`.
/// Fails closed (`None`) if `places` is empty or any `place.value` fails to
/// parse or transform.
fn canonical_violation_geoms(
    places: &[Place],
    inv: Option<&PlacementTransform>,
) -> Option<Vec<CanonicalGeom>> {
    if places.is_empty() {
        return None;
    }
    let mut geoms = Vec::with_capacity(places.len());
    for place in places {
        geoms.push(parse_and_canonicalize(&place.value, inv)?);
    }
    geoms.sort();
    Some(geoms)
}

/// Exact matching key for one package-deck marker in a child's standalone
/// top-cell frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MarkerKey {
    guideline: String,
    output: String,
    geoms: Vec<CanonicalGeom>,
}

/// Exact matching key for one unexplained `G13LineFinding`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct G13Key {
    cell: String,
    net: String,
    layer: String,
    line: (i64, i64, i64, i64),
    target_width_nm: i64,
    drawn_width_nm: i64,
    kind: String,
    scope: String,
}

fn g13_key(line: &G13LineFinding) -> G13Key {
    G13Key {
        cell: line.cell.clone(),
        net: line.net.clone(),
        layer: line.layer.clone(),
        line: corners(line.line.as_option()),
        target_width_nm: line.target_width_nm,
        drawn_width_nm: line.drawn_width_nm,
        kind: line.kind.clone(),
        scope: line.scope.clone(),
    }
}

/// One verified direct placement eligible for package-deck guideline
/// inheritance.
struct EligiblePlacement<'a> {
    instance: &'a str,
    target: &'a str,
    cell: &'a str,
    transform: &'a PlacementTransform,
    /// Original multiset of eligible markers in the child's standalone
    /// `DrcReport` (used for ambiguity checks across placements).
    child_markers: &'a HashMap<MarkerKey, usize>,
    /// Remaining unconsumed count per marker key for 1-to-1 consumption.
    remaining: HashMap<MarkerKey, usize>,
}

/// Returns whether any `EndPadLanding` in `parent_signoff` lands on the cut of
/// `finding` (in `parent_cell` frame, at `cut_rect` when lifted for deep mode)
/// with a `scope` outside `instance`.
fn has_foreign_end_pad_landing(
    finding: &Finding<'_>,
    parent_signoff: &SignoffReport,
    parent_cell: &str,
    instance: &str,
    deep_transform: Option<&PlacementTransform>,
) -> bool {
    let (layer, metal) = (pad_cut(finding), pad_metal(finding));
    parent_signoff.end_pad_landings.iter().any(|landing| {
        if landing.cell != parent_cell || landing.metal != metal {
            return false;
        }
        let Some(cut) = landing.cut.as_option() else {
            return false;
        };
        if cut.layer != layer {
            return false;
        }
        if scope_in_instance(&landing.scope, instance) {
            return false;
        }
        match deep_transform {
            None => at_cut(finding, &landing.cell, cut.rect.as_option()),
            Some(t) => {
                let Some(lrect) = cut.rect.as_option() else {
                    return false;
                };
                let near = |a: i64, b: i64| (i128::from(a) - i128::from(b)).abs() <= 1;
                finding.violation.places.iter().any(|place| {
                    let Some(b) = place.bounds_nm.as_option() else {
                        return false;
                    };
                    let child_rect = Rect {
                        x0: b.x0,
                        y0: b.y0,
                        x1: b.x1,
                        y1: b.y1,
                        ..Default::default()
                    };
                    let Some(lifted) = apply_placement_transform_rect(t, &child_rect) else {
                        return false;
                    };
                    near(lifted.x0, lrect.x0)
                        && near(lifted.y0, lrect.y0)
                        && near(lifted.x1, lrect.x1)
                        && near(lifted.y1, lrect.y1)
                })
            }
        }
    })
}

/// Summarizes `(target, instance_list)` pairs into sorted
/// `Vec<InheritedChildSummary>`.
fn summarize_children(
    entries: impl IntoIterator<Item = (String, Vec<String>)>,
) -> Vec<InheritedChildSummary> {
    let mut by_target: BTreeMap<String, (Vec<String>, i64)> = BTreeMap::new();
    for (target, instances) in entries {
        let slot = by_target.entry(target).or_insert_with(|| (Vec::new(), 0));
        slot.0.extend(instances);
        slot.1 += 1;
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

/// Evaluates the shared package-deck guideline inheritance rules on
/// `parent_drc` and `parent_signoff`, plus G13 inheritance on
/// `parent_signoff`.
pub fn inherit_guidelines(
    parent_drc: &DrcReport,
    parent_signoff: Option<&SignoffReport>,
    package: Package<'_>,
    inputs: &GuidelineInheritanceInputs<'_>,
) -> GuidelineInheritanceOutcome {
    let mut outcome = GuidelineInheritanceOutcome::default();
    let (Some(_self_inputs), Some(parent_so)) = (inputs.self_inputs, parent_signoff) else {
        return outcome;
    };
    if inputs.children.is_empty() || parent_so.pdk != parent_drc.pdk {
        return outcome;
    }

    // Index child baselines by unique declared field (fail closed on duplicate).
    let mut by_field: HashMap<&str, Option<&GuidelineChildBaseline<'_>>> = HashMap::new();
    for cb in &inputs.children {
        if cb.field.is_empty() || cb.target.is_empty() {
            continue;
        }
        by_field
            .entry(cb.field)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(cb));
    }

    // Index direct placements on `parent_drc` by unique instance name.
    let mut dp_by_instance: HashMap<&str, Option<&DirectPlacement>> = HashMap::new();
    let mut dp_count_by_cell: HashMap<&str, usize> = HashMap::new();
    for dp in &parent_drc.placements {
        if !dp.cell.is_empty() {
            *dp_count_by_cell.entry(dp.cell.as_str()).or_default() += 1;
        }
        if dp.instance.is_empty() {
            continue;
        }
        dp_by_instance
            .entry(dp.instance.as_str())
            .and_modify(|slot| *slot = None)
            .or_insert(Some(dp));
    }

    // Build child marker multisets once per unique verified child field.
    let mut child_marker_index: HashMap<&str, HashMap<MarkerKey, usize>> = HashMap::new();
    let mut eligible_placements: Vec<EligiblePlacement<'_>> = Vec::new();
    let mut eligible_meta: Vec<(&str, &str, &str, &PlacementTransform, &str)> = Vec::new();

    for tc in &parent_so.tested_children {
        if tc.instance.is_empty() || tc.field.is_empty() || tc.target.is_empty() {
            continue;
        }
        let Some(Some(cb)) = by_field.get(tc.field.as_str()) else {
            continue;
        };
        if cb.target != tc.target {
            continue;
        }
        // Rule 6: child did not opt out of `drc`.
        if cb.inputs.unchecked.iter().any(|u| u == "drc") {
            continue;
        }
        // Rule 2 (pruned fill): KLayout guideline decks read the filled GDS,
        // so any placement with pruned fill gets no package-deck baseline.
        if has_pruned_fill(parent_so, &tc.instance) {
            continue;
        }
        let Some(Some(dp)) = dp_by_instance.get(tc.instance.as_str()) else {
            continue;
        };
        let Some(transform) = dp.transform.as_option() else {
            continue;
        };
        if dp.cell.is_empty() {
            continue;
        }
        let Some(child_drc) = cb.drc else {
            continue;
        };
        // Rule 6: child DRC report matches PDK, matches placed cell, ran the
        // guideline deck, and passes `grouped_at` integrity.
        if child_drc.pdk != parent_drc.pdk
            || child_drc.cell.is_empty()
            || child_drc.cell != dp.cell
            || child_drc.guidelines.is_empty()
        {
            continue;
        }
        if !child_marker_index.contains_key(cb.field) {
            let Ok(child_groups) = grouped_at(child_drc) else {
                continue;
            };
            let child_so = cb.signoff.filter(|so| so.pdk == parent_drc.pdk);
            let mut markers: HashMap<MarkerKey, usize> = HashMap::new();
            for (gid, ats) in child_groups {
                if package.judged.contains(&gid) {
                    continue;
                }
                let is_relaxed = package.relaxed_widths.contains(&gid);
                let is_end_pads = package.end_pads.contains(&gid);
                // DFM.2 and DMF.5 require child SignoffReport to verify that
                // the child's marker was also unexplained (`stated_width_why`
                // / `stated_pad_why` empty and `source == BLOCK` for DMF.5).
                if (is_relaxed || is_end_pads) && child_so.is_none() {
                    continue;
                }
                for at in ats {
                    let f = finding(child_drc, at);
                    // Child standalone baseline markers must be in the child's
                    // own top-cell frame with no variant.
                    if f.violation
                        .places
                        .iter()
                        .any(|p| p.cell != child_drc.cell || !p.variant.is_empty())
                    {
                        continue;
                    }
                    if is_relaxed && !stated_width_why(&f, child_so).is_empty() {
                        continue;
                    }
                    if is_end_pads
                        && (f.source != BLOCK || !stated_pad_why(&f, child_so).is_empty())
                    {
                        continue;
                    }
                    let Some(geoms) = canonical_violation_geoms(&f.violation.places, None) else {
                        continue;
                    };
                    let key = MarkerKey {
                        guideline: gid.to_owned(),
                        output: f.output.to_owned(),
                        geoms,
                    };
                    *markers.entry(key).or_default() += 1;
                }
            }
            child_marker_index.insert(cb.field, markers);
        }
        if child_marker_index.contains_key(cb.field) {
            eligible_meta.push((
                tc.instance.as_str(),
                tc.target.as_str(),
                dp.cell.as_str(),
                transform,
                cb.field,
            ));
        }
    }

    for (instance, target, cell, transform, field) in eligible_meta {
        let child_markers = &child_marker_index[field];
        eligible_placements.push(EligiblePlacement {
            instance,
            target,
            cell,
            transform,
            child_markers,
            remaining: child_markers.clone(),
        });
    }

    // Match parent package-deck guideline markers against eligible placements.
    if !eligible_placements.is_empty()
        && let Ok(parent_groups) = grouped_at(parent_drc)
    {
        for (gid, ats) in parent_groups {
            if package.judged.contains(&gid) {
                continue;
            }
            let is_relaxed = package.relaxed_widths.contains(&gid);
            let is_end_pads = package.end_pads.contains(&gid);
            let mut inherited_entries_for_gid: Vec<(String, Vec<String>)> = Vec::new();

            for at in ats {
                let f = finding(parent_drc, at);
                if is_relaxed && !stated_width_why(&f, Some(parent_so)).is_empty() {
                    continue;
                }
                if is_end_pads
                    && (f.source != BLOCK || !stated_pad_why(&f, Some(parent_so)).is_empty())
                {
                    continue;
                }
                if f.violation.places.is_empty() {
                    continue;
                }
                // Fail closed on any deep-mode variant marker (`variant != ""`).
                if f.violation.places.iter().any(|p| !p.variant.is_empty()) {
                    continue;
                }
                let first_cell = f.violation.places[0].cell.as_str();
                if first_cell.is_empty() || f.violation.places.iter().any(|p| p.cell != first_cell)
                {
                    continue;
                }

                if first_cell == parent_drc.cell {
                    // Flat marker: test exact `T⁻¹` against every eligible
                    // verified direct placement.
                    let mut matches: Vec<(usize, MarkerKey)> = Vec::new();
                    for (p_idx, p) in eligible_placements.iter().enumerate() {
                        if is_end_pads
                            && has_foreign_end_pad_landing(
                                &f,
                                parent_so,
                                &parent_drc.cell,
                                p.instance,
                                None,
                            )
                        {
                            continue;
                        }
                        let Some(geoms) =
                            canonical_violation_geoms(&f.violation.places, Some(p.transform))
                        else {
                            continue;
                        };
                        let key = MarkerKey {
                            guideline: gid.to_owned(),
                            output: f.output.to_owned(),
                            geoms,
                        };
                        if p.child_markers.get(&key).copied().unwrap_or(0) > 0 {
                            matches.push((p_idx, key));
                        }
                    }
                    // Ambiguity guard: must match exactly one direct placement.
                    if matches.len() != 1 {
                        continue;
                    }
                    let (p_idx, key) = matches.into_iter().next().unwrap();
                    // 1-to-1 multiset consumption per `(instance, output, geoms)`.
                    let rem = eligible_placements[p_idx]
                        .remaining
                        .get_mut(&key)
                        .copied()
                        .unwrap_or(0);
                    if rem == 0 {
                        continue;
                    }
                    *eligible_placements[p_idx].remaining.get_mut(&key).unwrap() -= 1;
                    let p = &eligible_placements[p_idx];
                    outcome.inherited_markers.insert(
                        (at.output, at.violation),
                        InheritedMarker {
                            instance: p.instance.to_owned(),
                            child: p.target.to_owned(),
                            transform: p.transform.clone(),
                        },
                    );
                    inherited_entries_for_gid
                        .push((p.target.to_owned(), vec![p.instance.to_owned()]));
                } else {
                    // Deep-mode marker with `variant == ""` and
                    // `place.cell == child_cell`: inherit only when a unique
                    // direct placement in `parent_drc.placements` places
                    // `first_cell`, that placement is verified and eligible,
                    // and the exact marker exists in the child's standalone
                    // `DrcReport`.
                    if dp_count_by_cell.get(first_cell).copied().unwrap_or(0) != 1 {
                        continue;
                    }
                    let Some(p_idx) = eligible_placements
                        .iter()
                        .position(|p| p.cell == first_cell)
                    else {
                        continue;
                    };
                    if is_end_pads
                        && has_foreign_end_pad_landing(
                            &f,
                            parent_so,
                            &parent_drc.cell,
                            eligible_placements[p_idx].instance,
                            Some(eligible_placements[p_idx].transform),
                        )
                    {
                        continue;
                    }
                    let Some(geoms) = canonical_violation_geoms(&f.violation.places, None) else {
                        continue;
                    };
                    let key = MarkerKey {
                        guideline: gid.to_owned(),
                        output: f.output.to_owned(),
                        geoms,
                    };
                    let rem = eligible_placements[p_idx]
                        .remaining
                        .get(&key)
                        .copied()
                        .unwrap_or(0);
                    if rem == 0 {
                        continue;
                    }
                    *eligible_placements[p_idx].remaining.get_mut(&key).unwrap() -= 1;
                    let p = &eligible_placements[p_idx];
                    outcome.inherited_markers.insert(
                        (at.output, at.violation),
                        InheritedMarker {
                            instance: p.instance.to_owned(),
                            child: p.target.to_owned(),
                            transform: p.transform.clone(),
                        },
                    );
                    inherited_entries_for_gid
                        .push((p.target.to_owned(), vec![p.instance.to_owned()]));
                }
            }

            if !inherited_entries_for_gid.is_empty() {
                outcome.inherited_by_guideline.insert(
                    gid.to_owned(),
                    summarize_children(inherited_entries_for_gid),
                );
            }
        }
    }

    // G13 inheritance (drawn cells only, unaffected by `removed_fill`).
    let (inherited_g13, inherited_g13_children) = inherit_g13(parent_so, Some(parent_drc), inputs);
    outcome.inherited_g13 = inherited_g13;
    outcome.inherited_g13_children = inherited_g13_children;

    // Combine package-deck and G13 inherited summaries per target for judge
    // stdout.
    let mut combined: BTreeMap<String, (Vec<String>, i64)> = BTreeMap::new();
    for summaries in outcome.inherited_by_guideline.values() {
        for s in summaries {
            let slot = combined
                .entry(s.target.clone())
                .or_insert_with(|| (Vec::new(), 0));
            slot.0.extend(s.instances.iter().cloned());
            slot.1 += s.count;
        }
    }
    for s in &outcome.inherited_g13_children {
        let slot = combined
            .entry(s.target.clone())
            .or_insert_with(|| (Vec::new(), 0));
        slot.0.extend(s.instances.iter().cloned());
        slot.1 += s.count;
    }
    outcome.all_inherited_children = combined
        .into_iter()
        .map(|(target, (instances, count))| InheritedChildSummary {
            target,
            instances: natural_set(instances),
            count,
        })
        .collect();

    outcome
}

/// Evaluates G13 inheritance on `parent_signoff.g13_lines` (using `parent_drc`
/// for direct placement transforms and unverified-placement guards; fails
/// closed if `parent_drc` is absent). Because `G13` reads drawn `cells.binpb`
/// only (no fill), `removed_fill` does not block G13 inheritance.
pub fn inherit_g13(
    parent_signoff: &SignoffReport,
    parent_drc: Option<&DrcReport>,
    inputs: &GuidelineInheritanceInputs<'_>,
) -> (HashMap<usize, InheritedG13>, Vec<InheritedChildSummary>) {
    let mut inherited_map: HashMap<usize, InheritedG13> = HashMap::new();
    let Some(drc) = parent_drc else {
        return (inherited_map, Vec::new());
    };
    if inputs.self_inputs.is_none()
        || inputs.children.is_empty()
        || parent_signoff.g13_lines.is_empty()
        || drc.pdk != parent_signoff.pdk
    {
        return (inherited_map, Vec::new());
    }

    let mut by_field: HashMap<&str, Option<&GuidelineChildBaseline<'_>>> = HashMap::new();
    for cb in &inputs.children {
        if cb.field.is_empty() || cb.target.is_empty() {
            continue;
        }
        by_field
            .entry(cb.field)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(cb));
    }

    let tested_instances: HashSet<&str> = parent_signoff
        .tested_children
        .iter()
        .filter(|tc| !tc.instance.is_empty() && !tc.field.is_empty() && !tc.target.is_empty())
        .map(|tc| tc.instance.as_str())
        .collect();

    let mut dp_by_instance: HashMap<&str, &DirectPlacement> = HashMap::new();
    let mut unverified_cells: HashSet<&str> = HashSet::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for dp in &drc.placements {
        *counts.entry(dp.instance.as_str()).or_default() += 1;
        if !dp.cell.is_empty() && !tested_instances.contains(dp.instance.as_str()) {
            unverified_cells.insert(dp.cell.as_str());
        }
    }
    for dp in &drc.placements {
        if !dp.instance.is_empty() && counts.get(dp.instance.as_str()) == Some(&1) {
            dp_by_instance.insert(dp.instance.as_str(), dp);
        }
    }

    // Build per-field unexplained G13 key sets for valid child baselines, and
    // track any cell placed by a tested child whose baseline is invalid (e.g.
    // opted out of `drc` or missing `SignoffReport`) so we fail closed.
    let mut valid_keys_by_field: HashMap<&str, HashSet<G13Key>> = HashMap::new();
    let mut invalid_tested_cells: HashSet<&str> = HashSet::new();
    let mut valid_placements: Vec<(&str, &str, &str)> = Vec::new();

    for tc in &parent_signoff.tested_children {
        if tc.instance.is_empty() || tc.field.is_empty() || tc.target.is_empty() {
            continue;
        }
        let Some(dp) = dp_by_instance.get(tc.instance.as_str()) else {
            continue;
        };
        if dp.cell.is_empty() {
            continue;
        }
        let valid_cb = by_field
            .get(tc.field.as_str())
            .and_then(|opt| *opt)
            .filter(|cb| cb.target == tc.target)
            .filter(|cb| !cb.inputs.unchecked.iter().any(|u| u == "drc"))
            .and_then(|cb| {
                let child_so = cb.signoff.filter(|so| so.pdk == parent_signoff.pdk)?;
                Some((cb, child_so))
            });
        let Some((cb, child_so)) = valid_cb else {
            invalid_tested_cells.insert(dp.cell.as_str());
            continue;
        };
        if child_so.cell != dp.cell {
            invalid_tested_cells.insert(dp.cell.as_str());
            continue;
        }
        valid_keys_by_field.entry(cb.field).or_insert_with(|| {
            child_so
                .g13_lines
                .iter()
                .filter(|line| is_unexplained_g13(line))
                .map(g13_key)
                .collect()
        });
        valid_placements.push((tc.instance.as_str(), tc.field.as_str(), tc.target.as_str()));
    }

    let mut summary_entries: Vec<(String, Vec<String>)> = Vec::new();
    for (idx, line) in parent_signoff.g13_lines.iter().enumerate() {
        if !is_unexplained_g13(line) {
            continue;
        }
        if line.cell.is_empty() || line.cell == parent_signoff.cell {
            continue;
        }
        if unverified_cells.contains(line.cell.as_str())
            || invalid_tested_cells.contains(line.cell.as_str())
        {
            continue;
        }
        let key = g13_key(line);
        let mut targets: BTreeSet<&str> = BTreeSet::new();
        let mut instances: Vec<String> = Vec::new();
        for &(inst, field, target) in &valid_placements {
            if valid_keys_by_field
                .get(field)
                .is_some_and(|keys| keys.contains(&key))
            {
                targets.insert(target);
                instances.push(inst.to_owned());
            }
        }
        // Require a unique verified child target.
        if targets.len() != 1 {
            continue;
        }
        let target = (*targets.iter().next().unwrap()).to_owned();
        let instances = natural_set(instances);
        let top_boxes: Vec<(String, Option<Rect>)> = instances
            .iter()
            .map(|inst| {
                let lifted = dp_by_instance
                    .get(inst.as_str())
                    .filter(|dp| dp.cell == line.cell)
                    .and_then(|dp| dp.transform.as_option())
                    .and_then(|t| {
                        let r = line.line.as_option()?;
                        apply_placement_transform_rect(t, r)
                    });
                (inst.clone(), lifted)
            })
            .collect();
        summary_entries.push((target.clone(), instances.clone()));
        inherited_map.insert(
            idx,
            InheritedG13 {
                child: target,
                instances,
                top_boxes,
            },
        );
    }

    let summaries = summarize_children(summary_entries);
    (inherited_map, summaries)
}

/// Joins child target labels with commas and `" and "` before the final item
/// (matching `answers_reading` and `pool_reading`).
fn and_joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [head @ .., last] => format!("{}, and {last}", head.join(", ")),
    }
}

/// Formats the stale-decline problem for a guideline ID (`name`, including
/// `"G13"`) whose findings are wholly inherited from verified direct child
/// target(s) `children`, matching the child-naming stale wording of Steps 2–4.
pub(crate) fn stale_inherited_decline(name: &str, children: &[String]) -> String {
    match children {
        [child] => format!(
            "{name}: decline has no own findings, which is `{child}`'s, as its own sign-off finds \
             it; remove it"
        ),
        many if !many.is_empty() => {
            let quoted: Vec<String> = many.iter().map(|c| format!("`{c}`")).collect();
            format!(
                "{name}: decline has no own findings, which is {}'s, as their own sign-offs find \
                 it; remove it",
                and_joined(&quoted)
            )
        }
        _ => format!("{name}: decline has no findings"),
    }
}
