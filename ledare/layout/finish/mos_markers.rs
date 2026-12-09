// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Finished-cell MOSFET marker geometry checks (`finish` step `mos_markers`):
//!
//! 1. Diffusion (`diff`/`tap`) or `poly` inside a marker band nearer its edge
//!    than the marker's enclosure (naming the shape and shortfall).
//! 2. Diffusion or `poly` crossing a marker band's edge.
//! 3. `nwell` crossing a marker band's edge: for a marker with `own_wells`, any;
//!    for one without, band by band, a well that holds none of the band's
//!    diffusion where the marker gives a space to n-wells.
//! 4. Any shape outside a marker band nearer than `Tech::marker_space`.
//! 5. Incompatible marker layers (named together by no `mos_classes` entry)
//!    nearer than `Tech::marker_space`, whatever they cover.
//! 6. A gate (`poly` over `diff`) standing under a set of markers matching no
//!    `mos_classes` entry.
//! 7. A connected `nwell` holding PMOS gates both inside and outside a marker
//!    with `own_wells`.
//!
//! A substrate tap (p-diffusion outside every `nwell`) is excepted from (1)
//! and (2).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use geometry::{Rect, regions};
use spacing::Shape;
use tech::Tech;

/// Whether `rect` is wholly covered by the union of `cover`.
fn covered_by(rect: &Rect, cover: &[Rect]) -> bool {
    let local: Vec<Rect> = cover.iter().copied().filter(|r| r.overlaps(rect)).collect();
    if local.is_empty() {
        return false;
    }
    geometry::covered::<()>(rect, local.into_iter().map(Ok)).unwrap_or(false)
}

/// How many nm `rect` falls short of being enclosed by `enc` inside the union
/// of `cover`, or `None` when `enc <= 0` or the enclosure holds.
fn enclosure_shortfall(rect: &Rect, enc: i64, cover: &[Rect]) -> Option<i64> {
    if enc <= 0 {
        return None;
    }
    let full = rect.checked_grown(enc, enc)?.ok()?;
    let local: Vec<Rect> = cover
        .iter()
        .copied()
        .filter(|r| r.overlaps(&full))
        .collect();
    if covered_by(&full, &local) {
        return None;
    }
    let mut lo = 0_i64;
    let mut hi = enc;
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        let Some(Ok(probe)) = rect.checked_grown(mid, mid) else {
            hi = mid;
            continue;
        };
        if covered_by(&probe, &local) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(enc - lo)
}

/// Axis gaps `(dx, dy)` between `a` and `b` (0 on an axis where they overlap
/// or touch).
fn offsets(a: &Rect, b: &Rect) -> (u128, u128) {
    let gap = |low: i64, high: i64| -> u128 {
        let d = i128::from(high) - i128::from(low);
        if d > 0 { d.unsigned_abs() } else { 0 }
    };
    (
        gap(a.x1, b.x0).max(gap(b.x1, a.x0)),
        gap(a.y1, b.y0).max(gap(b.y1, a.y0)),
    )
}

/// Whether `a` and `b` stand nearer than `space` (Euclidean).
fn closer(a: &Rect, b: &Rect, space: i64) -> bool {
    if space <= 0 {
        return false;
    }
    let (dx, dy) = offsets(a, b);
    let s = u128::from(space.unsigned_abs());
    if dx >= s || dy >= s {
        return false;
    }
    dx * dx + dy * dy < s * s
}

/// Floored Euclidean distance in nm between `a` and `b` (for messages).
fn distance_nm(a: &Rect, b: &Rect) -> u128 {
    let (dx, dy) = offsets(a, b);
    (dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))).isqrt()
}

