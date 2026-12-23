// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Transistor-row emission, finger planning, row-device attribution, and row
//! badge helpers used by [`super::rows`].

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Geometry, TransistorRow};
use circuit_rust_proto::ledare::{Module, device, module};
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::{Declarations, declared_row};

use super::statements::dedup_preserve;
use super::types::{DeviceItem, LabelItem, MorphRect};
use crate::logical::{LogicalRow, RowKind};

pub(super) fn row_badge(
    kind: RowKind,
    rdevs: &[String],
    device_index: &BTreeMap<String, usize>,
    devices: &[DeviceItem],
    p_env: [f64; 4],
    nwell_rects_p: &[[f64; 4]],
) -> (&'static str, &'static str) {
    match kind {
        RowKind::Transistors => {
            for d in rdevs {
                if let Some(&di) = device_index.get(d) {
                    if devices[di].kind == "PMOS" {
                        return ("P", "pmos");
                    }
                    if devices[di].kind == "NMOS" {
                        return ("N", "nmos");
                    }
                }
            }
            let in_nwell = nwell_rects_p.iter().any(|nw| {
                nw[0] < p_env[2] && nw[2] > p_env[0] && nw[1] < p_env[3] && nw[3] > p_env[1]
            });
            if in_nwell {
                ("P", "pmos")
            } else {
                ("N", "nmos")
            }
        }
        RowKind::Taps => ("T", "tap"),
        RowKind::Capacitors | RowKind::CapacitorUnits => ("C", "cap"),
        RowKind::Resistors => ("R", "res"),
        RowKind::Diodes => ("D", "diode"),
        RowKind::Instances => ("X", "cell"),
        RowKind::Unknown => ("·", "other"),
    }
}

/// The cell's record of the transistor row that stands in `p_env`. A row of
/// another frame can stand at the same height, so it is found by both axes.
fn recorded_row(top_geom: Option<&Geometry>, p_env: [f64; 4]) -> Option<&TransistorRow> {
    const SLACK: f64 = 500.0;
    top_geom?.transistor_rows.iter().find(|tr| {
        tr.active.as_option().is_some_and(|a| {
            a.x0 as f64 >= p_env[0] - SLACK
                && a.y0 as f64 >= p_env[1] - SLACK
                && a.x1 as f64 <= p_env[2] + SLACK
                && a.y1 as f64 <= p_env[3] + SLACK
        })
    })
}

