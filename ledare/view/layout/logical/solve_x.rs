// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 6 (symmetric half-DAG longest-path Logical X solver) and Phase 7
//! (logical `(x, y)` coordinate assignment for contacts and graph nodes).

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{boundary, node};
use placed_rust_proto::ledare::rows::contact;

use super::columns::ColumnsData;
use super::constraints::{Equivalences, XConstraints};
use super::order;
use super::solve_y::YPlacement;
use super::tracks::TracksData;
use super::{
    CAP_UNIT_PITCH, CELL_CONTACT_PITCH, CHILD_EDGE_PAD, CHILD_FEATURE_GAP, CHILD_SIBLING_GAP,
    COL_PITCH, CONTACT_PITCH, FRAME_SEP, LogicalChildLayout, LogicalLayout, PlaceInput, RowKind,
    UnionFind, UnpreservedRelation,
};

/// Strictly monotone piecewise-linear coordinate mapper from physical nm to
/// finalized logical coordinates, anchored at `[p_lo, p_hi] -> [l_lo, l_hi]`
/// plus interior anchor points. Near-duplicate physical anchors are coalesced
/// and order-inverting interior anchors are pooled via Pool Adjacent Violators
/// so strict monotonicity and boundary enclosure always hold.
#[derive(Debug, Clone)]
pub(super) struct PiecewiseMonotoneMap {
    anchors: Vec<(f64, f64)>,
}

impl PiecewiseMonotoneMap {
    const PHYS_EPS: f64 = 2.0;
    const LOG_EPS: f64 = 1e-6;

    pub(super) fn new(p_lo: f64, l_lo: f64, p_hi: f64, l_hi: f64, interior: &[(f64, f64)]) -> Self {
        let (p_lo, l_lo, p_hi, l_hi) = if p_lo <= p_hi {
            (p_lo, l_lo, p_hi, l_hi)
        } else {
            (p_hi, l_hi, p_lo, l_lo)
        };
        let (l_lo, l_hi) = (l_lo.min(l_hi), l_lo.max(l_hi));
        if p_hi - p_lo <= 1e-9 || l_hi - l_lo <= Self::LOG_EPS {
            return Self {
                anchors: vec![(p_lo, l_lo), (p_hi, l_hi)],
            };
        }

        let mut pts: Vec<(f64, f64)> = interior
            .iter()
            .copied()
            .filter(|&(p, l)| {
                p.is_finite()
                    && l.is_finite()
                    && p > p_lo + Self::PHYS_EPS
                    && p < p_hi - Self::PHYS_EPS
            })
            .map(|(p, l)| (p, l.clamp(l_lo, l_hi)))
            .collect();
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));

        // Coalesce near-identical physical coordinates within `PHYS_EPS`.
        #[derive(Clone, Copy)]
        struct Block {
            first_p: f64,
            sum_p: f64,
            sum_l: f64,
            count: usize,
        }
        impl Block {
            fn avg_p(self) -> f64 {
                self.sum_p / self.count as f64
            }
            fn avg_l(self) -> f64 {
                self.sum_l / self.count as f64
            }
        }
        let mut coalesced: Vec<Block> = Vec::with_capacity(pts.len());
        for (p, l) in pts {
            if let Some(last) = coalesced.last_mut()
                && p - last.first_p <= Self::PHYS_EPS
            {
                last.sum_p += p;
                last.sum_l += l;
                last.count += 1;
            } else {
                coalesced.push(Block {
                    first_p: p,
                    sum_p: p,
                    sum_l: l,
                    count: 1,
                });
            }
        }

        // Pool Adjacent Violators so interior anchors are strictly increasing
        // in both physical and logical coordinates without flat plateaus.
        let mut pav: Vec<Block> = Vec::with_capacity(coalesced.len());
        for blk in coalesced {
            pav.push(blk);
            while pav.len() >= 2 {
                let n = pav.len();
                if pav[n - 2].avg_l() >= pav[n - 1].avg_l() - Self::LOG_EPS {
                    let cur = pav.pop().expect("len >= 2");
                    let prev = pav.last_mut().expect("len >= 1");
                    prev.sum_p += cur.sum_p;
                    prev.sum_l += cur.sum_l;
                    prev.count += cur.count;
                } else {
                    break;
                }
            }
        }

        let mut anchors = Vec::with_capacity(pav.len() + 2);
        anchors.push((p_lo, l_lo));
        for blk in pav {
            let ap = blk.avg_p();
            let al = blk.avg_l();
            if al > l_lo + Self::LOG_EPS && al < l_hi - Self::LOG_EPS {
                anchors.push((ap, al));
            }
        }
        anchors.push((p_hi, l_hi));
        Self { anchors }
    }

    pub(super) fn map(&self, p: f64) -> f64 {
        if self.anchors.is_empty() {
            return 0.0;
        }
        if p <= self.anchors[0].0 {
            return self.anchors[0].1;
        }
        let last = self.anchors.len() - 1;
        if p >= self.anchors[last].0 {
            return self.anchors[last].1;
        }
        let idx = self.anchors.partition_point(|&(ap, _)| ap < p);
        if idx == 0 {
            return self.anchors[0].1;
        }
        if idx >= self.anchors.len() {
            return self.anchors[last].1;
        }
        let (p0, l0) = self.anchors[idx - 1];
        let (p1, l1) = self.anchors[idx];
        if (p - p1).abs() <= 0.0 {
            return l1;
        }
        if p1 <= p0 {
            return (l0 + l1) * 0.5;
        }
        let u = (p - p0) / (p1 - p0);
        l0 + u * (l1 - l0)
    }
}

pub(super) struct XPlacement {
    pub(super) contact_place_key: BTreeMap<String, String>,
    pub(super) sym_key: BTreeMap<String, String>,
    pub(super) log_x: BTreeMap<String, f64>,
    pub(super) cell_box: [f64; 4],
    pub(super) conflicts: Vec<String>,
    pub(super) child_feature_keys: BTreeMap<(String, String), Vec<String>>,
    pub(super) child_promised_landmarks: BTreeMap<String, BTreeSet<String>>,
    pub(super) child_promised_pairs: Vec<(String, String, String)>,
    pub(super) promised_x_key_map: BTreeMap<String, String>,
}

impl XPlacement {
    pub(super) fn x_of(&self, key: &str) -> f64 {
        self.log_x.get(key).copied().unwrap_or(0.0)
    }
}

