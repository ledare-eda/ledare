// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical Mask highlight collection and passive device attribution
//! (capacitors, resistors, diodes) from finished cell geometry.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Geometry;
use circuit_rust_proto::ledare::{Module, device, module};
use gds_view::PdkLayers;

use super::{
    CellTransform, cell_transformed_bbox, collect_child_net_shapes, is_well_layer,
    rects_overlap_f64, rects_touch_f64,
};
use crate::scene::transistors::union_box;
use crate::scene::types::MaskRawShape;

pub(crate) fn is_cut_layer(layer: &str) -> bool {
    layer.starts_with("via") || matches!(layer, "contact" | "licon" | "mcon" | "capm_via")
}

pub(crate) fn rects_enclose_f64(outer: [f64; 4], inner: [f64; 4]) -> bool {
    outer[0] <= inner[0] + 1.0
        && outer[1] <= inner[1] + 1.0
        && outer[2] >= inner[2] - 1.0
        && outer[3] >= inner[3] - 1.0
}

pub(crate) fn passive_contact_rects(
    rname: &str,
    p_row: Option<&placed_rust_proto::ledare::rows::Row>,
    device_index: &BTreeMap<String, usize>,
) -> BTreeMap<usize, Vec<[f64; 4]>> {
    let prefix = format!("{rname}.");
    let mut by_dev: BTreeMap<usize, Vec<[f64; 4]>> = BTreeMap::new();
    if let Some(pr) = p_row {
        for c in &pr.contacts {
            if let Some(rest) = c.name.strip_prefix(&prefix)
                && let Some((dname, _term)) = rest.split_once('.')
                && let Some(&di) = device_index.get(dname)
                && let Some(r) = c.shape.as_option().and_then(|s| s.rect.as_option())
            {
                by_dev.entry(di).or_default().push([
                    r.x0 as f64,
                    r.y0 as f64,
                    r.x1 as f64,
                    r.y1 as f64,
                ]);
            }
        }
    }
    by_dev
}

fn rect_approx_eq(a: [f64; 4], b: [f64; 4]) -> bool {
    (a[0] - b[0]).abs() <= 1.0
        && (a[1] - b[1]).abs() <= 1.0
        && (a[2] - b[2]).abs() <= 1.0
        && (a[3] - b[3]).abs() <= 1.0
}

/// Parses a Ledare routing metal name (`"m1"`, `"m2"`, ...) to its level.
fn metal_level(layer: &str) -> Option<u32> {
    let rest = layer.strip_prefix('m')?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

enum BottomMetals<'a> {
    /// Enclosing bottom-plate shapes on a uniquely identified bottom-plate
    /// layer (empty when no enclosing metal exists on that layer).
    Resolved(Vec<([f64; 4], &'a str, &'a str)>),
    /// Multiple routing metal layers enclose the top plate without a PDK
    /// descriptor and `capm_via` cuts do not uniquely prove one layer.
    Ambiguous,
}