/// Groups `morph_rects` by `(layer, group, net, device, entity)` when
/// `split_by_entity` is true (so hovering a column/track lifts that exact
/// entity), or by `(layer, group, net, device)` when false (so connected
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_transistor_row(
    rname: &str,
    lrow: &LogicalRow,
    l_env: [f64; 4],
    p_env: [f64; 4],
    ent_idx: usize,
    p_row: Option<&placed_rust_proto::ledare::rows::Row>,
    row_shapes: &[&cell_rust_proto::ledare::Shape],
    declarations: Option<&Declarations>,
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
    device_index: &BTreeMap<String, usize>,
    net_index: &BTreeMap<String, usize>,
    layer_idx: &impl Fn(&str) -> usize,
    gds_key: &impl Fn(&str) -> Option<(i32, i32)>,
    next_group: &mut usize,
    morph_rects: &mut Vec<MorphRect>,
    prop_only_rects: &mut Vec<MorphRect>,
    labels: &mut Vec<LabelItem>,
    dev_l_bounds: &mut BTreeMap<usize, [f64; 4]>,
    dev_p_bounds: &mut BTreeMap<usize, [f64; 4]>,
) {
    let diff_l = layer_idx("diff");
    let poly_l = layer_idx("poly");

    let fingers: Vec<(Option<String>, bool)> =
        finger_plan_for_row(rname, p_env, declarations, top_module, top_geom);
    let nf = fingers.len().max(2);

    let p_active = recorded_row(top_geom, p_env)
        .and_then(|tr| tr.active.as_option())
        .map(|a| [a.x0 as f64, a.y0 as f64, a.x1 as f64, a.y1 as f64])
        .unwrap_or([
            p_env[0] + (p_env[2] - p_env[0]) * 0.04,
            p_env[1] + (p_env[3] - p_env[1]) * 0.22,
            p_env[2] - (p_env[2] - p_env[0]) * 0.04,
            p_env[3] - (p_env[3] - p_env[1]) * 0.22,
        ]);

    // Extract true channel/S-D `diff` shapes and `poly` fingers/gate straps
    // drawn by row placement (`rows_prop.shapes`). Channels are `diff` shapes
    // with empty net (`placed.proto`, `PlacedChannels`).
    let mut channels: Vec<[f64; 4]> = Vec::new();
    let mut sd_diffs: Vec<[f64; 4]> = Vec::new();
    let mut row_polys: Vec<([f64; 4], &str)> = Vec::new();
    for s in row_shapes {
        let Some(r) = s.rect.as_option() else {
            continue;
        };
        let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
        if s.layer == "diff" {
            if s.net.is_empty() {
                channels.push(rect);
            } else {
                sd_diffs.push(rect);
            }
        } else if s.layer == "poly" {
            row_polys.push((rect, s.net.as_str()));
        }
    }
    channels.sort_by(|a, b| a[0].total_cmp(&b[0]));
    sd_diffs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let use_real_shapes = !fingers.is_empty() && channels.len() == fingers.len();
    let mut used_polys = vec![false; row_polys.len()];
    let mut finger_meta: Vec<(Option<usize>, Option<usize>, [f64; 4])> =
        Vec::with_capacity(fingers.len());

    let l_act_y0 = l_env[1] + (l_env[3] - l_env[1]) * 0.24;
    let l_act_y1 = l_env[3] - (l_env[3] - l_env[1]) * 0.24;
    let p_step = (p_active[2] - p_active[0]) / nf as f64;
    let p_gw = (p_step * 0.32).max(120.0);

    let mut run_start = 0usize;
    let mut run_px0: Option<f64> = None;
    let row_group = *next_group;
    *next_group += 1;

    for (idx, (dev_opt, is_dummy)) in fingers.iter().enumerate() {
        let di = dev_opt.as_ref().and_then(|d| device_index.get(d).copied());
        let g = di.map_or(row_group, |d| 40_000 + d);

        let synth_px0 = p_active[0] + idx as f64 * p_step;
        let synth_px1 = synth_px0 + p_step;

        let (p_diff, p_gate, poly_net_from_shape) = if use_real_shapes {
            let ch = channels[idx];
            let dx0 = sd_diffs
                .iter()
                .find(|sd| {
                    (sd[2] - ch[0]).abs() <= 1.0
                        && (sd[1] - ch[1]).abs() <= 1.0
                        && (sd[3] - ch[3]).abs() <= 1.0
                })
                .or_else(|| {
                    sd_diffs
                        .iter()
                        .find(|sd| (sd[2] - ch[0]).abs() <= 1.0 && sd[1] < ch[3] && sd[3] > ch[1])
                })
                .map_or(ch[0], |sd| {
                    let shared_left = idx > 0 && (channels[idx - 1][2] - sd[0]).abs() <= 1.0;
                    if shared_left {
                        (sd[0] + sd[2]) * 0.5
                    } else {
                        sd[0]
                    }
                });
            let dx1 = sd_diffs
                .iter()
                .find(|sd| {
                    (sd[0] - ch[2]).abs() <= 1.0
                        && (sd[1] - ch[1]).abs() <= 1.0
                        && (sd[3] - ch[3]).abs() <= 1.0
                })
                .or_else(|| {
                    sd_diffs
                        .iter()
                        .find(|sd| (sd[0] - ch[2]).abs() <= 1.0 && sd[1] < ch[3] && sd[3] > ch[1])
                })
                .map_or(ch[2], |sd| {
                    let shared_right =
                        idx + 1 < channels.len() && (channels[idx + 1][0] - sd[2]).abs() <= 1.0;
                    if shared_right {
                        (sd[0] + sd[2]) * 0.5
                    } else {
                        sd[2]
                    }
                });
            let real_diff = [dx0, ch[1], dx1, ch[3]];
            let matched_poly = row_polys.iter().enumerate().find(|(pi, (pr, _))| {
                !used_polys[*pi]
                    && (pr[0] - ch[0]).abs() <= 1.0
                    && (pr[2] - ch[2]).abs() <= 1.0
                    && pr[1] <= ch[1] + 1.0
                    && pr[3] >= ch[3] - 1.0
            });
            let (real_gate, pnet) = if let Some((pi, (pr, pnet_str))) = matched_poly {
                used_polys[pi] = true;
                (*pr, net_index.get(*pnet_str).copied())
            } else {
                (
                    [
                        ch[0],
                        ch[1] - (ch[3] - ch[1]) * 0.16,
                        ch[2],
                        ch[3] + (ch[3] - ch[1]) * 0.16,
                    ],
                    None,
                )
            };
            (real_diff, real_gate, pnet)
        } else {
            let pcx = (synth_px0 + synth_px1) * 0.5;
            (
                [synth_px0, p_active[1], synth_px1, p_active[3]],
                [
                    pcx - p_gw * 0.5,
                    p_active[1] - (p_active[3] - p_active[1]) * 0.16,
                    pcx + p_gw * 0.5,
                    p_active[3] + (p_active[3] - p_active[1]) * 0.16,
                ],
                None,
            )
        };

        let px0 = p_diff[0];
        let px1 = p_diff[2];
        let lx0 = lrow.map_x(px0);
        let lx1 = lrow.map_x(px1).max(lx0 + 3.0);
        if run_px0.is_none() {
            run_px0 = Some(px0);
        }

        let l_diff = [lx0, l_act_y0, lx1, l_act_y1];
        morph_rects.push(MorphRect {
            layer: diff_l,
            l: l_diff,
            p: p_diff,
            net: None,
            device: di,
            entity: Some(ent_idx),
            group: g,
            gds_key: gds_key("diff"),
        });

        let lcx = lrow.map_x((p_gate[0] + p_gate[2]) * 0.5);
        let l_gw = ((lx1 - lx0) * 0.32).clamp(2.8, 10.0);
        let l_gate = [
            lcx - l_gw * 0.5,
            l_env[1] + 4.0,
            lcx + l_gw * 0.5,
            l_env[3] - 4.0,
        ];
        let gate_net = poly_net_from_shape.or_else(|| {
            dev_opt
                .as_ref()
                .and_then(|dn| {
                    top_module.and_then(|m| match &m.body {
                        Some(module::Body::Netlist(nl)) => {
                            nl.devices.iter().find(|d| d.name == *dn)
                        }
                        _ => None,
                    })
                })
                .and_then(|d| match &d.kind {
                    Some(device::Kind::Mosfet(m)) => net_index.get(&m.g).copied(),
                    _ => None,
                })
        });
        let poly_group = if use_real_shapes {
            gate_net.map_or(row_group, |n| 10_000 + n)
        } else {
            let pg = *next_group;
            *next_group += 1;
            pg
        };
        morph_rects.push(MorphRect {
            layer: poly_l,
            l: l_gate,
            p: p_gate,
            net: gate_net,
            device: di,
            entity: Some(ent_idx),
            group: poly_group,
            gds_key: gds_key("poly"),
        });
        if use_real_shapes {
            finger_meta.push((di, gate_net, channels[idx]));
        }

        if let Some(di) = di {
            union_box(dev_l_bounds, di, [lx0, l_env[1], lx1, l_env[3]]);
            union_box(
                dev_p_bounds,
                di,
                [
                    p_diff[0].min(p_gate[0]),
                    p_diff[1].min(p_gate[1]),
                    p_diff[2].max(p_gate[2]),
                    p_diff[3].max(p_gate[3]),
                ],
            );
        }

        let next_same = fingers
            .get(idx + 1)
            .is_some_and(|(nd, ndum)| nd == dev_opt && ndum == is_dummy);
        if !next_same {
            let text = if *is_dummy {
                "dum".to_owned()
            } else {
                dev_opt.clone().unwrap_or_default()
            };
            if !text.is_empty() {
                let r_px0 = run_px0.unwrap_or(p_active[0] + run_start as f64 * p_step);
                let r_lx0 = lrow.map_x(r_px0);
                labels.push(LabelItem {
                    text,
                    kind: if *is_dummy { "dummy" } else { "device" }.to_owned(),
                    l: [(r_lx0 + lx1) * 0.5, (l_act_y0 + l_act_y1) * 0.5],
                    p: [(r_px0 + px1) * 0.5, (p_diff[1] + p_diff[3]) * 0.5],
                    color: if *is_dummy {
                        "#94a3b8".to_owned()
                    } else {
                        "#ffffff".to_owned()
                    },
                    layer: Some(diff_l),
                    net: None,
                    device: di,
                    entity: Some(ent_idx),
                    priority: if *is_dummy { 3 } else { 7 },
                });
            }
            run_start = idx + 1;
            run_px0 = None;
        }
    }

    // Emit horizontal poly gate straps / landing pads in Proportional mode (and
    // Mask highlights) so gate poly matches the mask layout identically.
    if use_real_shapes {
        for (pi, (pr, pnet_str)) in row_polys.iter().enumerate() {
            if used_polys[pi] {
                continue;
            }
            let net = net_index.get(*pnet_str).copied();
            let mut devs: BTreeSet<usize> = BTreeSet::new();
            for &(di_opt, fnet, ch) in &finger_meta {
                if ch[0] < pr[2] + 1.0
                    && ch[2] > pr[0] - 1.0
                    && (net.is_none() || fnet == net)
                    && let Some(di) = di_opt
                {
                    devs.insert(di);
                }
            }
            let device = if devs.len() == 1 {
                devs.into_iter().next()
            } else {
                None
            };
            prop_only_rects.push(MorphRect {
                layer: poly_l,
                l: l_env,
                p: *pr,
                net,
                device,
                entity: Some(ent_idx),
                group: net.map_or(row_group, |n| 10_000 + n),
                gds_key: gds_key("poly"),
            });
        }
    }
    let _ = p_row;
}