/// Connected components of `(index, layer, rect)` items via `geometry::regions`.
fn components<'a>(items: &[(usize, &'a str, Rect)]) -> Vec<Vec<(usize, &'a str, Rect)>> {
    if items.is_empty() {
        return Vec::new();
    }
    let rects: Vec<Rect> = items.iter().map(|(_, _, r)| *r).collect();
    let mut comps: Vec<Vec<(usize, &'a str, Rect)>> = regions(&rects)
        .into_iter()
        .map(|group| {
            let mut members: Vec<(usize, &'a str, Rect)> =
                group.into_iter().map(|k| items[k]).collect();
            members.sort_by_key(|(_, l, r)| (r.x0, r.y0, r.x1, r.y1, *l));
            members
        })
        .collect();
    comps.sort_by_key(|c| {
        let b = Rect::bounding(c.iter().map(|(_, _, r)| *r)).expect("non-empty component");
        (b.x0, b.y0, b.x1, b.y1)
    });
    comps
}

/// Checks flat `shapes` against every MOSFET marker declared in `tech`.
/// Returns human-readable problem lines (empty when every check passes).
pub fn problems(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<String>, tech::Error> {
    let markers = tech.mos_markers();
    if markers.is_empty() {
        return Ok(Vec::new());
    }
    let mut marker_rects: Vec<Vec<Rect>> = vec![Vec::new(); markers.len()];
    let mut marker_index: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, m) in markers.iter().enumerate() {
        marker_index.insert(m.layer.as_str(), i);
    }

    let mut nwells: Vec<(usize, &str, Rect)> = Vec::new();
    let mut pplus: Vec<Rect> = Vec::new();
    let mut nplus: Vec<Rect> = Vec::new();
    let mut polys: Vec<(usize, &str, Rect)> = Vec::new();
    let mut gate_poly_rects: Vec<Rect> = Vec::new();
    let mut diffs_raw: Vec<(usize, &str, Rect)> = Vec::new();
    let mut diff_only_rects: Vec<Rect> = Vec::new();

    for (idx, s) in shapes.iter().enumerate() {
        if let Some(&mi) = marker_index.get(s.layer) {
            marker_rects[mi].push(s.rect);
            continue;
        }
        // Classify geometry by physical GDS layer so aliases (such as poly2
        // resistor bodies on poly's GDS layer, or diffusion/tap aliases) are
        // checked alike, while keeping MOSFET gate recognition distinct.
        if spacing::one_gds(tech, s.layer, "nwell") {
            nwells.push((idx, s.layer, s.rect));
        } else if spacing::one_gds(tech, s.layer, "pplus") {
            pplus.push(s.rect);
        } else if spacing::one_gds(tech, s.layer, "nplus") {
            nplus.push(s.rect);
        } else if spacing::one_gds(tech, s.layer, "poly") {
            polys.push((idx, s.layer, s.rect));
            if s.layer == "poly" {
                gate_poly_rects.push(s.rect);
            }
        } else if spacing::one_gds(tech, s.layer, "diff") || spacing::one_gds(tech, s.layer, "tap")
        {
            diffs_raw.push((idx, s.layer, s.rect));
            if s.layer == "diff" {
                diff_only_rects.push(s.rect);
            }
        }
    }

    let nwell_rects: Vec<Rect> = nwells.iter().map(|(_, _, r)| *r).collect();
    let is_substrate_tap = |layer: &str, rect: &Rect| -> bool {
        if nwell_rects.iter().any(|w| w.overlaps(rect)) {
            return false;
        }
        if layer == "tap" {
            !nplus.iter().any(|n| n.overlaps(rect))
        } else {
            !pplus.is_empty() && covered_by(rect, &pplus)
        }
    };

    let checked_diffs: Vec<(usize, &str, Rect)> = diffs_raw
        .iter()
        .copied()
        .filter(|(_, layer, rect)| !is_substrate_tap(layer, rect))
        .collect();

    let diff_comps = components(&checked_diffs);
    let poly_comps = components(&polys);
    let nwell_comps = components(&nwells);

    let mut found: Vec<String> = Vec::new();

    // Checks 1–4: per-marker enclosure, crossing (diff/poly/nwell), and outside space.
    for (mi, m) in markers.iter().enumerate() {
        let m_rects = &marker_rects[mi];
        if m_rects.is_empty() {
            continue;
        }
        let band_groups = regions(m_rects);
        let band_count = band_groups.len();
        let mut band_of = vec![0usize; m_rects.len()];
        let band_comps: Vec<Vec<Rect>> = band_groups
            .into_iter()
            .enumerate()
            .map(|(bi, group)| {
                for &k in &group {
                    band_of[k] = bi;
                }
                group.into_iter().map(|k| m_rects[k]).collect()
            })
            .collect();
        let mut shape_bands: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        let record_comp_bands =
            |comp: &[(usize, &str, Rect)], shape_bands: &mut HashMap<usize, BTreeSet<usize>>| {
                let mut hit: BTreeSet<usize> = BTreeSet::new();
                for (bi, brects) in band_comps.iter().enumerate() {
                    if comp
                        .iter()
                        .any(|(_, _, r)| brects.iter().any(|b| r.overlaps(b)))
                    {
                        hit.insert(bi);
                    }
                }
                if !hit.is_empty() {
                    for (idx, _, _) in comp {
                        shape_bands.entry(*idx).or_default().extend(&hit);
                    }
                }
                !hit.is_empty()
            };

        // Checks 1 & 2 for non-substrate-tap diffusion/taps.
        for comp in &diff_comps {
            if !record_comp_bands(comp, &mut shape_bands) {
                continue;
            }
            let all_covered = comp.iter().all(|(_, _, r)| covered_by(r, m_rects));
            if !all_covered {
                let bbox = Rect::bounding(comp.iter().map(|(_, _, r)| *r)).expect("non-empty");
                found.push(format!(
                    "diffusion {bbox} crosses MOSFET marker {}",
                    m.layer
                ));
            } else {
                for (_, layer, r) in comp {
                    if let Some(shortfall) =
                        enclosure_shortfall(r, m.diffusion_enclosure_nm, m_rects)
                    {
                        found.push(format!(
                            "{layer} {r} inside MOSFET marker {} is short of its {} nm \
                             enclosure by {shortfall} nm",
                            m.layer, m.diffusion_enclosure_nm
                        ));
                    }
                }
            }
        }

        // Checks 1 & 2 for poly and its GDS aliases (e.g. poly resistor bodies).
        for comp in &poly_comps {
            if !record_comp_bands(comp, &mut shape_bands) {
                continue;
            }
            let all_covered = comp.iter().all(|(_, _, r)| covered_by(r, m_rects));
            if !all_covered {
                let bbox = Rect::bounding(comp.iter().map(|(_, _, r)| *r)).expect("non-empty");
                let label = if comp.iter().all(|(_, l, _)| *l == comp[0].1) {
                    comp[0].1
                } else {
                    "poly"
                };
                found.push(format!("{label} {bbox} crosses MOSFET marker {}", m.layer));
            } else {
                for (_, layer, r) in comp {
                    if let Some(shortfall) = enclosure_shortfall(r, m.poly_enclosure_nm, m_rects) {
                        found.push(format!(
                            "{layer} {r} inside MOSFET marker {} is short of its {} nm \
                             enclosure by {shortfall} nm",
                            m.layer, m.poly_enclosure_nm
                        ));
                    }
                }
            }
        }

        // Check 3: n-well crossing a marker band's edge. Every well that
        // touches a band is recorded against it for check 4. A marker with
        // own wells refuses every well that its bands don't cover. One
        // without shares wells with rows outside its runs
        // (proposals/done/mosfet_classes.md, "Step 6 design"): band by band, it
        // refuses a well across the band's edge only where it gives a space
        // outside it to n-wells and the well covers none of the diffusion or
        // taps that the band covers, a well of rows outside the band's run.
        let nwell_space = tech.marker_space(&m.layer, "nwell")?;
        for comp in &nwell_comps {
            if !record_comp_bands(comp, &mut shape_bands) {
                continue;
            }
            let bbox = Rect::bounding(comp.iter().map(|(_, _, r)| *r)).expect("non-empty");
            if m.own_wells {
                let all_covered = comp.iter().all(|(_, _, r)| covered_by(r, m_rects));
                if !all_covered {
                    found.push(format!("nwell {bbox} crosses MOSFET marker {}", m.layer));
                }
                continue;
            }
            if nwell_space <= 0 {
                continue;
            }
            for brects in &band_comps {
                let touches = comp
                    .iter()
                    .any(|(_, _, r)| brects.iter().any(|b| r.overlaps(b)));
                if !touches || comp.iter().all(|(_, _, r)| covered_by(r, brects)) {
                    continue;
                }
                // Diffusion or taps that the well covers whole, not a sliver
                // that an unrelated well clips.
                let well: Vec<Rect> = comp.iter().map(|(_, _, r)| *r).collect();
                let holds = diffs_raw
                    .iter()
                    .any(|(_, _, d)| covered_by(d, &well) && covered_by(d, brects));
                if !holds {
                    let band = Rect::bounding(brects.iter().copied()).expect("non-empty");
                    found.push(format!(
                        "nwell {bbox} crosses MOSFET marker {} at {band} and holds none of the \
                         diffusion under it",
                        m.layer
                    ));
                }
            }
        }

        // Check 4: shapes nearer than marker_space to any disjoint band of this marker.
        let mut by_layer: BTreeMap<&str, Vec<(Rect, Vec<usize>)>> = BTreeMap::new();
        for (idx, s) in shapes.iter().enumerate() {
            if tech.is_mos_marker(s.layer) {
                continue;
            }
            let mut excluded = shape_bands.get(&idx).cloned().unwrap_or_default();
            for (bi, brects) in band_comps.iter().enumerate() {
                if !excluded.contains(&bi) && brects.iter().any(|b| s.rect.overlaps(b)) {
                    excluded.insert(bi);
                }
            }
            if excluded.len() == band_count {
                continue;
            }
            by_layer
                .entry(s.layer)
                .or_default()
                .push((s.rect, excluded.into_iter().collect()));
        }
        for (layer, mut outside) in by_layer {
            let space = tech.marker_space(&m.layer, layer)?;
            if space <= 0 {
                continue;
            }
            outside.sort_by(|(ra, ea), (rb, eb)| {
                (ra.x0, ra.y0, ra.x1, ra.y1, ea).cmp(&(rb.x0, rb.y0, rb.x1, rb.y1, eb))
            });
            outside.dedup();
            let outside_rects: Vec<Rect> = outside.iter().map(|(r, _)| *r).collect();
            let mut worst: BTreeMap<(i64, i64, i64, i64), (Rect, u128)> = BTreeMap::new();
            meeting::each(&outside_rects, m_rects, space.into(), |i, j| {
                if outside[i].1.contains(&band_of[j]) {
                    return;
                }
                if closer(&outside_rects[i], &m_rects[j], space) {
                    let r = outside_rects[i];
                    let d = distance_nm(&r, &m_rects[j]);
                    worst
                        .entry((r.x0, r.y0, r.x1, r.y1))
                        .and_modify(|prev| prev.1 = prev.1.min(d))
                        .or_insert((r, d));
                }
            });
            for (_, (rect, actual)) in worst {
                found.push(format!(
                    "{layer} {rect} stands {actual} nm from MOSFET marker {}, below its {space} nm \
                     outside space",
                    m.layer
                ));
            }
        }
    }

    // Check 5: incompatible marker layers nearer than marker_space, whatever they cover.
    for i in 0..markers.len() {
        if marker_rects[i].is_empty() {
            continue;
        }
        for j in (i + 1)..markers.len() {
            if marker_rects[j].is_empty() {
                continue;
            }
            let a = markers[i].layer.as_str();
            let b = markers[j].layer.as_str();
            if tech.markers_compatible(a, b) {
                continue;
            }
            let space = tech.marker_space(a, b)?;
            let mut reported: BTreeSet<(Rect, Rect)> = BTreeSet::new();
            meeting::each(
                &marker_rects[i],
                &marker_rects[j],
                space.max(0).into(),
                |p, q| {
                    let ra = marker_rects[i][p];
                    let rb = marker_rects[j][q];
                    let bad = if space > 0 {
                        closer(&ra, &rb, space)
                    } else {
                        ra.overlaps(&rb)
                    };
                    if bad {
                        reported.insert((ra, rb));
                    }
                },
            );
            for (ra, rb) in reported {
                let actual = distance_nm(&ra, &rb);
                found.push(format!(
                    "incompatible MOSFET markers {a} {ra} and {b} {rb} stand {actual} nm apart, \
                     below their {space} nm space"
                ));
            }
        }
    }

    // Collect every transistor gate (poly overlapping diff; exclude poly aliases
    // like resistor bodies from gate recognition).
    let mut gates: BTreeSet<Rect> = BTreeSet::new();
    meeting::each(&gate_poly_rects, &diff_only_rects, 0, |p, d| {
        let pr = gate_poly_rects[p];
        let dr = diff_only_rects[d];
        if pr.overlaps(&dr) {
            let x0 = pr.x0.max(dr.x0);
            let y0 = pr.y0.max(dr.y0);
            let x1 = pr.x1.min(dr.x1);
            let y1 = pr.y1.min(dr.y1);
            if x0 < x1 && y0 < y1 {
                gates.insert(Rect::new(x0, y0, x1, y1));
            }
        }
    });

    // Check 6: every gate must stand under a set of markers matching a mos_classes entry.
    for gate in &gates {
        let mut covering: BTreeSet<&str> = BTreeSet::new();
        let mut crosses = false;
        for (mi, m) in markers.iter().enumerate() {
            let m_rects = &marker_rects[mi];
            if m_rects.iter().any(|b| b.overlaps(gate)) {
                if covered_by(gate, m_rects) {
                    covering.insert(m.layer.as_str());
                } else {
                    crosses = true;
                }
            }
        }
        if !crosses && tech.mos_class_for_markers(&covering).is_none() {
            let desc = if covering.is_empty() {
                "no MOSFET markers".to_string()
            } else {
                format!(
                    "MOSFET markers {}",
                    covering.into_iter().collect::<Vec<_>>().join(" and ")
                )
            };
            found.push(format!(
                "gate {gate} stands under {desc}, which matches no MOSFET class of {}",
                tech.name()
            ));
        }
    }

    // Check 7: connected n-well holding PMOS gates both inside and outside an
    // own_wells marker.
    for (mi, m) in markers.iter().enumerate() {
        if !m.own_wells || marker_rects[mi].is_empty() {
            continue;
        }
        let m_rects = &marker_rects[mi];
        for comp in &nwell_comps {
            let w_rects: Vec<Rect> = comp.iter().map(|(_, _, r)| *r).collect();
            let mut has_inside = false;
            let mut has_outside = false;
            for gate in &gates {
                if !w_rects.iter().any(|w| w.overlaps(gate)) {
                    continue;
                }
                if m_rects.iter().any(|b| b.overlaps(gate)) {
                    has_inside = true;
                } else {
                    has_outside = true;
                }
            }
            if has_inside && has_outside {
                let bbox = Rect::bounding(w_rects).expect("non-empty");
                found.push(format!(
                    "connected nwell {bbox} holds PMOS gates both inside and outside MOSFET \
                     marker {}",
                    m.layer
                ));
            }
        }
    }

    Ok(found)
}

#[cfg(test)]
#[path = "mos_markers_tests.rs"]
mod tests;