/// Finds enclosing candidate bottom-plate metal shapes for MIM capacitor top
/// plate `cr` (`clayer`, `top_net`), filtered strictly to the capacitor's real
/// bottom-plate layer so unrelated routing conductors on other layers never
/// collide with device matching.
fn candidate_cap_bottom_metals<'a>(
    cr: [f64; 4],
    clayer: &str,
    top_net: &str,
    dev_cell: Option<&str>,
    all_metals: &[([f64; 4], &'a str, &'a str)],
    all_cap_vias: &[([f64; 4], &'a str)],
    pdk_layers: Option<&PdkLayers>,
) -> BottomMetals<'a> {
    // Tier 1a: exact cell-specific bottom-plate layer from the PDK descriptor.
    if let Some(pdk) = pdk_layers
        && let Some(cell) = dev_cell
        && let Some(bottom) = pdk.cap_bottom_by_cell.get(cell)
    {
        return BottomMetals::Resolved(
            all_metals
                .iter()
                .copied()
                .filter(|&(mr, mlayer, _)| mlayer == bottom.as_str() && rects_enclose_f64(mr, cr))
                .collect(),
        );
    }
    // Tier 1b: plate-layer bottom-plate set from the PDK descriptor.
    if let Some(pdk) = pdk_layers
        && let Some(bottoms) = pdk.cap_bottom_by_plate.get(clayer)
        && !bottoms.is_empty()
    {
        return BottomMetals::Resolved(
            all_metals
                .iter()
                .copied()
                .filter(|&(mr, mlayer, _)| bottoms.contains(mlayer) && rects_enclose_f64(mr, cr))
                .collect(),
        );
    }

    // Keep same-net (`top_net`) enclosing metals in the candidate set while
    // resolving the bottom-plate layer so a shorted capacitor (e.g. `m4` on
    // `top` over unrelated `m2` on `b1`) is never misattributed to another
    // device on `m2`.
    let enclosing: Vec<([f64; 4], &'a str, &'a str)> = all_metals
        .iter()
        .copied()
        .filter(|&(mr, _, _)| rects_enclose_f64(mr, cr))
        .collect();
    if enclosing.is_empty() {
        return BottomMetals::Resolved(enclosing);
    }

    let enclosing_layers: BTreeSet<&str> = enclosing.iter().map(|(_, ml, _)| *ml).collect();

    // Tier 2a (no PDK descriptor): when `capm_via`/`cap2m_via` cuts sit inside
    // `cr`, resolve the bottom-plate level `m{k-1}` when the cuts uniquely
    // prove a single top-plate landing metal `m{k}` (`net == top_net` enclosing
    // every cut inside `cr`, with `m{k-1}` present in `enclosing_layers`).
    if !top_net.is_empty() {
        let cap_vias: Vec<[f64; 4]> = all_cap_vias
            .iter()
            .filter_map(|&(vr, vnet)| {
                if rects_enclose_f64(cr, vr) && (vnet.is_empty() || vnet == top_net) {
                    Some(vr)
                } else {
                    None
                }
            })
            .collect();
        if !cap_vias.is_empty() {
            let mut candidate_bottom_levels: BTreeSet<u32> = BTreeSet::new();
            for &blayer in &enclosing_layers {
                let Some(bot_lvl) = metal_level(blayer) else {
                    continue;
                };
                let top_lvl = bot_lvl + 1;
                let all_vias_covered = cap_vias.iter().all(|&vr| {
                    all_metals.iter().any(|&(mr, mlayer, mnet)| {
                        mnet == top_net
                            && metal_level(mlayer) == Some(top_lvl)
                            && rects_enclose_f64(mr, vr)
                    })
                });
                if all_vias_covered {
                    candidate_bottom_levels.insert(bot_lvl);
                }
            }
            if candidate_bottom_levels.len() == 1
                && let Some(&lvl) = candidate_bottom_levels.iter().next()
            {
                return BottomMetals::Resolved(
                    enclosing
                        .into_iter()
                        .filter(|(_, mlayer, _)| metal_level(mlayer) == Some(lvl))
                        .collect(),
                );
            }
            if candidate_bottom_levels.len() > 1 {
                return BottomMetals::Ambiguous;
            }
        }
    }

    // Tier 2b (no PDK descriptor, no unique cut proof): only accept when a
    // single routing metal layer encloses `cr`; otherwise mark Ambiguous so
    // callers leave the plate unassigned rather than guessing.
    if enclosing_layers.len() == 1 {
        return BottomMetals::Resolved(enclosing);
    }

    BottomMetals::Ambiguous
}