pub(super) fn finger_plan_for_row(
    rname: &str,
    p_env: [f64; 4],
    declarations: Option<&Declarations>,
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
) -> Vec<(Option<String>, bool)> {
    if let Some(tr) = recorded_row(top_geom, p_env) {
        let mut seq = Vec::new();
        for _ in 0..tr.dummies.max(0) {
            seq.push((None, true));
        }
        for grp in &tr.groups {
            for _ in 0..grp.fingers.max(1) {
                seq.push((Some(grp.device.clone()), false));
            }
        }
        if tr.symmetric {
            for grp in tr.images.iter().rev() {
                for _ in 0..grp.fingers.max(1) {
                    seq.push((Some(grp.device.clone()), false));
                }
            }
        }
        for _ in 0..tr.dummies.max(0) {
            seq.push((None, true));
        }
        if !seq.is_empty() {
            return seq;
        }
    }

    let mut mos_fingers: BTreeMap<&str, usize> = BTreeMap::new();
    if let Some(m) = top_module
        && let Some(module::Body::Netlist(nl)) = &m.body
    {
        for d in &nl.devices {
            if let Some(device::Kind::Mosfet(mos)) = &d.kind {
                mos_fingers.insert(
                    d.name.as_str(),
                    (mos.fingers.max(1) * mos.multiplier.max(1)) as usize,
                );
            }
        }
    }
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                if let Some(declared_row::Row::Transistors(t)) = &row.row
                    && t.name == rname
                {
                    let dummies = match t.dummies.as_option().and_then(|v| v.value.as_ref()) {
                        Some(placement_rust_proto::ledare::rows::value::Value::Int(n)) => {
                            (*n).max(0) as usize
                        }
                        _ => 0,
                    };
                    let mut names: Vec<String> = t.left.clone();
                    if let Some(right) = t.right.as_option() {
                        names.extend(right.names.iter().cloned());
                    }
                    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
                    for n in &names {
                        *counts.entry(n.as_str()).or_insert(0) += 1;
                    }
                    let mut seq = Vec::new();
                    for _ in 0..dummies {
                        seq.push((None, true));
                    }
                    for n in &names {
                        let total = mos_fingers.get(n.as_str()).copied().unwrap_or(2);
                        let occ = counts.get(n.as_str()).copied().unwrap_or(1).max(1);
                        let per = (total / occ).max(1);
                        for _ in 0..per {
                            seq.push((Some(n.clone()), false));
                        }
                    }
                    for _ in 0..dummies {
                        seq.push((None, true));
                    }
                    if !seq.is_empty() {
                        return seq;
                    }
                }
            }
        }
    }
    vec![(None, false); 4]
}