pub(super) fn solve(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &mut XConstraints,
    cols: &ColumnsData,
    y: &YPlacement,
) -> XPlacement {
    let PlaceInput {
        rows,
        row_kinds,
        multi_frame,
        frame_order,
        contacts_i,
        obj_rect,
        node_by_name,
        children,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let across = &eq.across;
    let XConstraints {
        centre_nm,
        mates_x,
        edges_x,
        at_nm,
        fixed_x,
        ends_nm,
        ..
    } = xcon;
    let centre_nm = *centre_nm;
    let mates_x = &*mates_x;
    let edges_x = &*edges_x;
    let raw_cols = &cols.raw_cols;
    let col_of_place = &cols.col_of_place;
    let band_y = &y.band_y;
    // 6. True Logical X via symmetric half-DAG longest-path solver!
    let axis_val = centre_nm.unwrap_or(0.0);
    let mut contact_place_key: BTreeMap<String, String> = BTreeMap::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
            && ci.kind != Some(contact::Kind::RAIL)
            && !name.ends_with(".left_end")
            && !name.ends_with(".right_end")
        {
            contact_place_key.insert(p.source.clone(), across.find_ro(name));
        }
    }
    for (cname, ci) in contacts_i {
        if ci.kind == Some(contact::Kind::RAIL) || contact_place_key.contains_key(cname) {
            continue;
        }
        let key = format!("c:{cname}");
        contact_place_key.insert(cname.clone(), key.clone());
        at_nm.insert(key, (ci.rect[0] + ci.rect[2]) as f64 * 0.5);
    }

    let mut sym_key: BTreeMap<String, String> = BTreeMap::new();
    if centre_nm.is_some() {
        for (p, (q, _)) in mates_x {
            sym_key.insert(p.clone(), q.clone());
        }
        for oname in obj_rect.keys() {
            if oname.starts_with("row.") {
                let kl = format!("{oname}:L");
                let kr = format!("{oname}:R");
                if let (Some(&xl), Some(&xr)) = (at_nm.get(&kl), at_nm.get(&kr))
                    && ((xl + xr) * 0.5 - axis_val).abs() < 10.0
                {
                    sym_key.insert(kl.clone(), kr.clone());
                    sym_key.insert(kr, kl);
                }
            }
        }
        for r in &rows.rows {
            let cxs: Vec<(String, f64)> = r
                .contacts
                .iter()
                .filter_map(|c| {
                    let k = contact_place_key.get(&c.name)?;
                    Some((k.clone(), *at_nm.get(k)?))
                })
                .collect();
            // A contact on the axis is its own mirror image; one off it is
            // the image of the first other contact off it whose midpoint
            // with it stands within 10 nm of the axis, never its own.
            let on_axis = |x: f64| (x - axis_val).abs() < 1.0;
            for (k1, x1) in &cxs {
                if sym_key.contains_key(k1) {
                    continue;
                }
                if on_axis(*x1) {
                    sym_key.insert(k1.clone(), k1.clone());
                    continue;
                }
                for (k2, x2) in &cxs {
                    if k2 != k1 && !on_axis(*x2) && ((x1 + x2) * 0.5 - axis_val).abs() < 10.0 {
                        sym_key.insert(k1.clone(), k2.clone());
                        sym_key.insert(k2.clone(), k1.clone());
                        break;
                    }
                }
            }
        }
    }

    let mut frame_sep_pairs: Vec<(String, String)> = Vec::new();
    if multi_frame {
        for pair in frame_order.windows(2) {
            let ra = pair[0]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:R"))
                .filter(|k| at_nm.contains_key(k))
                .max_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            let rb = pair[1]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:L"))
                .filter(|k| at_nm.contains_key(k))
                .min_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            if let (Some(ka), Some(kb)) = (ra, rb) {
                frame_sep_pairs.push((ka, kb));
            }
        }
    }

    // The places, solved exactly (logical/order.rs): the hard constraints
    // in Logical units, each a left of b by a gap, and what each says.
    let contact_key_set: BTreeSet<&str> = contact_place_key.values().map(String::as_str).collect();
    let symmetric = centre_nm.is_some();
    let gap_of: fn(&str) -> f64 = if symmetric {
        order::logical_gap
    } else {
        order::logical_gap_flat
    };
    let mut hard: Vec<order::Constraint> = Vec::new();
    fn push_hard(
        hard: &mut Vec<order::Constraint>,
        at_nm: &BTreeMap<String, f64>,
        a: &str,
        b: &str,
        gap: f64,
        what: String,
    ) {
        if a != b && at_nm.contains_key(a) && at_nm.contains_key(b) {
            hard.push(order::Constraint {
                a: a.to_owned(),
                b: b.to_owned(),
                gap,
                what,
            });
        }
    }
    // The routing's orders.
    for e in edges_x {
        push_hard(
            &mut hard,
            at_nm,
            &e.a,
            &e.b,
            gap_of(e.kind),
            format!("`{}` left of `{}` ({})", e.a, e.b, e.label),
        );
    }
    for r in &rows.rows {
        let rkind = row_kinds.get(&r.name).copied().unwrap_or(RowKind::Unknown);
        let pitch = match rkind {
            RowKind::Instances if symmetric => CELL_CONTACT_PITCH,
            RowKind::CapacitorUnits => CAP_UNIT_PITCH,
            _ => CONTACT_PITCH,
        };
        // Its contacts in the order in which they stand, a contact at one
        // place with its neighbour at one Logical x.
        let mut cs: Vec<(f64, &str, &str)> = r
            .contacts
            .iter()
            .filter_map(|c| {
                let k = contact_place_key.get(&c.name)?;
                let ci = contacts_i.get(&c.name)?;
                at_nm.contains_key(k).then(|| {
                    (
                        (ci.rect[0] + ci.rect[2]) as f64 * 0.5,
                        k.as_str(),
                        c.name.as_str(),
                    )
                })
            })
            .collect();
        cs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        for w in cs.windows(2) {
            let ((xa, ka, na), (xb, kb, nb)) = (w[0], w[1]);
            if xb - xa > 2.0 {
                push_hard(
                    &mut hard,
                    at_nm,
                    ka,
                    kb,
                    pitch,
                    format!(
                        "row `{}`'s contacts `{na}` and `{nb}` in the order in which they stand",
                        r.name
                    ),
                );
            } else if rkind == RowKind::Transistors {
                // A transistor row's contacts at one place are one; a
                // passive's terminals may stand one above the other.
                let what = format!("row `{}`'s contacts `{na}` and `{nb}` at one place", r.name);
                push_hard(&mut hard, at_nm, ka, kb, 0.0, what.clone());
                push_hard(&mut hard, at_nm, kb, ka, 0.0, what);
            }
        }
        let lk = format!("row.{}:L", r.name);
        let rk = format!("row.{}:R", r.name);
        let (first, last) = (cs.first().map(|c| c.1), cs.last().map(|c| c.1));
        let pad = if !symmetric && rkind == RowKind::CapacitorUnits {
            18.0
        } else {
            16.0
        };
        // Its ends beyond its contacts: without an axis both, with one the
        // end that stands outward (on the axis's side of its estimate).
        let left_end = !symmetric || at_nm.get(&lk).is_some_and(|&x| x <= axis_val + 1.0);
        let right_end = !symmetric || at_nm.get(&rk).is_some_and(|&x| x >= axis_val - 1.0);
        if let Some(first) = first
            && left_end
        {
            push_hard(
                &mut hard,
                at_nm,
                &lk,
                first,
                pad,
                format!("row `{}`'s left end before its contacts", r.name),
            );
        }
        if let Some(last) = last
            && right_end
        {
            push_hard(
                &mut hard,
                at_nm,
                last,
                &rk,
                pad,
                format!("row `{}`'s right end after its contacts", r.name),
            );
        }
        if symmetric {
            let width = match rkind {
                RowKind::Capacitors => 132.0,
                RowKind::Resistors => 64.0,
                _ => 0.0,
            };
            if width > 0.0 {
                push_hard(
                    &mut hard,
                    at_nm,
                    &lk,
                    &rk,
                    width,
                    format!("row `{}`'s width", r.name),
                );
            }
        }
    }
    if symmetric {
        for (ka, kb) in &frame_sep_pairs {
            push_hard(
                &mut hard,
                at_nm,
                ka,
                kb,
                FRAME_SEP,
                format!("frames apart, `{ka}` before `{kb}`"),
            );
        }
    }

    // Placed child interface boundaries participating directly in parent X
    // coordinates: shared attachments reuse the parent's `across` place keys,
    // edge features stay ordered with readable spacing, disjoint supports stay
    // distinct, parent-promised axis coincidences are hard equalities, and
    // incidental equal coordinates remain free to separate.
    let mut child_fixed_keys: BTreeSet<String> = BTreeSet::new();
    let mut child_feature_keys: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut child_promised_landmarks: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut promised_x_key_map: BTreeMap<String, String> = BTreeMap::new();
    let mut child_promised_pairs: Vec<(String, String, String)> = Vec::new();

    if !children.is_empty() {
        // Identify vertical landmarks participating in hard parent-promised
        // axis coincidences up front: only those landmarks enter `order::place`
        // directly; free vertical landmarks are mapped afterward through each
        // child's finalized site-anchored `PiecewiseMonotoneMap`.
        for ch in *children {
            for p in &ch.promised_axes {
                if p.axis == "vertical" {
                    record_promised_landmark(&p.first, &mut child_promised_landmarks);
                    record_promised_landmark(&p.second, &mut child_promised_landmarks);
                }
            }
        }

        let mut by_row: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (ci_idx, ch) in children.iter().enumerate() {
            by_row.entry(ch.row.as_str()).or_default().push(ci_idx);
            let cl = format!("child.{}:L", ch.instance);
            let cr = format!("child.{}:R", ch.instance);
            at_nm.insert(cl.clone(), ch.outline_nm[0] as f64);
            at_nm.insert(cr.clone(), ch.outline_nm[2] as f64);
            child_fixed_keys.insert(cl.clone());
            child_fixed_keys.insert(cr.clone());
            if symmetric
                && (((ch.outline_nm[0] + ch.outline_nm[2]) as f64 * 0.5) - axis_val).abs() < 10.0
            {
                sym_key.insert(cl.clone(), cr.clone());
                sym_key.insert(cr.clone(), cl.clone());
            }
            for f in &ch.features {
                if f.is_horizontal_landmark {
                    continue;
                }
                if f.is_vertical_landmark {
                    let is_promised = child_promised_landmarks
                        .get(&ch.instance)
                        .is_some_and(|lms| lms.contains(&f.landmark));
                    if is_promised {
                        let key = format!("child.{}:lm:{}", ch.instance, f.landmark);
                        let est = f.landmark_qnm.unwrap_or(0) as f64 / 4.0;
                        at_nm.insert(key.clone(), est);
                        promised_x_key_map.insert(key.clone(), key.clone());
                        child_feature_keys.insert((ch.instance.clone(), f.id.clone()), vec![key]);
                    }
                } else {
                    let mut pks: Vec<String> = Vec::new();
                    for cname in &f.attached_contacts {
                        if let Some(pk) = contact_place_key.get(cname)
                            && at_nm.contains_key(pk)
                            && !pks.contains(pk)
                        {
                            pks.push(pk.clone());
                        }
                    }
                    if !pks.is_empty() {
                        if pks.len() == 1 {
                            promised_x_key_map.insert(
                                format!("child.{}:site:{}:{}", ch.instance, f.port, f.site_key),
                                pks[0].clone(),
                            );
                        }
                        child_feature_keys.insert((ch.instance.clone(), f.id.clone()), pks);
                    } else if !f.spans_x {
                        let key = format!("child.{}:{}", ch.instance, f.id);
                        let est = (f.rect_nm[0] + f.rect_nm[2]) as f64 * 0.5;
                        at_nm.insert(key.clone(), est);
                        promised_x_key_map.insert(
                            format!("child.{}:site:{}:{}", ch.instance, f.port, f.site_key),
                            key.clone(),
                        );
                        child_feature_keys.insert((ch.instance.clone(), f.id.clone()), vec![key]);
                    }
                }
            }
        }

        // Mirror pairs between distinct sibling children in the same row.
        if symmetric {
            for indices in by_row.values() {
                for &ia in indices {
                    for &ib in indices {
                        if ib <= ia {
                            continue;
                        }
                        let ca = &children[ia];
                        let cb = &children[ib];
                        if (((ca.outline_nm[0] + cb.outline_nm[2]) as f64 * 0.5) - axis_val).abs()
                            < 10.0
                            && (((ca.outline_nm[2] + cb.outline_nm[0]) as f64 * 0.5) - axis_val)
                                .abs()
                                < 10.0
                        {
                            let al = format!("child.{}:L", ca.instance);
                            let ar = format!("child.{}:R", ca.instance);
                            let bl = format!("child.{}:L", cb.instance);
                            let br = format!("child.{}:R", cb.instance);
                            sym_key.insert(al.clone(), br.clone());
                            sym_key.insert(br, al);
                            sym_key.insert(ar.clone(), bl.clone());
                            sym_key.insert(bl, ar);
                        }
                    }
                }
            }
        }

        // Collect hard parent-promised vertical axis coincidences.
        let mut promised_on_axis: BTreeSet<String> = BTreeSet::new();
        for ch in *children {
            for p in &ch.promised_axes {
                if p.axis != "vertical" {
                    continue;
                }
                if p.first == "parent:axis" || p.second == "parent:axis" {
                    let other = if p.first == "parent:axis" {
                        &p.second
                    } else {
                        &p.first
                    };
                    if let Some(k) = promised_x_key_map.get(other) {
                        promised_on_axis.insert(k.clone());
                        if symmetric {
                            sym_key.insert(k.clone(), k.clone());
                        }
                        child_promised_pairs.push((
                            "parent:axis".to_owned(),
                            other.clone(),
                            p.reason.clone(),
                        ));
                    }
                } else if let (Some(ka), Some(kb)) = (
                    promised_x_key_map.get(&p.first),
                    promised_x_key_map.get(&p.second),
                ) {
                    if ka != kb {
                        push_hard(&mut hard, at_nm, ka, kb, 0.0, p.reason.clone());
                        push_hard(&mut hard, at_nm, kb, ka, 0.0, p.reason.clone());
                    }
                    child_promised_pairs.push((
                        p.first.clone(),
                        p.second.clone(),
                        p.reason.clone(),
                    ));
                }
            }
        }
        for k in promised_on_axis {
            child_fixed_keys.insert(k);
        }

        // Row containment and sibling child separation.
        for (rname, mut indices) in by_row {
            indices.sort_by(|&a, &b| {
                children[a].outline_nm[0]
                    .cmp(&children[b].outline_nm[0])
                    .then_with(|| children[a].instance.cmp(&children[b].instance))
            });
            let row_l = format!("row.{rname}:L");
            let row_r = format!("row.{rname}:R");
            for &idx in &indices {
                let ch = &children[idx];
                let cl = format!("child.{}:L", ch.instance);
                let cr = format!("child.{}:R", ch.instance);
                push_hard(
                    &mut hard,
                    at_nm,
                    &row_l,
                    &cl,
                    0.0,
                    format!("child `{}` inside row `{rname}` left end", ch.instance),
                );
                push_hard(
                    &mut hard,
                    at_nm,
                    &cr,
                    &row_r,
                    0.0,
                    format!("child `{}` inside row `{rname}` right end", ch.instance),
                );
                push_hard(
                    &mut hard,
                    at_nm,
                    &cl,
                    &cr,
                    24.0,
                    format!("child `{}` minimum readable width", ch.instance),
                );
            }
            for pair in indices.windows(2) {
                let prev = &children[pair[0]];
                let next = &children[pair[1]];
                let prev_r = format!("child.{}:R", prev.instance);
                let next_l = format!("child.{}:L", next.instance);
                let gap = if next.outline_nm[0] <= prev.outline_nm[2] {
                    0.0
                } else {
                    CHILD_SIBLING_GAP
                };
                push_hard(
                    &mut hard,
                    at_nm,
                    &prev_r,
                    &next_l,
                    gap,
                    format!(
                        "child `{}` left of sibling `{}` in row `{rname}`",
                        prev.instance, next.instance
                    ),
                );
            }
        }

        // Per-child feature containment, edge feature order, and disjoint
        // support separation (while letting incidental equal coordinates stay
        // unconstrained so they may separate cleanly).
        for ch in *children {
            let cl = format!("child.{}:L", ch.instance);
            let cr = format!("child.{}:R", ch.instance);
            let mut ordered: Vec<(f64, [i64; 4], String, String, bool)> = Vec::new();
            for f in &ch.features {
                let Some(pks) = child_feature_keys.get(&(ch.instance.clone(), f.id.clone())) else {
                    continue;
                };
                for pk in pks {
                    let pad_l = if f.on_left && !f.on_right {
                        0.0
                    } else {
                        CHILD_EDGE_PAD
                    };
                    let pad_r = if f.on_right && !f.on_left {
                        0.0
                    } else {
                        CHILD_EDGE_PAD
                    };
                    push_hard(
                        &mut hard,
                        at_nm,
                        &cl,
                        pk,
                        pad_l,
                        format!(
                            "child `{}` feature `{}` inside left edge",
                            ch.instance, f.id
                        ),
                    );
                    push_hard(
                        &mut hard,
                        at_nm,
                        pk,
                        &cr,
                        pad_r,
                        format!(
                            "child `{}` feature `{}` inside right edge",
                            ch.instance, f.id
                        ),
                    );
                }
                if pks.len() == 1 {
                    let est = if f.is_vertical_landmark {
                        f.landmark_qnm.unwrap_or(0) as f64 / 4.0
                    } else {
                        (f.rect_nm[0] + f.rect_nm[2]) as f64 * 0.5
                    };
                    ordered.push((
                        est,
                        f.rect_nm,
                        pks[0].clone(),
                        f.id.clone(),
                        f.is_vertical_landmark,
                    ));
                }
            }
            ordered.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.3.cmp(&b.3)));
            // Group features sharing the same physical X (within 2 nm) so
            // incidental equal-X features stay unconstrained against each other
            // while every feature in one group stays left of every feature in
            // the next group.
            let mut groups: Vec<Vec<usize>> = Vec::new();
            for idx in 0..ordered.len() {
                if let Some(last) = groups.last_mut()
                    && ordered[idx].0 - ordered[last[0]].0 <= 2.0
                {
                    last.push(idx);
                } else {
                    groups.push(vec![idx]);
                }
            }
            for pair in groups.windows(2) {
                for &ia in &pair[0] {
                    let (xa, ra, ref ka, ref ida, lm_a) = ordered[ia];
                    for &ib in &pair[1] {
                        let (xb, rb, ref kb, ref idb, lm_b) = ordered[ib];
                        if ka == kb || xb - xa <= 2.0 {
                            continue;
                        }
                        let disjoint_x = lm_a || lm_b || ra[2] <= rb[0];
                        let gap = if disjoint_x { CHILD_FEATURE_GAP } else { 0.0 };
                        push_hard(
                            &mut hard,
                            at_nm,
                            ka,
                            kb,
                            gap,
                            format!("child `{}` feature `{ida}` left of `{idb}`", ch.instance),
                        );
                    }
                }
            }
        }
    }
    // Every place that the layout fixes, which `order::place` keeps in the
    // order in which it stands.
    let fixed: BTreeSet<String> = fixed_x
        .keys()
        .chain(ends_nm.keys())
        .chain(child_fixed_keys.iter())
        .map(String::as_str)
        .chain(contact_key_set.iter().copied())
        .filter(|k| at_nm.contains_key(*k))
        .map(str::to_owned)
        .collect();
    let keys: Vec<String> = at_nm.keys().cloned().collect();
    let columns: BTreeSet<String> = col_of_place.keys().cloned().collect();
    let base = |k: &str| -> f64 {
        if !symmetric {
            0.0
        } else if col_of_place.contains_key(k) || contact_key_set.contains(k) {
            15.0
        } else {
            10.0
        }
    };
    let no_mates = BTreeMap::new();
    let placed = order::place(&order::Problem {
        keys: &keys,
        est: at_nm,
        axis: centre_nm,
        mates: if symmetric { &sym_key } else { &no_mates },
        fixed: &fixed,
        hard: &hard,
        columns: &columns,
        col_pitch: COL_PITCH,
        base: &base,
    });
    let conflicts = placed.conflicts;
    let mut log_x = placed.x;
    if !symmetric {
        // Centred, as the cell's middle.
        let lo = log_x.values().copied().fold(f64::INFINITY, f64::min);
        let hi = log_x.values().copied().fold(f64::NEG_INFINITY, f64::max);
        if lo.is_finite() {
            let mid = (lo + hi) * 0.5;
            for v in log_x.values_mut() {
                *v -= mid;
            }
        }
    }

    let x_of = |key: &str| -> f64 { log_x.get(key).copied().unwrap_or(0.0) };

    // Logical cell box covering all rows and columns.
    let mut cell_x0 = f64::INFINITY;
    let mut cell_x1 = f64::NEG_INFINITY;
    let mut cell_y0 = 0.0_f64;
    let mut cell_y1 = f64::NEG_INFINITY;
    for r in &rows.rows {
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        cell_x0 = cell_x0.min(lx0);
        cell_x1 = cell_x1.max(lx1);
        if let Some(&(y0, y1)) = band_y.get(&r.name) {
            cell_y0 = cell_y0.min(y0);
            cell_y1 = cell_y1.max(y1);
        }
    }
    for c in raw_cols {
        let cx = x_of(&c.place);
        cell_x0 = cell_x0.min(cx);
        cell_x1 = cell_x1.max(cx);
    }
    for &(y0, y1) in band_y.values() {
        cell_y0 = cell_y0.min(y0);
        cell_y1 = cell_y1.max(y1);
    }
    if !cell_x0.is_finite() {
        cell_x0 = -100.0;
        cell_x1 = 100.0;
    }
    if !cell_y1.is_finite() {
        cell_y1 = 100.0;
    }
    let cell_box = [cell_x0 - 12.0, cell_y0 - 8.0, cell_x1 + 12.0, cell_y1 + 8.0];
    XPlacement {
        contact_place_key,
        sym_key,
        log_x,
        cell_box,
        conflicts,
        child_feature_keys,
        child_promised_landmarks,
        child_promised_pairs,
        promised_x_key_map,
    }
}