/// Collects exact physical Mask highlight shapes for nets and devices from the
/// finished cell hierarchy (`top_geom` + recursively placed child cells), used
/// identically by both the full viewer's Mask mode and Mask-only `gds_view`.
///
/// For passive devices (capacitors, resistors, diodes):
/// - Uses device-attributed shapes from `extra_passive_shapes` when supplied
///   (e.g. from lowered row placement in the full viewer) and `Geometry.turned`
///   plates.
/// - Otherwise attributes a passive shape only when its unordered terminal-net
///   pair (capacitor `(top_net, enclosing_bottom_net)`, resistor touching `poly`
///   head pair, or non-MOSFET diode `diff` net) uniquely identifies one device;
///   ambiguous shared-net passives are omitted rather than misattributed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_mask_highlights(
    geom: &Geometry,
    top_module: Option<&Module>,
    cell_by_name: &BTreeMap<&str, &Geometry>,
    module_by_name: &BTreeMap<&str, &Module>,
    net_index: &BTreeMap<String, usize>,
    device_index: &BTreeMap<String, usize>,
    pdk_layers: Option<&PdkLayers>,
    extra_passive_shapes: &[MaskRawShape],
    extra_passive_devices: &BTreeSet<usize>,
) -> (Vec<MaskRawShape>, BTreeMap<usize, [f64; 4]>) {
    let mut raw_shapes: Vec<MaskRawShape> = Vec::new();
    let mut dev_p_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();

    // 1. Top-cell net-carrying conductor/cut shapes.
    for s in &geom.shapes {
        if s.net.is_empty() || is_well_layer(&s.layer) {
            continue;
        }
        if let Some(&ni) = net_index.get(&s.net)
            && let Some(r) = s.rect.as_option()
        {
            raw_shapes.push(MaskRawShape {
                layer: s.layer.clone(),
                rect: [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                net: Some(ni),
                device: None,
            });
        }
    }

    // 2. Child cell placements: footprints for CELL devices + recursively
    //    transformed net shapes mapped via `Instance.connections`.
    let top_inst_by_name: BTreeMap<&str, &circuit_rust_proto::ledare::Instance> = top_module
        .and_then(|m| match &m.body {
            Some(module::Body::Netlist(nl)) => {
                Some(nl.instances.iter().map(|i| (i.name.as_str(), i)).collect())
            }
            _ => None,
        })
        .unwrap_or_default();
    for pl in &geom.placements {
        let pl_xf = CellTransform {
            x: pl.x,
            y: pl.y,
            rotation: pl.rotation,
            mirror: pl.mirror,
        };
        if let Some(child_geom) = cell_by_name.get(pl.cell.as_str()) {
            if let Some(&di) = device_index.get(&pl.name)
                && let Some(bbox) = cell_transformed_bbox(child_geom, pl_xf, cell_by_name, 0)
            {
                union_box(&mut dev_p_bounds, di, bbox);
                raw_shapes.push(MaskRawShape {
                    layer: "cell".to_owned(),
                    rect: bbox,
                    net: None,
                    device: Some(di),
                });
            }
            if let Some(inst) = top_inst_by_name.get(pl.name.as_str()) {
                let mut child_net_map = BTreeMap::new();
                for conn in &inst.connections {
                    if let Some(&ni) = net_index.get(&conn.net) {
                        child_net_map.insert(conn.port.clone(), ni);
                    }
                }
                let child_mod = module_by_name.get(inst.module.as_str()).copied();
                collect_child_net_shapes(
                    child_geom,
                    child_mod,
                    pl_xf,
                    &child_net_map,
                    cell_by_name,
                    module_by_name,
                    &mut raw_shapes,
                    0,
                );
            }
        }
    }

    // 3. MOSFETs from `transistor_rows` (including flattened `subcells`).
    let mut all_channels: Vec<[f64; 4]> = Vec::new();
    let mut all_sd_diffs: Vec<[f64; 4]> = Vec::new();
    let mut all_polys: Vec<([f64; 4], &str)> = Vec::new();
    let mut all_caps: Vec<([f64; 4], &str, &str)> = Vec::new();
    let mut all_cap_vias: Vec<([f64; 4], &str)> = Vec::new();
    let mut all_resistors: Vec<[f64; 4]> = Vec::new();
    let mut all_metals: Vec<([f64; 4], &str, &str)> = Vec::new();
    for s in &geom.shapes {
        let Some(r) = s.rect.as_option() else {
            continue;
        };
        let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
        match s.layer.as_str() {
            "diff" => {
                if s.net.is_empty() {
                    all_channels.push(rect);
                } else {
                    all_sd_diffs.push(rect);
                }
            }
            "poly" => all_polys.push((rect, s.net.as_str())),
            "capm" | "cap2m" => all_caps.push((rect, s.layer.as_str(), s.net.as_str())),
            "capm_via" | "cap2m_via" => all_cap_vias.push((rect, s.net.as_str())),
            "resistor" => all_resistors.push(rect),
            other
                if !s.net.is_empty()
                    && (metal_level(other).is_some()
                        || pdk_layers.is_some_and(|pdk| {
                            pdk.cap_bottom_by_plate
                                .values()
                                .any(|set| set.contains(other))
                        })) =>
            {
                all_metals.push((rect, other, s.net.as_str()));
            }
            _ => {}
        }
    }

    let mut row_entries: Vec<(&cell_rust_proto::ledare::TransistorRow, CellTransform)> = geom
        .transistor_rows
        .iter()
        .map(|tr| (tr, CellTransform::IDENTITY))
        .collect();
    for sub in &geom.subcells {
        let sub_xf = CellTransform {
            x: sub.x,
            y: sub.y,
            rotation: sub.rotation,
            mirror: sub.mirror,
        };
        for tr in &sub.transistor_rows {
            row_entries.push((tr, sub_xf));
        }
    }

    let mut row_actives: Vec<[f64; 4]> = Vec::new();
    for (tr, xf) in row_entries {
        let Some(active_raw) = tr.active.as_option() else {
            continue;
        };
        let active = xf.rect(active_raw);
        row_actives.push(active);
        let mut fingers: Vec<Option<usize>> = Vec::new();
        for _ in 0..tr.dummies.max(0) {
            fingers.push(None);
        }
        for grp in &tr.groups {
            let di = device_index.get(&grp.device).copied();
            for _ in 0..grp.fingers.max(1) {
                fingers.push(di);
            }
        }
        if tr.symmetric {
            for grp in tr.images.iter().rev() {
                let di = device_index.get(&grp.device).copied();
                for _ in 0..grp.fingers.max(1) {
                    fingers.push(di);
                }
            }
        }
        for _ in 0..tr.dummies.max(0) {
            fingers.push(None);
        }
        if fingers.is_empty() {
            continue;
        }

        // Order channels along the row's transformed x-axis direction.
        let (ax_dx, ax_dy) = xf.linear(1, 0);
        let mut row_channels: Vec<[f64; 4]> = all_channels
            .iter()
            .copied()
            .filter(|&ch| rects_overlap_f64(ch, active))
            .collect();
        row_channels.sort_by(|a, b| {
            let pa = ((a[0] + a[2]) * 0.5) * ax_dx as f64 + ((a[1] + a[3]) * 0.5) * ax_dy as f64;
            let pb = ((b[0] + b[2]) * 0.5) * ax_dx as f64 + ((b[1] + b[3]) * 0.5) * ax_dy as f64;
            pa.total_cmp(&pb)
        });

        if row_channels.len() == fingers.len() {
            let horiz_row = ax_dx != 0;
            for (idx, &di_opt) in fingers.iter().enumerate() {
                let Some(di) = di_opt else {
                    continue;
                };
                let ch = row_channels[idx];
                let mut diff_box = ch;
                if horiz_row {
                    if let Some(sd) = all_sd_diffs
                        .iter()
                        .find(|sd| (sd[2] - ch[0]).abs() <= 1.0 && rects_overlap_f64(**sd, active))
                    {
                        let shared = idx > 0
                            && ((row_channels[idx - 1][2] - sd[0]).abs() <= 1.0
                                || (row_channels[idx - 1][0] - sd[2]).abs() <= 1.0);
                        diff_box[0] = if shared { (sd[0] + sd[2]) * 0.5 } else { sd[0] };
                    }
                    if let Some(sd) = all_sd_diffs
                        .iter()
                        .find(|sd| (sd[0] - ch[2]).abs() <= 1.0 && rects_overlap_f64(**sd, active))
                    {
                        let shared = idx + 1 < row_channels.len()
                            && ((row_channels[idx + 1][0] - sd[2]).abs() <= 1.0
                                || (row_channels[idx + 1][2] - sd[0]).abs() <= 1.0);
                        diff_box[2] = if shared { (sd[0] + sd[2]) * 0.5 } else { sd[2] };
                    }
                }
                raw_shapes.push(MaskRawShape {
                    layer: "diff".to_owned(),
                    rect: diff_box,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, diff_box);

                if let Some((pr, _)) = all_polys.iter().find(|(pr, _)| {
                    rects_overlap_f64(*pr, ch) && pr[0] <= ch[0] + 1.0 && pr[2] >= ch[2] - 1.0
                }) {
                    raw_shapes.push(MaskRawShape {
                        layer: "poly".to_owned(),
                        rect: *pr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, *pr);
                }
            }
        } else {
            let n = fingers.len() as f64;
            let step_x = (active[2] - active[0]) / n;
            for (idx, &di_opt) in fingers.iter().enumerate() {
                let Some(di) = di_opt else {
                    continue;
                };
                let slice = [
                    active[0] + idx as f64 * step_x,
                    active[1],
                    active[0] + (idx + 1) as f64 * step_x,
                    active[3],
                ];
                raw_shapes.push(MaskRawShape {
                    layer: "diff".to_owned(),
                    rect: slice,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, slice);
            }
        }
    }

    // 4. Passives: first take device-attributed shapes from row placement when
    //    available (`extra_passive_shapes`), then `Geometry.turned` plates
    //    (along with their enclosing bottom plates), then uniquely
    //    disambiguated unclaimed shapes from `Geometry`.
    let passive_matched: BTreeSet<usize> = extra_passive_devices.clone();
    let mut claimed_resistors: Vec<[f64; 4]> = Vec::new();
    let mut claimed_polys: Vec<[f64; 4]> = Vec::new();
    let mut claimed_cap_plates: Vec<[f64; 4]> = Vec::new();
    let mut claimed_diode_diffs: Vec<[f64; 4]> = Vec::new();
    for s in extra_passive_shapes {
        raw_shapes.push(MaskRawShape {
            layer: s.layer.clone(),
            rect: s.rect,
            net: s.net,
            device: s.device,
        });
        if let Some(di) = s.device {
            union_box(&mut dev_p_bounds, di, s.rect);
        }
        match s.layer.as_str() {
            "resistor" => claimed_resistors.push(s.rect),
            "poly" => claimed_polys.push(s.rect),
            "capm" | "cap2m" => claimed_cap_plates.push(s.rect),
            "diff" => claimed_diode_diffs.push(s.rect),
            _ => {}
        }
    }

    let cap_devices_by_idx: BTreeMap<usize, &circuit_rust_proto::ledare::PdkCapacitor> = top_module
        .and_then(|mod_| match &mod_.body {
            Some(module::Body::Netlist(nl)) => Some(
                nl.devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::PdkCapacitor(c)) => {
                            device_index.get(&d.name).map(|&di| (di, c.as_ref()))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();

    for td in &geom.turned {
        if let Some(&di) = device_index.get(&td.device) {
            if passive_matched.contains(&di) {
                continue;
            }
            let cap_dev = cap_devices_by_idx.get(&di).copied();
            for pl in &td.plates {
                let rect = [pl.x0 as f64, pl.y0 as f64, pl.x1 as f64, pl.y1 as f64];
                if claimed_cap_plates.iter().any(|&p| rect_approx_eq(p, rect)) {
                    continue;
                }
                let matched_cap = all_caps.iter().find(|(cr, _, _)| rect_approx_eq(*cr, rect));
                let clayer = matched_cap.map_or("capm", |(_, cl, _)| *cl);
                let top_net = matched_cap.map_or("", |(_, _, n)| *n);
                raw_shapes.push(MaskRawShape {
                    layer: clayer.to_owned(),
                    rect,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, rect);
                claimed_cap_plates.push(rect);

                // Also attach the enclosing bottom-plate metal for this turned
                // unit so turned and unturned plates highlight symmetrically.
                let dev_cell = cap_dev.map(|c| c.cell.as_str());
                let enclosing_metals = match candidate_cap_bottom_metals(
                    rect,
                    clayer,
                    top_net,
                    dev_cell,
                    &all_metals,
                    &all_cap_vias,
                    pdk_layers,
                ) {
                    BottomMetals::Resolved(v) => v,
                    BottomMetals::Ambiguous => Vec::new(),
                };
                let bottom_shape = enclosing_metals
                    .iter()
                    .filter(|(_, _, bn)| {
                        if let Some(c) = cap_dev {
                            if !top_net.is_empty() {
                                (c.a == top_net && *bn == c.b) || (c.b == top_net && *bn == c.a)
                            } else {
                                *bn == c.a || *bn == c.b
                            }
                        } else {
                            true
                        }
                    })
                    .min_by(|(a, _, _), (b, _, _)| {
                        ((a[2] - a[0]) * (a[3] - a[1])).total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
                    });
                if let Some(&(mr, mlayer, _)) = bottom_shape {
                    raw_shapes.push(MaskRawShape {
                        layer: mlayer.to_owned(),
                        rect: mr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, mr);
                }
            }
        }
    }

    if let Some(mod_) = top_module
        && let Some(module::Body::Netlist(nl)) = &mod_.body
    {
        // 4a. Resistors: skip bodies already owned by row placement, then
        //     require BOTH touching poly head nets to uniquely identify a
        //     single unmatched schematic `PdkResistor` (unless there is only
        //     one resistor in the module). Ambiguous parallel resistors with
        //     identical terminal nets are omitted.
        let res_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkResistor)> = nl
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    device_index.get(&d.name).map(|&di| (di, r.as_ref()))
                }
                _ => None,
            })
            .collect();
        for &rr in &all_resistors {
            if claimed_resistors.iter().any(|&c| rect_approx_eq(c, rr)) {
                continue;
            }
            let touching_polys: Vec<([f64; 4], &str)> = all_polys
                .iter()
                .copied()
                .filter(|(pr, pnet)| !pnet.is_empty() && rects_touch_f64(*pr, rr))
                .collect();
            let end_nets: BTreeSet<&str> = touching_polys.iter().map(|(_, n)| *n).collect();
            let matches: Vec<usize> = res_devices
                .iter()
                .filter(|(di, res)| {
                    if passive_matched.contains(di) {
                        return false;
                    }
                    if res_devices.len() == 1 {
                        end_nets.is_empty()
                            || end_nets
                                .iter()
                                .all(|&n| n == res.a.as_str() || n == res.b.as_str())
                    } else if end_nets.len() == 2 {
                        end_nets.contains(res.a.as_str()) && end_nets.contains(res.b.as_str())
                    } else if end_nets.len() == 1 {
                        let sole = *end_nets.iter().next().unwrap_or(&"");
                        res.a == sole && res.b == sole
                    } else {
                        false
                    }
                })
                .map(|(di, _)| *di)
                .collect();
            if matches.len() == 1 {
                let di = matches[0];
                raw_shapes.push(MaskRawShape {
                    layer: "resistor".to_owned(),
                    rect: rr,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, rr);
                for &(pr, _) in &touching_polys {
                    if claimed_polys.iter().any(|&c| rect_approx_eq(c, pr)) {
                        continue;
                    }
                    let unique_to_body = all_resistors
                        .iter()
                        .filter(|&&other| rects_touch_f64(pr, other))
                        .count()
                        == 1;
                    if unique_to_body {
                        raw_shapes.push(MaskRawShape {
                            layer: "poly".to_owned(),
                            rect: pr,
                            net: None,
                            device: Some(di),
                        });
                        union_box(&mut dev_p_bounds, di, pr);
                    }
                }
            }
        }

        // 4b. Capacitors: match each unclaimed `capm`/`cap2m` top plate by its
        //     unordered `(top_net, enclosing_bottom_net)` pair on the valid
        //     bottom-plate layer and attribute only when exactly one unmatched
        //     schematic `PdkCapacitor` matches.
        let cap_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkCapacitor)> =
            cap_devices_by_idx.iter().map(|(&di, &c)| (di, c)).collect();
        for &(cr, clayer, top_net) in &all_caps {
            if claimed_cap_plates.iter().any(|&p| rect_approx_eq(p, cr)) {
                continue;
            }
            let enclosing_metals = match candidate_cap_bottom_metals(
                cr,
                clayer,
                top_net,
                None,
                &all_metals,
                &all_cap_vias,
                pdk_layers,
            ) {
                BottomMetals::Resolved(v) => v,
                BottomMetals::Ambiguous => continue,
            };
            let matches: Vec<(usize, Option<(&str, &str)>)> = cap_devices
                .iter()
                .filter_map(|&(di, c)| {
                    if passive_matched.contains(&di) {
                        return None;
                    }
                    let cell_bottom = pdk_layers
                        .and_then(|pdk| pdk.cap_bottom_by_cell.get(&c.cell))
                        .map(String::as_str);
                    let dev_enclosing: Vec<([f64; 4], &str, &str)> = enclosing_metals
                        .iter()
                        .copied()
                        .filter(|(_, mlayer, _)| cell_bottom.is_none_or(|b| *mlayer == b))
                        .collect();
                    if !dev_enclosing.is_empty() {
                        let matched = dev_enclosing.iter().find(|(_, _, bn)| {
                            (c.a == top_net && *bn == c.b) || (c.b == top_net && *bn == c.a)
                        });
                        matched.map(|(_, ml, bn)| (di, Some((*ml, *bn))))
                    } else if (cap_devices.len() == 1 && (c.a == top_net || c.b == top_net))
                        || (c.a == top_net && c.b == top_net)
                    {
                        Some((di, None))
                    } else {
                        None
                    }
                })
                .collect();
            if matches.len() == 1 {
                let (di, matched_bot) = matches[0];
                raw_shapes.push(MaskRawShape {
                    layer: clayer.to_owned(),
                    rect: cr,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, cr);
                if let Some((ml, bn)) = matched_bot
                    && let Some(&(mr, mlayer, _)) = enclosing_metals
                        .iter()
                        .filter(|(_, mlayer, n)| *mlayer == ml && *n == bn)
                        .min_by(|(a, _, _), (b, _, _)| {
                            ((a[2] - a[0]) * (a[3] - a[1]))
                                .total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
                        })
                {
                    raw_shapes.push(MaskRawShape {
                        layer: mlayer.to_owned(),
                        rect: mr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, mr);
                }
            }
        }

        // 4c. Diodes: only attribute unclaimed non-MOSFET `diff` shapes whose
        //     net uniquely identifies a single unmatched schematic `PdkDiode`.
        let diode_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkDiode)> = nl
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkDiode(dd)) => {
                    device_index.get(&d.name).map(|&di| (di, dd.as_ref()))
                }
                _ => None,
            })
            .collect();
        if !diode_devices.is_empty() {
            for s in &geom.shapes {
                if s.layer != "diff" || s.net.is_empty() {
                    continue;
                }
                let Some(r) = s.rect.as_option() else {
                    continue;
                };
                let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                if claimed_diode_diffs.iter().any(|&c| rect_approx_eq(c, rect)) {
                    continue;
                }
                if row_actives.iter().any(|&a| rects_overlap_f64(rect, a)) {
                    continue;
                }
                let matches: Vec<usize> = diode_devices
                    .iter()
                    .filter(|(di, dd)| {
                        !passive_matched.contains(di) && (s.net == dd.a || s.net == dd.c)
                    })
                    .map(|(di, _)| *di)
                    .collect();
                if matches.len() == 1 {
                    let di = matches[0];
                    raw_shapes.push(MaskRawShape {
                        layer: "diff".to_owned(),
                        rect,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, rect);
                }
            }
        }
    }

    (raw_shapes, dev_p_bounds)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use gds_view::PdkLayers;

    use super::{
        BottomMetals, candidate_cap_bottom_metals, is_cut_layer, metal_level, rects_enclose_f64,
    };

    #[test]
    fn recognizes_cut_layers_and_metal_levels() {
        assert!(is_cut_layer("via1"));
        assert!(is_cut_layer("licon"));
        assert!(is_cut_layer("capm_via"));
        assert!(!is_cut_layer("m1"));

        assert_eq!(metal_level("m1"), Some(1));
        assert_eq!(metal_level("m12"), Some(12));
        assert_eq!(metal_level("metal1"), None);
        assert_eq!(metal_level("m"), None);
    }

    #[test]
    fn pdk_bottom_plate_filter_excludes_unrelated_enclosing_metals() {
        assert!(rects_enclose_f64(
            [0.0, 0.0, 100.0, 100.0],
            [10.0, 10.0, 90.0, 90.0]
        ));
        let pdk = PdkLayers {
            cap_bottom_by_plate: BTreeMap::from([(
                "capm".to_owned(),
                BTreeSet::from(["m3".to_owned()]),
            )]),
            ..PdkLayers::default()
        };
        let metals = [
            ([0.0, 0.0, 100.0, 100.0], "m2", "other"),
            ([0.0, 0.0, 100.0, 100.0], "m3", "bot"),
        ];
        let BottomMetals::Resolved(found) = candidate_cap_bottom_metals(
            [10.0, 10.0, 90.0, 90.0],
            "capm",
            "top",
            None,
            &metals,
            &[],
            Some(&pdk),
        ) else {
            panic!("expected resolved bottom metal");
        };
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "m3");
        assert_eq!(found[0].2, "bot");
    }
}
