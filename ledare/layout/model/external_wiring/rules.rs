// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The PDK's rules for what attaches to what, and the geometric tests that
//! apply them: a same-layer join as wide as the layer's minimum width, and a
//! cut's enclosure.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::Rect as ProtoRect;
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use physical_interface::region::{Region, Slab, YInterval};

/// Connectivity rules for a PDK cut layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSpec {
    pub below: Vec<String>,
    pub above: String,
}

impl CutSpec {
    /// Whether `layer` is one of the conductor endpoints of this cut layer.
    pub fn touches_layer(&self, layer: &str) -> bool {
        self.above == layer || self.below.iter().any(|b| b == layer)
    }

    /// Whether `layer` is a lower conductor of this cut layer.
    pub fn is_below(&self, layer: &str) -> bool {
        self.below.iter().any(|b| b == layer)
    }

    /// Whether `layer` is the upper conductor of this cut layer.
    pub fn is_above(&self, layer: &str) -> bool {
        self.above == layer
    }
}

/// PDK metal minimum widths, cut connectivity, and cut enclosure rules read
/// directly from a [`Pdk`] descriptor (supporting both full PDK descriptors and
/// minimal synthetic descriptors in unit tests).
#[derive(Clone, Debug, Default)]
pub struct WiringRules {
    min_width_nm: HashMap<String, i64>,
    cuts: HashMap<String, CutSpec>,
    conductors: HashSet<String>,
    cut_enclosures: HashMap<(String, String), (i64, i64)>,
}

impl WiringRules {
    /// Extracts wiring, cut, and enclosure rules from `pdk`.
    pub fn from_pdk(pdk: &Pdk) -> Self {
        let mut min_width_nm: HashMap<String, i64> = HashMap::new();
        let mut cuts: HashMap<String, CutSpec> = HashMap::new();
        let mut conductors: HashSet<String> = HashSet::new();
        let mut cut_enclosures: HashMap<(String, String), (i64, i64)> = HashMap::new();

        if let Some(layout) = pdk.layout.as_option() {
            for layer in &layout.layers {
                if layer.min_width_nm > 0 {
                    min_width_nm.insert(layer.name.clone(), layer.min_width_nm);
                }
            }
            for metal in &layout.metals {
                conductors.insert(metal.clone());
            }
            for cut in &layout.cuts {
                for b in &cut.below {
                    conductors.insert(b.clone());
                }
                if !cut.above.is_empty() {
                    conductors.insert(cut.above.clone());
                }
                cuts.insert(
                    cut.name.clone(),
                    CutSpec {
                        below: cut.below.clone(),
                        above: cut.above.clone(),
                    },
                );
            }
            // Match `Tech::enclosure`: directed `(layer, other)`, last rule wins,
            // `ends = sides.max(end_enclosure_nm.unwrap_or(0))`.
            for rule in &layout.rules {
                if let Some(sides) = rule.enclosure_nm {
                    let sides = sides.max(0);
                    let ends = sides.max(rule.end_enclosure_nm.unwrap_or(0));
                    cut_enclosures.insert((rule.layer.clone(), rule.other.clone()), (sides, ends));
                }
            }
        }

        Self {
            min_width_nm,
            cuts,
            conductors,
            cut_enclosures,
        }
    }

    /// Minimum width for `layer` in nm, falling back to `1` nm when a minimal
    /// synthetic PDK omits `min_width_nm` so corner touches never qualify.
    pub fn min_width_nm(&self, layer: &str) -> i64 {
        self.min_width_nm
            .get(layer)
            .copied()
            .filter(|&w| w > 0)
            .unwrap_or(1)
    }

    /// Whether `layer` is a cut layer.
    pub fn is_cut(&self, layer: &str) -> bool {
        self.cuts.contains_key(layer)
    }

    /// Cut connectivity specification for `cut_layer`, if it is a cut layer.
    pub fn cut_spec(&self, cut_layer: &str) -> Option<&CutSpec> {
        self.cuts.get(cut_layer)
    }

    /// Whether `layer` is a conductor layer. When a minimal synthetic PDK lists
    /// neither metals nor cuts, any non-cut layer is treated as a conductor.
    pub fn is_conductor(&self, layer: &str) -> bool {
        if self.is_cut(layer) {
            return false;
        }
        if self.conductors.is_empty() {
            return true;
        }
        self.conductors.contains(layer)
    }