pub(super) fn collect_row_devices(
    declarations: Option<&Declarations>,
    top_geom: Option<&Geometry>,
    rows_prop: &Rows,
) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                match &row.row {
                    Some(declared_row::Row::Transistors(t)) => {
                        let mut devs: Vec<String> = t.left.clone();
                        if let Some(r) = t.right.as_option() {
                            devs.extend(r.names.iter().cloned());
                        }
                        dedup_preserve(&mut devs);
                        map.insert(t.name.clone(), devs);
                    }
                    Some(declared_row::Row::Resistors(r)) => {
                        if let Some(name) = decl_str(r.name.as_option()) {
                            let mut devs = r.left.clone();
                            if let Some(rt) = r.right.as_option() {
                                devs.extend(rt.names.iter().cloned());
                            }
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    Some(declared_row::Row::Capacitors(c)) => {
                        if let Some(name) = decl_str(c.name.as_option()) {
                            map.insert(name, c.names.clone());
                        }
                    }
                    Some(declared_row::Row::Diodes(d)) => {
                        if let Some(name) = decl_str(d.name.as_option()) {
                            map.insert(name, d.names.clone());
                        }
                    }
                    Some(declared_row::Row::CapacitorUnits(cu)) => {
                        if let Some(name) = decl_str(cu.name.as_option()) {
                            let mut devs: Vec<String> = cu
                                .places
                                .iter()
                                .chain(
                                    cu.right
                                        .as_option()
                                        .into_iter()
                                        .flat_map(|r| r.names.iter()),
                                )
                                .filter(|p| *p != "-")
                                .cloned()
                                .collect();
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    Some(declared_row::Row::Instances(inst)) => {
                        if let Some(name) = decl_str(inst.name.as_option()) {
                            let mut devs = inst.left.clone();
                            if let Some(rt) = inst.right.as_option() {
                                devs.extend(rt.names.iter().cloned());
                            }
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for obj in &rows_prop.objects {
        if !obj.row.is_empty() && !obj.cells.is_empty() {
            let entry = map.entry(obj.row.clone()).or_default();
            for rc in &obj.cells {
                if !entry.contains(&rc.instance) {
                    entry.push(rc.instance.clone());
                }
            }
        }
    }
    let _ = top_geom;
    map
}

pub(super) fn decl_str(v: Option<&placement_rust_proto::ledare::rows::Value>) -> Option<String> {
    match v?.value.as_ref()? {
        placement_rust_proto::ledare::rows::value::Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

pub(super) fn union_box(map: &mut BTreeMap<usize, [f64; 4]>, key: usize, rect: [f64; 4]) {
    map.entry(key)
        .and_modify(|b| {
            b[0] = b[0].min(rect[0]);
            b[1] = b[1].min(rect[1]);
            b[2] = b[2].max(rect[2]);
            b[3] = b[3].max(rect[3]);
        })
        .or_insert(rect);
}

pub(super) fn row_kind_name(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Transistors => "transistor row",
        RowKind::Taps => "tap rail",
        RowKind::Capacitors => "capacitor row",
        RowKind::Resistors => "resistor row",
        RowKind::Diodes => "diode row",
        RowKind::CapacitorUnits => "capacitor units",
        RowKind::Instances => "child cells row",
        RowKind::Unknown => "row",
    }
}

#[cfg(test)]
mod tests {
    use buffa::MessageField;
    use cell_rust_proto::ledare::{Geometry, Rect, RowGroup, TransistorRow};

    use super::finger_plan_for_row;

    #[test]
    fn a_row_takes_its_own_frames_record_where_two_stand_at_one_height() {
        let row = |device: &str, x0: i64| TransistorRow {
            active: MessageField::some(Rect {
                x0,
                y0: 100,
                x1: x0 + 1000,
                y1: 900,
                ..Default::default()
            }),
            groups: vec![RowGroup {
                device: device.to_owned(),
                fingers: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        let geometry = Geometry {
            transistor_rows: vec![row("M1", 0), row("M2", 5000)],
            ..Default::default()
        };
        for (device, x0) in [("M1", 0.0), ("M2", 5000.0)] {
            let env = [x0 - 100.0, 0.0, x0 + 1100.0, 1000.0];
            let plan = finger_plan_for_row("row", env, None, None, Some(&geometry));
            assert_eq!(plan, [(Some(device.to_owned()), false)]);
        }
    }
}