fn record_promised_landmark(key: &str, out: &mut BTreeMap<String, BTreeSet<String>>) {
    if let Some(rest) = key.strip_prefix("child.")
        && let Some((inst, lm)) = rest.split_once(":lm:")
    {
        out.entry(inst.to_owned())
            .or_default()
            .insert(lm.to_owned());
    }
}

pub(super) fn assign_nodes_and_contacts(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &XConstraints,
    tracks: &TracksData,
    y: &YPlacement,
    x: &XPlacement,
) -> (LogicalLayout, BTreeMap<String, Vec<(f64, f64)>>) {
    let PlaceInput {
        rows,
        row_kinds,
        contacts_i,
        row_env_nm,
        node_by_name,
        node_names,
        ..
    } = input;
    let Equivalences {
        across, upright, ..
    } = eq;
    let centre_nm = xcon.centre_nm;
    let on_track = &tracks.on_track;
    let band_y = &y.band_y;
    let y_in_row = |rname: &str, y_nm: f64| y.y_in_row(input, rname, y_nm);
    let contact_place_key = &x.contact_place_key;
    let cell_box = x.cell_box;
    let x_of = |key: &str| x.x_of(key);
    // 7. Assign logical `(x, y)` to every graph node and contact!
    let mut out = LogicalLayout {
        cell_box,
        axis_x: centre_nm.map(|_| 0.0),
        centre_nm,
        ..Default::default()
    };

    // Row piecewise-linear X anchors & contacts.
    let mut row_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for r in &rows.rows {
        let env = row_env_nm[&r.name];
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        let is_cells = row_kinds.get(&r.name) == Some(&RowKind::Instances);
        let mut pts = vec![(env[0] as f64, lx0), (env[2] as f64, lx1)];
        for c in &r.contacts {
            let Some(ci) = contacts_i.get(&c.name) else {
                continue;
            };
            if is_cells && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
                continue;
            }
            if let Some(pk) = contact_place_key.get(&c.name) {
                pts.push(((ci.rect[0] + ci.rect[2]) as f64 * 0.5, x_of(pk)));
            }
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut dedup: Vec<(f64, f64)> = Vec::new();
        for p in pts {
            if dedup.last().is_none_or(|prev| (p.0 - prev.0).abs() > 2.0) {
                dedup.push(p);
            }
        }
        row_anchors.insert(r.name.clone(), dedup);
    }

    let map_x_in_row = |rname: &str, px_nm: f64| -> f64 {
        let Some(anc) = row_anchors.get(rname) else {
            return 0.0;
        };
        if anc.is_empty() {
            return 0.0;
        }
        if px_nm <= anc[0].0 {
            return anc[0].1;
        }
        if px_nm >= anc[anc.len() - 1].0 {
            return anc[anc.len() - 1].1;
        }
        for pair in anc.windows(2) {
            if pair[0].0 <= px_nm && px_nm <= pair[1].0 {
                let u = if pair[1].0 > pair[0].0 {
                    (px_nm - pair[0].0) / (pair[1].0 - pair[0].0)
                } else {
                    0.5
                };
                return pair[0].1 + u * (pair[1].1 - pair[0].1);
            }
        }
        anc[anc.len() - 1].1
    };

    for (cname, ci) in contacts_i {
        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
        let (ry0, ry1) = band_y.get(&ci.row).copied().unwrap_or((0.0, 40.0));
        if ci.kind == Some(contact::Kind::RAIL) && rkind == RowKind::Taps {
            let lx0 = x_of(&format!("row.{}:L", ci.row));
            let lx1 = x_of(&format!("row.{}:R", ci.row));
            let cy = (ry0 + ry1) * 0.5;
            out.contacts
                .insert(cname.clone(), [lx0, cy - 5.0, lx1, cy + 5.0]);
            continue;
        }
        let ly0 = y_in_row(&ci.row, ci.rect[1] as f64);
        let ly1 = y_in_row(&ci.row, ci.rect[3] as f64);
        let env = row_env_nm[&ci.row];
        if rkind == RowKind::Instances && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            let cy = (ly0 + ly1) * 0.5;
            let hh = ((ly1 - ly0) * 0.5).max(3.0);
            out.contacts
                .insert(cname.clone(), [lx0, cy - hh, lx1, cy + hh]);
        } else if rkind == RowKind::Capacitors || rkind == RowKind::Resistors {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            out.contacts.insert(
                cname.clone(),
                [
                    lx0.min(lx1 - 4.0),
                    ly0.min(ly1 - 4.0),
                    lx1.max(lx0 + 4.0),
                    ly1.max(ly0 + 4.0),
                ],
            );
        } else {
            let cx = contact_place_key
                .get(cname)
                .map(|k| x_of(k))
                .unwrap_or_else(|| map_x_in_row(&ci.row, (ci.rect[0] + ci.rect[2]) as f64 * 0.5));
            let h = (ly1 - ly0).max(5.0);
            let cy = (ly0 + ly1) * 0.5;
            out.contacts.insert(
                cname.clone(),
                [cx - 3.0, cy - h * 0.5, cx + 3.0, cy + h * 0.5],
            );
        }
    }

    // How far the contacts keep their rows: each row's adjacent contacts at
    // distinct places in the order in which they stand, and each at the
    // Logical x that its row's mapping gives where it stands.
    for r in &rows.rows {
        let mut cs: Vec<(f64, f64)> = r
            .contacts
            .iter()
            .filter_map(|c| {
                let ci = contacts_i.get(&c.name)?;
                let k = contact_place_key.get(&c.name)?;
                if ci.kind == Some(contact::Kind::RAIL)
                    || row_kinds.get(&ci.row).copied() != Some(RowKind::Transistors)
                {
                    return None;
                }
                Some(((ci.rect[0] + ci.rect[2]) as f64 * 0.5, x_of(k)))
            })
            .collect();
        cs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        for w in cs.windows(2) {
            if w[1].0 - w[0].0 > 2.0 {
                out.contact_pairs += 1;
                if w[1].1 < w[0].1 - 0.5 {
                    out.contacts_reversed += 1;
                }
            }
        }
        for &(px, lx) in &cs {
            if (map_x_in_row(&r.name, px) - lx).abs() > 0.5 {
                out.contacts_off_mapping += 1;
            }
        }
    }

    // Graph node logical (x, y).
    let node_y_lookup = |name: &str| -> Option<f64> {
        let u = upright.find_ro(name);
        if let Some(tr) = on_track.get(&u)
            && let Some(&(y0, y1)) = band_y.get(tr)
        {
            return Some((y0 + y1) * 0.5);
        }
        if let Some(kind) = node_by_name.get(name) {
            match kind {
                node::Kind::Boundary(b) => match b.side.as_known() {
                    Some(boundary::Side::TOP) => return Some(cell_box[3]),
                    Some(boundary::Side::BOTTOM) => return Some(cell_box[1]),
                    _ => {}
                },
                node::Kind::Pin(p) => {
                    if let Some(ci) = contacts_i.get(&p.source) {
                        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
                        if ci.kind == Some(contact::Kind::RAIL)
                            && rkind == RowKind::Taps
                            && let Some(&(y0, y1)) = band_y.get(&ci.row)
                        {
                            return Some((y0 + y1) * 0.5);
                        }
                        return Some(
                            (y_in_row(&ci.row, ci.rect[1] as f64)
                                + y_in_row(&ci.row, ci.rect[3] as f64))
                                * 0.5,
                        );
                    }
                }
                _ => {}
            }
        }
        None
    };

    // Map every upright equivalence class to its logical Y.
    let mut u_to_y: BTreeMap<String, f64> = BTreeMap::new();
    for name in node_names {
        let u = upright.find_ro(name);
        if !u_to_y.contains_key(&u)
            && let Some(y) = node_y_lookup(name)
        {
            u_to_y.insert(u, y);
        }
    }
    let fallback_y = (cell_box[1] + cell_box[3]) * 0.5;
    for (&name, kind) in node_by_name {
        let x = match kind {
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::LEFT) => {
                cell_box[0]
            }
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::RIGHT) => {
                cell_box[2]
            }
            _ => x_of(&across.find_ro(name)),
        };
        let y = node_y_lookup(name)
            .or_else(|| u_to_y.get(&upright.find_ro(name)).copied())
            .unwrap_or(fallback_y);
        out.nodes.insert(name.to_owned(), (x, y));
    }

    // Assemble solved LogicalChildLayout for each placed child interface
    // boundary in four stages:
    // A. Compute per-child X boxes, discover attached wire/track Y extents, and
    //    determine each child's expanded outline bounds.
    // B. Build one shared finalized `PiecewiseMonotoneMap` per row (reconciling
    //    cross-row horizontal `promised_axes` when needed) so aligned siblings
    //    share consistent vertical landmark and unattached partial-Y extents.
    // C. Finalize every child's site boxes, horizontal landmarks (via the
    //    row's Y map), and vertical landmarks (preserving solved LP coordinates
    //    for promised landmarks while mapping free landmarks via the child's
    //    finalized site-anchored X map).
    // D. Record any unpreserved geometric relations against the finalized boxes
    //    and landmark coordinates.
    struct SiteDraft<'a> {
        feature: &'a super::ChildFeatureInput,
        fx0: f64,
        fx1: f64,
        attached_y_range: Option<(f64, f64)>,
        has_track_y_attachment: bool,
    }
    struct ChildDraft<'a> {
        child: &'a super::ChildPlacementInput,
        l_outline: [f64; 4],
        sites: Vec<SiteDraft<'a>>,
    }

    // Stage A: per-child X geometry and attachment-expanded outline bounds.
    let mut drafts: Vec<ChildDraft<'_>> = Vec::with_capacity(input.children.len());
    let mut row_child_indices: BTreeMap<&str, Vec<usize>> = BTreeMap::new();

    for (ci_idx, ch) in input.children.iter().enumerate() {
        row_child_indices
            .entry(ch.row.as_str())
            .or_default()
            .push(ci_idx);
        let cl = x_of(&format!("child.{}:L", ch.instance));
        let cr = x_of(&format!("child.{}:R", ch.instance));
        let ly0 = y_in_row(&ch.row, ch.outline_nm[1] as f64);
        let ly1 = y_in_row(&ch.row, ch.outline_nm[3] as f64);
        let mut l_outline = [cl.min(cr), ly0.min(ly1), cl.max(cr), ly0.max(ly1)];
        let mut sites: Vec<SiteDraft<'_>> = Vec::new();

        for f in &ch.features {
            if f.is_vertical_landmark || f.is_horizontal_landmark {
                continue;
            }

            let mut attached_node_ys: Vec<f64> = Vec::new();
            let mut attached_node_xs: Vec<f64> = Vec::new();
            let mut has_track_y_attachment = false;
            for cname in &f.attached_contacts {
                for (&nname, kind) in node_by_name {
                    if let node::Kind::Pin(pin) = kind
                        && pin.source == *cname
                        && let Some(&(nx, ny)) = out.nodes.get(nname)
                    {
                        attached_node_xs.push(nx);
                        attached_node_ys.push(ny);
                        if on_track.contains_key(&upright.find_ro(nname)) {
                            has_track_y_attachment = true;
                        }
                    }
                }
            }

            let attached_y_range = if !attached_node_ys.is_empty() {
                let min_ny = attached_node_ys
                    .iter()
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                let max_ny = attached_node_ys
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
                l_outline[1] = l_outline[1].min(min_ny - 3.0);
                l_outline[3] = l_outline[3].max(max_ny + 3.0);
                Some((min_ny, max_ny))
            } else {
                None
            };

            let (mut fx0, mut fx1) = if f.spans_x {
                (l_outline[0], l_outline[2])
            } else if !attached_node_xs.is_empty() {
                let min_nx = attached_node_xs
                    .iter()
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                let max_nx = attached_node_xs
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
                let mut x0 = min_nx - 3.5;
                let mut x1 = max_nx + 3.5;
                if min_nx >= l_outline[0] && x0 < l_outline[0] {
                    x0 = l_outline[0];
                }
                if max_nx <= l_outline[2] && x1 > l_outline[2] {
                    x1 = l_outline[2];
                }
                if x1 - x0 < 5.0 {
                    let mid = (min_nx + max_nx) * 0.5;
                    x0 = (mid - 2.5).max(l_outline[0]);
                    x1 = (x0 + 5.0).min(l_outline[2]);
                    if x1 - x0 < 5.0 {
                        x0 = min_nx - 2.5;
                        x1 = max_nx + 2.5;
                    }
                }
                (x0, x1)
            } else if let Some(pks) = x
                .child_feature_keys
                .get(&(ch.instance.clone(), f.id.clone()))
                && !pks.is_empty()
            {
                let min_x = pks.iter().map(|k| x_of(k)).fold(f64::INFINITY, f64::min);
                let max_x = pks
                    .iter()
                    .map(|k| x_of(k))
                    .fold(f64::NEG_INFINITY, f64::max);
                if f.on_left && !f.on_right {
                    (l_outline[0], (max_x + 4.0).max(l_outline[0] + 6.0))
                } else if f.on_right && !f.on_left {
                    ((min_x - 4.0).min(l_outline[2] - 6.0), l_outline[2])
                } else {
                    (min_x - 3.5, max_x + 3.5)
                }
            } else {
                let lx0 = map_x_in_row(&ch.row, f.rect_nm[0] as f64);
                let lx1 = map_x_in_row(&ch.row, f.rect_nm[2] as f64);
                if lx1 - lx0 >= 5.0 {
                    (lx0, lx1)
                } else {
                    let mid = (lx0 + lx1) * 0.5;
                    (mid - 3.0, mid + 3.0)
                }
            };
            if f.spans_x && !attached_node_xs.is_empty() {
                let min_nx = attached_node_xs
                    .iter()
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                let max_nx = attached_node_xs
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
                fx0 = fx0.min(min_nx - 3.5);
                fx1 = fx1.max(max_nx + 3.5);
            }
            let (fx0, fx1) = (fx0.min(fx1), fx0.max(fx1));
            l_outline[0] = l_outline[0].min(fx0);
            l_outline[2] = l_outline[2].max(fx1);

            sites.push(SiteDraft {
                feature: f,
                fx0,
                fx1,
                attached_y_range,
                has_track_y_attachment,
            });
        }

        drafts.push(ChildDraft {
            child: ch,
            l_outline,
            sites,
        });
    }

    // Stage B: build one shared finalized vertical `PiecewiseMonotoneMap` per
    // row from the row's finalized outline Y bounds and real attached partial-Y
    // / interior track anchors.
    struct RowYSpec {
        p_lo: f64,
        l_lo: f64,
        p_hi: f64,
        l_hi: f64,
        interior: Vec<(f64, f64)>,
        map: PiecewiseMonotoneMap,
    }
    let coalesce_pull = |pts: &mut Vec<(f64, f64)>, take_min: bool| -> Vec<(f64, f64)> {
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let mut out_pts: Vec<(f64, f64)> = Vec::new();
        for &(p, l) in pts.iter() {
            if let Some(last) = out_pts.last_mut()
                && p - last.0 <= PiecewiseMonotoneMap::PHYS_EPS
            {
                last.1 = if take_min {
                    last.1.min(l)
                } else {
                    last.1.max(l)
                };
            } else {
                out_pts.push((p, l));
            }
        }
        out_pts
    };

    let mut row_y_specs: BTreeMap<String, RowYSpec> = BTreeMap::new();
    for (&rname, indices) in &row_child_indices {
        let mut p_lo = f64::INFINITY;
        let mut p_hi = f64::NEG_INFINITY;
        let mut l_lo = f64::INFINITY;
        let mut l_hi = f64::NEG_INFINITY;
        for &idx in indices {
            let d = &drafts[idx];
            p_lo = p_lo.min(d.child.outline_nm[1] as f64);
            p_hi = p_hi.max(d.child.outline_nm[3] as f64);
            l_lo = l_lo.min(d.l_outline[1]);
            l_hi = l_hi.max(d.l_outline[3]);
        }
        let init_l_lo = y_in_row(rname, p_lo);
        let init_l_hi = y_in_row(rname, p_hi);
        let expanded_y = l_lo < init_l_lo - 1e-6 || l_hi > init_l_hi + 1e-6;
        let base_map = PiecewiseMonotoneMap::new(p_lo, l_lo, p_hi, l_hi, &[]);

        let mut bot_pulls: Vec<(f64, f64)> = Vec::new();
        let mut top_pulls: Vec<(f64, f64)> = Vec::new();
        let mut interior: Vec<(f64, f64)> = Vec::new();

        for &idx in indices {
            for s in &drafts[idx].sites {
                let f = s.feature;
                let Some((min_ny, max_ny)) = s.attached_y_range else {
                    continue;
                };
                if f.spans_y {
                    continue;
                }
                if f.on_top && !f.on_bottom {
                    let py_bot = f.rect_nm[1] as f64;
                    let ly_bot = min_ny - 3.0;
                    if ly_bot < base_map.map(py_bot) - 1e-6 {
                        bot_pulls.push((py_bot, ly_bot));
                    }
                } else if f.on_bottom && !f.on_top {
                    let py_top = f.rect_nm[3] as f64;
                    let ly_top = max_ny + 3.0;
                    if ly_top > base_map.map(py_top) + 1e-6 {
                        top_pulls.push((py_top, ly_top));
                    }
                } else if s.has_track_y_attachment || !expanded_y {
                    interior.push((f.rect_nm[1] as f64, min_ny - 3.0));
                    interior.push((f.rect_nm[3] as f64, max_ny + 3.0));
                }
            }
        }
        interior.extend(coalesce_pull(&mut bot_pulls, true));
        interior.extend(coalesce_pull(&mut top_pulls, false));

        let map = PiecewiseMonotoneMap::new(p_lo, l_lo, p_hi, l_hi, &interior);
        row_y_specs.insert(
            rname.to_owned(),
            RowYSpec {
                p_lo,
                l_lo,
                p_hi,
                l_hi,
                interior,
                map,
            },
        );
    }

    // Stage B2: reconcile cross-row horizontal `promised_axes` when asymmetric
    // vertical expansion across frames shifted aligned landmarks apart.
    if !y.child_promised_pairs.is_empty() {
        let mut h_uf = UnionFind::default();
        let mut h_keys: BTreeSet<String> = BTreeSet::new();
        for (a, b, _) in &y.child_promised_pairs {
            if let (Some((ra, _)), Some((rb, _))) =
                (y.promised_y_key_map.get(a), y.promised_y_key_map.get(b))
                && row_y_specs.contains_key(ra)
                && row_y_specs.contains_key(rb)
            {
                h_uf.join(a, b);
                h_keys.insert(a.clone());
                h_keys.insert(b.clone());
            }
        }
        let mut comps: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for k in h_keys {
            comps.entry(h_uf.find_ro(&k)).or_default().push(k);
        }
        let mut extra_row_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        for members in comps.values() {
            if members.len() < 2 {
                continue;
            }
            let mut cur_ys: Vec<f64> = Vec::with_capacity(members.len());
            let mut common_lo = f64::NEG_INFINITY;
            let mut common_hi = f64::INFINITY;
            for k in members {
                if let Some((r, py)) = y.promised_y_key_map.get(k)
                    && let Some(spec) = row_y_specs.get(r)
                {
                    cur_ys.push(spec.map.map(*py));
                    common_lo = common_lo.max(spec.l_lo);
                    common_hi = common_hi.min(spec.l_hi);
                }
            }
            let min_y = cur_ys.iter().copied().fold(f64::INFINITY, f64::min);
            let max_y = cur_ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if max_y - min_y > 1e-6 && common_hi > common_lo + 2.0 {
                let avg_y = cur_ys.iter().sum::<f64>() / cur_ys.len() as f64;
                let target_y = avg_y.clamp(common_lo + 1.0, common_hi - 1.0);
                for k in members {
                    if let Some((r, py)) = y.promised_y_key_map.get(k) {
                        extra_row_anchors
                            .entry(r.clone())
                            .or_default()
                            .push((*py, target_y));
                    }
                }
            }
        }
        for (rname, extras) in extra_row_anchors {
            if let Some(spec) = row_y_specs.get_mut(&rname) {
                spec.interior.extend(extras);
                spec.map = PiecewiseMonotoneMap::new(
                    spec.p_lo,
                    spec.l_lo,
                    spec.p_hi,
                    spec.l_hi,
                    &spec.interior,
                );
            }
        }
    }

    // Stage C: finalize every child's outline, site boxes, and horizontal &
    // vertical landmarks through the finalized piecewise-monotone maps.
    struct FinalizedChild<'a> {
        child: &'a super::ChildPlacementInput,
        l_outline: [f64; 4],
        feature_l_box: BTreeMap<String, [f64; 4]>,
        v_landmark_lx: BTreeMap<String, f64>,
        h_landmark_ly: BTreeMap<String, f64>,
        site_features: Vec<(&'a super::ChildFeatureInput, [f64; 4])>,
    }
    let mut finalized_children: Vec<FinalizedChild<'_>> = Vec::with_capacity(drafts.len());
    let mut finalized_promised_y: BTreeMap<String, f64> = BTreeMap::new();

    for d in &drafts {
        let ch = d.child;
        let row_y_map = &row_y_specs[&ch.row].map;
        let mapped_y0 = row_y_map.map(ch.outline_nm[1] as f64);
        let mapped_y1 = row_y_map.map(ch.outline_nm[3] as f64);
        let mut l_outline = [
            d.l_outline[0],
            mapped_y0.min(mapped_y1),
            d.l_outline[2],
            mapped_y0.max(mapped_y1),
        ];

        let mut feature_l_box: BTreeMap<String, [f64; 4]> = BTreeMap::new();
        let mut v_landmark_lx: BTreeMap<String, f64> = BTreeMap::new();
        let mut h_landmark_ly: BTreeMap<String, f64> = BTreeMap::new();
        let mut site_features: Vec<(&super::ChildFeatureInput, [f64; 4])> =
            Vec::with_capacity(d.sites.len());

        for s in &d.sites {
            let f = s.feature;
            let mapped_fy0 = row_y_map.map(f.rect_nm[1] as f64);
            let mapped_fy1 = row_y_map.map(f.rect_nm[3] as f64);
            let mut fy0 = mapped_fy0.min(mapped_fy1);
            let mut fy1 = mapped_fy0.max(mapped_fy1);
            if f.spans_y {
                fy0 = fy0.min(l_outline[1]);
                fy1 = fy1.max(l_outline[3]);
            }
            if let Some((min_ny, max_ny)) = s.attached_y_range {
                fy0 = fy0.min(min_ny - 3.0);
                fy1 = fy1.max(max_ny + 3.0);
            }
            if fy1 - fy0 < 5.0 {
                let mid = (fy0 + fy1) * 0.5;
                fy0 = mid - 2.5;
                fy1 = mid + 2.5;
                if l_outline[3] - l_outline[1] >= 5.0 {
                    if fy0 < l_outline[1] {
                        fy0 = l_outline[1];
                        fy1 = fy0 + 5.0;
                    } else if fy1 > l_outline[3] {
                        fy1 = l_outline[3];
                        fy0 = fy1 - 5.0;
                    }
                }
            }
            let lbox = [s.fx0, fy0.min(fy1), s.fx1, fy0.max(fy1)];
            site_features.push((f, lbox));
        }

        // Expand logical child outline to enclose every finalized site box and
        // any promised vertical landmarks, then re-sync full-span through-sites.
        for (_, lbox) in &site_features {
            l_outline[0] = l_outline[0].min(lbox[0]);
            l_outline[1] = l_outline[1].min(lbox[1]);
            l_outline[2] = l_outline[2].max(lbox[2]);
            l_outline[3] = l_outline[3].max(lbox[3]);
        }
        let promised_v_lms = x.child_promised_landmarks.get(&ch.instance);
        let mut x_interior_anchors: Vec<(f64, f64)> = Vec::new();
        for f in &ch.features {
            if f.is_vertical_landmark && promised_v_lms.is_some_and(|lms| lms.contains(&f.landmark))
            {
                let key = format!("child.{}:lm:{}", ch.instance, f.landmark);
                let lx = x_of(&key);
                l_outline[0] = l_outline[0].min(lx);
                l_outline[2] = l_outline[2].max(lx);
                v_landmark_lx.insert(f.landmark.clone(), lx);
                let px = f.landmark_qnm.unwrap_or(0) as f64 / 4.0;
                x_interior_anchors.push((px, lx));
            }
        }
        for (f, lbox) in &mut site_features {
            if f.spans_x {
                lbox[0] = lbox[0].min(l_outline[0]);
                lbox[2] = lbox[2].max(l_outline[2]);
            }
            if f.spans_y {
                lbox[1] = lbox[1].min(l_outline[1]);
                lbox[3] = lbox[3].max(l_outline[3]);
            }
            feature_l_box.insert(f.id.clone(), *lbox);
            finalized_promised_y.insert(
                format!("child.{}:site:{}:{}", ch.instance, f.port, f.site_key),
                (lbox[1] + lbox[3]) * 0.5,
            );
        }

        // Build per-child finalized X interpolator anchored at `p_outline`
        // left/right, finalized non-spanning site X centers, and any solved
        // promised vertical landmarks.
        let outline_w_nm = (ch.outline_nm[2] - ch.outline_nm[0]).max(1);
        for (f, lbox) in &site_features {
            if f.spans_x {
                continue;
            }
            let wide_edge_stub =
                (f.on_left || f.on_right) && (f.rect_nm[2] - f.rect_nm[0]) * 2 >= outline_w_nm;
            if wide_edge_stub {
                continue;
            }
            let px_mid = (f.rect_nm[0] + f.rect_nm[2]) as f64 * 0.5;
            let lx_mid = (lbox[0] + lbox[2]) * 0.5;
            x_interior_anchors.push((px_mid, lx_mid));
        }
        let child_x_map = PiecewiseMonotoneMap::new(
            ch.outline_nm[0] as f64,
            l_outline[0],
            ch.outline_nm[2] as f64,
            l_outline[2],
            &x_interior_anchors,
        );

        for f in &ch.features {
            if f.is_vertical_landmark {
                let lx = if let Some(&solved_lx) = v_landmark_lx.get(&f.landmark) {
                    solved_lx
                } else {
                    let px = f.landmark_qnm.unwrap_or(0) as f64 / 4.0;
                    let mapped_lx = child_x_map.map(px);
                    v_landmark_lx.insert(f.landmark.clone(), mapped_lx);
                    mapped_lx
                };
                feature_l_box.insert(f.id.clone(), [lx, l_outline[1], lx, l_outline[3]]);
            } else if f.is_horizontal_landmark {
                let py = f.landmark_qnm.unwrap_or(0) as f64 / 4.0;
                let ly = row_y_map.map(py).clamp(l_outline[1], l_outline[3]);
                h_landmark_ly.insert(f.landmark.clone(), ly);
                finalized_promised_y.insert(format!("child.{}:lm:{}", ch.instance, f.landmark), ly);
                feature_l_box.insert(f.id.clone(), [l_outline[0], ly, l_outline[2], ly]);
            }
        }

        finalized_children.push(FinalizedChild {
            child: ch,
            l_outline,
            feature_l_box,
            v_landmark_lx,
            h_landmark_ly,
            site_features,
        });
    }

    // Stage D: verify preserved geometric relations against finalized boxes
    // and landmark coordinates.
    for fc in finalized_children {
        let ch = fc.child;
        let l_outline = fc.l_outline;
        let site_features = fc.site_features;

        let mut unpreserved_relations: Vec<UnpreservedRelation> = Vec::new();
        for i in 0..site_features.len() {
            for j in (i + 1)..site_features.len() {
                let (fa, la) = site_features[i];
                let (fb, lb) = site_features[j];
                if fa.port == fb.port && fa.site_key == fb.site_key {
                    continue;
                }
                let phys_disjoint = fa.rect_nm[2] <= fb.rect_nm[0]
                    || fb.rect_nm[2] <= fa.rect_nm[0]
                    || fa.rect_nm[3] <= fb.rect_nm[1]
                    || fb.rect_nm[3] <= fa.rect_nm[1];
                let log_overlap = la[0] < lb[2] && la[2] > lb[0] && la[1] < lb[3] && la[3] > lb[1];
                if phys_disjoint && log_overlap {
                    let p_box = [
                        fa.rect_nm[0].min(fb.rect_nm[0]) as f64,
                        fa.rect_nm[1].min(fb.rect_nm[1]) as f64,
                        fa.rect_nm[2].max(fb.rect_nm[2]) as f64,
                        fa.rect_nm[3].max(fb.rect_nm[3]) as f64,
                    ];
                    let l_anchor = [
                        (la[0] + la[2] + lb[0] + lb[2]) * 0.25,
                        (la[1] + la[3] + lb[1] + lb[3]) * 0.25,
                    ];
                    unpreserved_relations.push(UnpreservedRelation {
                        kind: "false_join_avoided".to_owned(),
                        label: format!(
                            "Disjoint supports `{}` and `{}` overlap in Logical projection; inspect at physical scale.",
                            fa.id, fb.id
                        ),
                        p_box,
                        l_anchor,
                        feature_ids: vec![fa.id.clone(), fb.id.clone()],
                    });
                }
            }
        }
        let child_prefix = format!("child.{}:", ch.instance);
        for (a, b, reason) in &x.child_promised_pairs {
            if !a.starts_with(&child_prefix) && !b.starts_with(&child_prefix) {
                continue;
            }
            let xa = if a == "parent:axis" {
                Some(0.0)
            } else {
                x.promised_x_key_map.get(a).map(|k| x_of(k))
            };
            let xb = if b == "parent:axis" {
                Some(0.0)
            } else {
                x.promised_x_key_map.get(b).map(|k| x_of(k))
            };
            if let (Some(va), Some(vb)) = (xa, xb)
                && (va - vb).abs() > 0.5
            {
                unpreserved_relations.push(UnpreservedRelation {
                    kind: "collinearity_not_preserved".to_owned(),
                    label: format!(
                        "Promised alignment ({reason}) could not be kept collinear in Logical projection; inspect at physical scale."
                    ),
                    p_box: [
                        ch.outline_nm[0] as f64,
                        ch.outline_nm[1] as f64,
                        ch.outline_nm[2] as f64,
                        ch.outline_nm[3] as f64,
                    ],
                    l_anchor: [(va + vb) * 0.5, (l_outline[1] + l_outline[3]) * 0.5],
                    feature_ids: vec![a.clone(), b.clone()],
                });
            }
        }
        for (a, b, reason) in &y.child_promised_pairs {
            if !a.starts_with(&child_prefix) && !b.starts_with(&child_prefix) {
                continue;
            }
            let lookup_y = |key: &str| {
                finalized_promised_y.get(key).copied().or_else(|| {
                    y.promised_y_key_map.get(key).map(|(r, py)| {
                        row_y_specs
                            .get(r)
                            .map_or_else(|| y_in_row(r, *py), |spec| spec.map.map(*py))
                    })
                })
            };
            let ya = lookup_y(a);
            let yb = lookup_y(b);
            if let (Some(va), Some(vb)) = (ya, yb)
                && (va - vb).abs() > 0.5
            {
                unpreserved_relations.push(UnpreservedRelation {
                    kind: "collinearity_not_preserved".to_owned(),
                    label: format!(
                        "Promised horizontal alignment ({reason}) could not be kept collinear in Logical projection; inspect at physical scale."
                    ),
                    p_box: [
                        ch.outline_nm[0] as f64,
                        ch.outline_nm[1] as f64,
                        ch.outline_nm[2] as f64,
                        ch.outline_nm[3] as f64,
                    ],
                    l_anchor: [(l_outline[0] + l_outline[2]) * 0.5, (va + vb) * 0.5],
                    feature_ids: vec![a.clone(), b.clone()],
                });
            }
        }
        if x.conflicts.iter().any(|c| c.contains(&ch.instance)) {
            unpreserved_relations.push(UnpreservedRelation {
                kind: "order_conflict".to_owned(),
                label: format!(
                    "Logical X order conflict involving `{}`; inspect boundary at physical scale.",
                    ch.instance
                ),
                p_box: [
                    ch.outline_nm[0] as f64,
                    ch.outline_nm[1] as f64,
                    ch.outline_nm[2] as f64,
                    ch.outline_nm[3] as f64,
                ],
                l_anchor: [
                    (l_outline[0] + l_outline[2]) * 0.5,
                    (l_outline[1] + l_outline[3]) * 0.5,
                ],
                feature_ids: Vec::new(),
            });
        }

        let mut promised_coincident_landmarks = x
            .child_promised_landmarks
            .get(&ch.instance)
            .cloned()
            .unwrap_or_default();
        if let Some(h_lms) = y.child_promised_landmarks.get(&ch.instance) {
            promised_coincident_landmarks.extend(h_lms.iter().cloned());
        }

        out.children.insert(
            ch.instance.clone(),
            LogicalChildLayout {
                instance: ch.instance.clone(),
                row: ch.row.clone(),
                l_outline,
                feature_l_box: fc.feature_l_box,
                v_landmark_lx: fc.v_landmark_lx,
                h_landmark_ly: fc.h_landmark_ly,
                promised_coincident_landmarks,
                unpreserved_relations,
            },
        );
    }

    (out, row_anchors)
}

#[cfg(test)]
#[path = "solve_x_tests.rs"]
mod tests;