    /// Directed `(sides, ends)` enclosure of `cut_layer` by conductor `layer`
    /// in nm (`ends >= sides >= 0`). Defaults to `(0, 0)` when unspecified.
    pub fn cut_enclosure(&self, layer: &str, cut_layer: &str) -> (i64, i64) {
        self.cut_enclosures
            .get(&(layer.to_string(), cut_layer.to_string()))
            .copied()
            .unwrap_or((0, 0))
    }
}

/// Geometric witness of a qualifying same-layer continuous cross-section join.
///
/// For an interior overlap, `x0 < x1` and `y0 < y1`. For a pure abutting seam
/// (zero overlap depth), either `x0 == x1` (vertical seam) or `y0 == y1`
/// (horizontal seam).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinWitness {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
    pub length_nm: i64,
}

impl JoinWitness {
    pub(super) fn to_proto_rect(self) -> ProtoRect {
        ProtoRect {
            x0: self.x0,
            y0: self.y0,
            x1: self.x1,
            y1: self.y1,
            ..Default::default()
        }
    }
}

/// Whether conductor rectangle `r` physically participates in the qualifying
/// same-layer join segment/overlap `w` (excluding distant wires in the same
/// merged polygon and excluding corner-only touches).
pub(super) fn rect_contacts_join_witness(r: Rect, w: JoinWitness) -> bool {
    if w.x0 == w.x1 {
        // Vertical abutting seam at x = w.x0 along (w.y0, w.y1).
        r.x0 <= w.x0 && w.x0 <= r.x1 && r.y0 < w.y1 && w.y0 < r.y1
    } else if w.y0 == w.y1 {
        // Horizontal abutting seam at y = w.y0 along (w.x0, w.x1).
        r.y0 <= w.y0 && w.y0 <= r.y1 && r.x0 < w.x1 && w.x0 < r.x1
    } else {
        // Positive-area interior overlap rectangle.
        r.x0 < w.x1 && w.x0 < r.x1 && r.y0 < w.y1 && w.y0 < r.y1
    }
}

/// Tests whether two canonical [`Region`]s on the same layer share a continuous
/// horizontal or vertical cross-section of length at least `min_width_nm`.
///
/// Evaluates both vertical lines (sweeping consecutive x-edges and open
/// x-intervals) and horizontal lines (exact transpose swapping x and y):
/// - Along each open interval between consecutive rectangle edges, intersects
///   the active merged span lists of `a` and `b`.
/// - Along each boundary coordinate `c`, intersects the merged spans of one
///   region immediately on one side of `c` with those of the other immediately
///   on the opposite side, in both orders (`left(a) ∩ right(b)` and
///   `right(a) ∩ left(b)`).
///
/// Disconnected spans are never summed, corner touches and narrow corner clips
/// are rejected, and shallow full-width T joins and subdivided regions pass.
pub fn same_layer_join_witness(a: &Region, b: &Region, min_width_nm: i64) -> Option<JoinWitness> {
    let min_w = min_width_nm.max(1);
    let (ba, bb) = (a.bounds()?, b.bounds()?);
    if ba.x1 < bb.x0 || bb.x1 < ba.x0 || ba.y1 < bb.y0 || bb.y1 < ba.y0 {
        return None;
    }

    let mut best = best_vertical_cross_section(a, b, min_w);
    let a_t = transpose_region(a);
    let b_t = transpose_region(b);
    if let Some(w_t) = best_vertical_cross_section(&a_t, &b_t, min_w) {
        let horiz = JoinWitness {
            x0: w_t.y0,
            y0: w_t.x0,
            x1: w_t.y1,
            y1: w_t.x1,
            length_nm: w_t.length_nm,
        };
        if best.is_none_or(|cur| horiz.length_nm > cur.length_nm) {
            best = Some(horiz);
        }
    }
    best
}

fn transpose_region(r: &Region) -> Region {
    let rects = r
        .rects()
        .into_iter()
        .map(|rc| Rect::new(rc.y0, rc.x0, rc.y1, rc.x1));
    Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
}

fn best_vertical_cross_section(a: &Region, b: &Region, min_width_nm: i64) -> Option<JoinWitness> {
    let mut xs: Vec<i64> = Vec::with_capacity((a.slabs().len() + b.slabs().len()) * 2);
    for s in a.slabs() {
        xs.push(s.x0);
        xs.push(s.x1);
    }
    for s in b.slabs() {
        xs.push(s.x0);
        xs.push(s.x1);
    }
    xs.sort_unstable();
    xs.dedup();
    if xs.is_empty() {
        return None;
    }

    let mut best: Option<JoinWitness> = None;
    let mut consider = |w: JoinWitness| {
        if w.length_nm >= min_width_nm && best.is_none_or(|cur| w.length_nm > cur.length_nm) {
            best = Some(w);
        }
    };

    // 1. Test every boundary line x = c in both abutting orders:
    //    left(a, c) ∩ right(b, c) and right(a, c) ∩ left(b, c).
    for &c in &xs {
        let a_left = slab_left_of(a.slabs(), c);
        let a_right = slab_right_of(a.slabs(), c);
        let b_left = slab_left_of(b.slabs(), c);
        let b_right = slab_right_of(b.slabs(), c);

        if let (Some(al), Some(br)) = (a_left, b_right)
            && let Some((y0, y1, len)) = max_y_intersection(&al.y_intervals, &br.y_intervals)
        {
            consider(JoinWitness {
                x0: c,
                y0,
                x1: c,
                y1,
                length_nm: len,
            });
        }
        if let (Some(ar), Some(bl)) = (a_right, b_left)
            && let Some((y0, y1, len)) = max_y_intersection(&ar.y_intervals, &bl.y_intervals)
        {
            consider(JoinWitness {
                x0: c,
                y0,
                x1: c,
                y1,
                length_nm: len,
            });
        }
    }

    // 2. Test every open interior interval (x_k, x_{k+1}) between consecutive edges.
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        if let (Some(sa), Some(sb)) = (
            slab_covering(a.slabs(), x0, x1),
            slab_covering(b.slabs(), x0, x1),
        ) && let Some((y0, y1, len)) = max_y_intersection(&sa.y_intervals, &sb.y_intervals)
        {
            consider(JoinWitness {
                x0,
                y0,
                x1,
                y1,
                length_nm: len,
            });
        }
    }

    best
}

/// Slab covering the open neighborhood immediately left of `x` (`x0 < x <= x1`).
fn slab_left_of(slabs: &[Slab], x: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 < x);
    slabs.get(idx).filter(|s| s.x0 < x && x <= s.x1)
}

/// Slab covering the open neighborhood immediately right of `x` (`x0 <= x < x1`).
fn slab_right_of(slabs: &[Slab], x: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 <= x);
    slabs.get(idx).filter(|s| s.x0 <= x && x < s.x1)
}

fn slab_covering(slabs: &[Slab], x0: i64, x1: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 <= x0);
    slabs.get(idx).filter(|s| s.x0 <= x0 && s.x1 >= x1)
}

/// Longest single overlapping closed y-interval between two sorted disjoint
/// interval lists. Never adds disconnected intervals together.
fn max_y_intersection(a: &[YInterval], b: &[YInterval]) -> Option<(i64, i64, i64)> {
    let mut i = 0usize;
    let mut j = 0usize;
    let mut best: Option<(i64, i64, i64)> = None;
    while i < a.len() && j < b.len() {
        let y0 = a[i].y0.max(b[j].y0);
        let y1 = a[i].y1.min(b[j].y1);
        if y0 < y1 {
            let len = y1 - y0;
            if best.is_none_or(|(_, _, bl)| len > bl) {
                best = Some((y0, y1, len));
            }
        }
        if a[i].y1 < b[j].y1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    best
}

/// Returns `rect` expanded by `(dx, dy)` in integer nm, or `None` on overflow.
fn grown_checked(rect: &Rect, dx: i64, dy: i64) -> Option<Rect> {
    let x0 = rect.x0.checked_sub(dx)?;
    let y0 = rect.y0.checked_sub(dy)?;
    let x1 = rect.x1.checked_add(dx)?;
    let y1 = rect.y1.checked_add(dy)?;
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
}

/// Whether `region` encloses `cut` with symmetric or asymmetric `(sides, ends)`
/// cut enclosure rules (either horizontal or vertical end orientation).
pub fn rect_enclosed_in_region(region: &Region, cut: &Rect, sides: i64, ends: i64) -> bool {
    let sides = sides.max(0);
    let ends = ends.max(sides);
    let horiz = grown_checked(cut, ends, sides).is_some_and(|r| region.contains_rect(&r));
    if horiz {
        return true;
    }
    if ends == sides {
        return false;
    }
    grown_checked(cut, sides, ends).is_some_and(|r| region.contains_rect(&r))
}

pub(super) fn pi_rect_checked(r: Option<&ProtoRect>) -> Option<Rect> {
    let r = r?;
    (r.x0 < r.x1 && r.y0 < r.y1).then(|| Rect::new(r.x0, r.y0, r.x1, r.y1))
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
