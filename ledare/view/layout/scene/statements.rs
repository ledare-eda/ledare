// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 6: statements, constraints, correspondences, lowering choices, and
//! summary statistics, plus source-line lookup helpers.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::RelaxationStatement;
use graph_rust_proto::ledare::routing::{correspondence, node, same_metal};
use lowering_rust_proto::ledare::lowering::{cut_choice, room_taken};
use placed_rust_proto::ledare::rows::gap;
use placement_rust_proto::ledare::rows::declared_row;
use statements_rust_proto::ledare::{ordered, statement, two_cuts};

use super::SceneInput;
use super::netlist::NetlistData;
use super::routing::{RoutingData, map_prop_rect_to_logical};
use super::rows::SceneGeom;
use super::types::{DeviceItem, EntityItem, NetItem, OverlayKind, StatementItem, SummaryStats};
use crate::logical::Freedom;

pub(super) fn build(
    ctx: &SceneInput<'_>,
    netlist: &mut NetlistData,
    geom: &mut SceneGeom,
    routing: &RoutingData,
) -> (Vec<StatementItem>, SummaryStats) {
    let inputs = ctx.inputs;
    let graph = ctx.graph;
    let rows_prop = ctx.rows_prop;
    let logical = &ctx.logical;
    let origin_by_name = &ctx.origin_by_name;
    let prop_points = &ctx.prop_points;
    let prop_pins = &ctx.prop_pins;
    let format_loc = |start: u32| ctx.format_loc(start);
    let format_origin = |o: &expansion_rust_proto::ledare::stick::Origin| ctx.format_origin(o);
    let NetlistData {
        net_index,
        nets,
        devices,
        device_index,
        ..
    } = netlist;
    let SceneGeom {
        entities,
        entity_by_name,
        vias,
        frames,
        cell_p,
        cell_l,
        ..
    } = geom;
    let vias = &*vias;
    let frames = &*frames;
    let cell_p = *cell_p;
    let cell_l = *cell_l;
    let node_nets = &routing.node_nets;
    // -------------------------------------------------------------------------
    // 6. Statements, Constraints, & Solver Choices
    // -------------------------------------------------------------------------
    let mut statements: Vec<StatementItem> = Vec::new();

    // 6a. Symmetry correspondences (`mirror_x`, `half_turn`, `mirror_y`).
    for (idx, corr) in graph.correspondences.iter().enumerate() {
        let kind_name = match corr.transform.as_known() {
            Some(correspondence::Transform::MIRROR_X) => "mirror_x",
            Some(correspondence::Transform::MIRROR_Y) => "mirror_y",
            Some(correspondence::Transform::HALF_TURN) => "half_turn",
            _ => "symmetry",
        };
        let src = origin_by_name
            .get(corr.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();

        let mut overlays = Vec::new();
        let mut stmt_nets: BTreeSet<usize> = BTreeSet::new();
        let mut stmt_ents: BTreeSet<usize> = BTreeSet::new();

        if let Some(f0) = frames.first() {
            if kind_name == "mirror_x" {
                overlays.push(OverlayKind::Axis {
                    l: [f0.l_axis_x, cell_l[1] - 10.0, f0.l_axis_x, cell_l[3] + 10.0],
                    p: [
                        f0.p_axis_x,
                        cell_p[1] - 300.0,
                        f0.p_axis_x,
                        cell_p[3] + 300.0,
                    ],
                    label: "mirror_x axis".to_owned(),
                });
            } else if kind_name == "mirror_y" {
                let lmy = (f0.l[1] + f0.l[3]) * 0.5;
                let pmy = (f0.p[1] + f0.p[3]) * 0.5;
                overlays.push(OverlayKind::Axis {
                    l: [cell_l[0] - 10.0, lmy, cell_l[2] + 10.0, lmy],
                    p: [cell_p[0] - 300.0, pmy, cell_p[2] + 300.0, pmy],
                    label: "mirror_y axis".to_owned(),
                });
            }
        }
        for pair in &corr.pairs {
            if pair.first != pair.second
                && let (Some(&(lx1, ly1)), Some(&(lx2, ly2))) = (
                    logical.nodes.get(&pair.first),
                    logical.nodes.get(&pair.second),
                )
            {
                let (px1, py1) = prop_points.get(&pair.first).copied().unwrap_or((lx1, ly1));
                let (px2, py2) = prop_points.get(&pair.second).copied().unwrap_or((lx2, ly2));
                overlays.push(OverlayKind::Mate {
                    l: [lx1, ly1, lx2, ly2],
                    p: [px1, py1, px2, py2],
                    label: String::new(),
                });
            }
            for node_name in [&pair.first, &pair.second] {
                if let Some(net) = node_nets.get(node_name)
                    && let Some(&ni) = net_index.get(net)
                {
                    stmt_nets.insert(ni);
                }
                if let Some(&ei) = entity_by_name.get(node_name) {
                    stmt_ents.insert(ei);
                }
            }
            if let (Some(n1), Some(n2)) = (node_nets.get(&pair.first), node_nets.get(&pair.second))
                && n1 != n2
            {
                if let Some(&i1) = net_index.get(n1) {
                    nets[i1].mate = n2.clone();
                }
                if let Some(&i2) = net_index.get(n2) {
                    nets[i2].mate = n1.clone();
                }
            }
        }

        let si = statements.len();
        for &ei in &stmt_ents {
            entities[ei].statements.push(si);
        }
        statements.push(StatementItem {
            id: format!("sym-{idx}"),
            kind: "symmetry".to_owned(),
            badge: "SYM".to_owned(),
            title: corr.name.clone(),
            source: src,
            why: String::new(),
            detail: format!(
                "{kind_name} correspondence pairing {} node pair(s).",
                corr.pairs.len()
            ),
            nets: stmt_nets.into_iter().collect(),
            devices: Vec::new(),
            entities: stmt_ents.into_iter().collect(),
            overlays,
        });
    }

    // 6b. Graph Width, Spacing, SameMetal, Distance statements.
    for (idx, w) in graph.widths.iter().enumerate() {
        let ni_list: Vec<usize> = w
            .nets
            .iter()
            .filter_map(|n| net_index.get(n).copied())
            .collect();
        let rule_txt = format!("width {:.3} µm", w.nm as f64 * 1e-3);
        for &ni in &ni_list {
            nets[ni].rules.push(rule_txt.clone());
        }
        let src = origin_by_name
            .get(w.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("width-{idx}"),
            kind: "width".to_owned(),
            badge: "WID".to_owned(),
            title: format!(
                "width({}) = {:.3} µm",
                w.nets.join(", "),
                w.nm as f64 * 1e-3
            ),
            source: src,
            why: String::new(),
            detail: format!(
                "Draws segments of {} at {:.3} µm{}.",
                w.nets.join(", "),
                w.nm as f64 * 1e-3,
                if w.layers.is_empty() {
                    String::new()
                } else {
                    format!(" on {}", w.layers.join(", "))
                }
            ),
            nets: ni_list,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, sp) in graph.spacings.iter().enumerate() {
        let mut ni_list: Vec<usize> = Vec::new();
        for n in sp.a.iter().chain(&sp.b) {
            if let Some(&ni) = net_index.get(n) {
                if !ni_list.contains(&ni) {
                    ni_list.push(ni);
                }
                nets[ni].rules.push(format!("spacing {}×", sp.times));
            }
        }
        let src = origin_by_name
            .get(sp.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("space-{idx}"),
            kind: "spacing".to_owned(),
            badge: "SPC".to_owned(),
            title: format!(
                "spacing({}, {}) = {}×",
                sp.a.join(", "),
                sp.b.join(", "),
                sp.times
            ),
            source: src,
            why: String::new(),
            detail: format!(
                "Keeps metal of [{}] at least {}× minimum space from [{}].",
                sp.a.join(", "),
                sp.times,
                sp.b.join(", ")
            ),
            nets: ni_list,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, sm) in graph.same_metals.iter().enumerate() {
        let cov = match sm.coverage.as_known() {
            Some(same_metal::Coverage::NONE) => "none",
            Some(same_metal::Coverage::EQUAL) => "equal",
            _ => "unspecified",
        };
        let dev_ids: Vec<usize> = sm
            .members
            .iter()
            .filter_map(|m| device_index.get(m).copied())
            .collect();
        let overlays: Vec<OverlayKind> = dev_ids
            .iter()
            .map(|&di| OverlayKind::Band {
                l: devices[di].l_box,
                p: devices[di].p_box,
                label: format!("same_metal({cov})"),
                tone: "warn".to_owned(),
            })
            .collect();
        let src = origin_by_name
            .get(sm.name.as_str())
            .copied()
            .map(&format_origin)
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("samemetal-{idx}"),
            kind: "same_metal".to_owned(),
            badge: "MET".to_owned(),
            title: format!("same_metal([{}], {cov})", sm.members.join(", ")),
            source: src,
            why: String::new(),
            detail: format!(
                "Requires `{cov}` metal coverage over the gates of matched group [{}].",
                sm.members.join(", ")
            ),
            nets: Vec::new(),
            devices: dev_ids,
            entities: Vec::new(),
            overlays,
        });
    }
    for (idx, dist) in graph.distances.iter().enumerate() {
        let mut overlays = Vec::new();
        let mut ent_ids = Vec::new();
        let pt_of = |name: &str| -> Option<([f64; 2], [f64; 2])> {
            if let Some(&(lx, ly)) = logical.nodes.get(name) {
                let (px, py) = prop_points.get(name).copied().unwrap_or((lx, ly));
                return Some(([lx, ly], [px, py]));
            }
            if let Some(&ei) = entity_by_name.get(name) {
                let lb = entities[ei].l_box;
                let pb = entities[ei].p_box;
                return Some((
                    [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                    [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                ));
            }
            None
        };
        if let Some(&ei) = entity_by_name.get(&dist.first) {
            ent_ids.push(ei);
        }
        if let Some(&ei) = entity_by_name.get(&dist.second)
            && !ent_ids.contains(&ei)
        {
            ent_ids.push(ei);
        }
        if let (Some((l1, p1)), Some((l2, p2))) = (pt_of(&dist.first), pt_of(&dist.second)) {
            overlays.push(OverlayKind::Mate {
                l: [l1[0], l1[1], l2[0], l2[1]],
                p: [p1[0], p1[1], p2[0], p2[1]],
                label: format!("≤ {:.2} µm", dist.most as f64 * 1e-3),
            });
        }
        let src = origin_by_name
            .get(dist.name.as_str())
            .copied()
            .map(&format_origin)
            .unwrap_or_default();
        let label = if dist.label.is_empty() {
            format!(
                "distance({}, {}) ≤ {:.3} µm",
                dist.first,
                dist.second,
                dist.most as f64 * 1e-3
            )
        } else {
            dist.label.clone()
        };
        statements.push(StatementItem {
            id: format!("dist-{idx}"),
            kind: "distance".to_owned(),
            badge: "DST".to_owned(),
            title: label,
            source: src,
            why: String::new(),
            detail: format!(
                "Holds `{}` and `{}` within {:.3} µm across {}.",
                dist.first,
                dist.second,
                dist.most as f64 * 1e-3,
                if dist.across_y { "y" } else { "x" }
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays,
        });
    }

    // 6c. Statements (`rows_statements` + `expanded.statements`).
    let all_stmts = inputs
        .rows_statements
        .into_iter()
        .flat_map(|s| s.statements.iter())
        .chain(inputs.expanded.statements.iter());
    for (idx, st) in all_stmts.enumerate() {
        if let Some(item) = statement_from_proto(
            idx,
            st,
            net_index,
            device_index,
            entity_by_name,
            entities,
            devices,
            nets,
        ) {
            statements.push(item);
        }
    }

    // 6d. Meets, PassThrough, FillExclusions, Abut, PinsAt,
    //     TopToBottom, Unpaired, Tap Reaches, Guard Rings, Child MatchedGroups.
    for (idx, m) in inputs.expanded.meets.iter().enumerate() {
        let ni = net_index.get(&m.net).copied().into_iter().collect();
        let mut overlays = Vec::new();
        for cname in m.a.iter().chain(&m.b) {
            if let Some(&lr) = logical.contacts.get(cname) {
                let pr = prop_pins
                    .get(cname.as_str())
                    .and_then(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .unwrap_or(lr);
                overlays.push(OverlayKind::Band {
                    l: lr,
                    p: pr,
                    label: String::new(),
                    tone: "clear".to_owned(),
                });
            }
        }
        statements.push(StatementItem {
            id: format!("meet-{idx}"),
            kind: "meet".to_owned(),
            badge: "MEET".to_owned(),
            title: m.name.clone(),
            source: format_loc(m.start),
            why: String::new(),
            detail: format!(
                "Abutting seam pins on net `{}` ({} upper ↔ {} lower contacts).",
                m.net,
                m.a.len(),
                m.b.len()
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }
    if !inputs.expanded.passed.is_empty() {
        let ports: Vec<&str> = inputs
            .expanded
            .passed
            .iter()
            .map(|p| p.port.as_str())
            .collect();
        let ni: Vec<usize> = ports
            .iter()
            .filter_map(|p| net_index.get(*p).copied())
            .collect();
        statements.push(StatementItem {
            id: "pass-through".to_owned(),
            kind: "pass_through".to_owned(),
            badge: "PASS".to_owned(),
            title: format!("pass_through({})", ports.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Re-exports {} child cell port(s) directly as parent pins.",
                ports.len()
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, fe) in inputs.expanded.fill_exclusions.iter().enumerate() {
        let dev_ids: Vec<usize> = fe
            .members
            .iter()
            .filter_map(|m| device_index.get(m).copied())
            .collect();
        let ent_ids: Vec<usize> = fe
            .rows
            .iter()
            .filter_map(|r| {
                entity_by_name
                    .get(&format!("row.{r}"))
                    .or_else(|| entity_by_name.get(r))
                    .copied()
            })
            .collect();
        let mut overlays: Vec<OverlayKind> = dev_ids
            .iter()
            .map(|&di| OverlayKind::Band {
                l: devices[di].l_box,
                p: devices[di].p_box,
                label: "exclude_fill".to_owned(),
                tone: "warn".to_owned(),
            })
            .collect();
        overlays.extend(ent_ids.iter().map(|&ei| OverlayKind::Band {
            l: entities[ei].l_box,
            p: entities[ei].p_box,
            label: "exclude_fill".to_owned(),
            tone: "warn".to_owned(),
        }));
        let names: Vec<&str> = fe
            .members
            .iter()
            .chain(&fe.rows)
            .map(String::as_str)
            .collect();
        let joined = names.join(", ");
        let si = statements.len();
        for &ei in &ent_ids {
            entities[ei].statements.push(si);
        }
        statements.push(StatementItem {
            id: format!("fill-excl-{idx}"),
            kind: "exclude_fill".to_owned(),
            badge: "FILL".to_owned(),
            title: format!("exclude_fill({joined})"),
            source: String::new(),
            why: fe.why.trim().to_owned(),
            detail: format!(
                "Keeps foundry dummy fill off {joined} and merges their exclusions across gaps."
            ),
            nets: Vec::new(),
            devices: dev_ids,
            entities: ent_ids,
            overlays,
        });
    }
    if !inputs.expanded.abut.is_empty() {
        let mut abut_overlays = Vec::new();
        for side in &inputs.expanded.abut {
            match side.as_str() {
                "top" => abut_overlays.push(OverlayKind::HardLimit {
                    l: [cell_l[0], cell_l[3], cell_l[2], cell_l[3]],
                    p: [cell_p[0], cell_p[3], cell_p[2], cell_p[3]],
                    label: "abut top".to_owned(),
                    horizontal: true,
                    side: -1,
                }),
                "bottom" => abut_overlays.push(OverlayKind::HardLimit {
                    l: [cell_l[0], cell_l[1], cell_l[2], cell_l[1]],
                    p: [cell_p[0], cell_p[1], cell_p[2], cell_p[1]],
                    label: "abut bottom".to_owned(),
                    horizontal: true,
                    side: 1,
                }),
                "left" => abut_overlays.push(OverlayKind::HardLimit {
                    l: [cell_l[0], cell_l[1], cell_l[0], cell_l[3]],
                    p: [cell_p[0], cell_p[1], cell_p[0], cell_p[3]],
                    label: "abut left".to_owned(),
                    horizontal: false,
                    side: -1,
                }),
                "right" => abut_overlays.push(OverlayKind::HardLimit {
                    l: [cell_l[2], cell_l[1], cell_l[2], cell_l[3]],
                    p: [cell_p[2], cell_p[1], cell_p[2], cell_p[3]],
                    label: "abut right".to_owned(),
                    horizontal: false,
                    side: 1,
                }),
                _ => {}
            }
        }
        statements.push(StatementItem {
            id: "abut".to_owned(),
            kind: "abut".to_owned(),
            badge: "ABUT".to_owned(),
            title: format!("abut({})", inputs.expanded.abut.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Cell abuts neighbours on edge(s): {}.",
                inputs.expanded.abut.join(", ")
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: abut_overlays,
        });
    }
    if !inputs.expanded.pins_at.is_empty() {
        let mut desc = Vec::new();
        let mut ni = Vec::new();
        let mut pin_overlays = Vec::new();
        for p in &inputs.expanded.pins_at {
            let pos = match p.at.as_option().and_then(|l| l.value.as_ref()) {
                Some(units_rust_proto::ledare::length::Value::Nm(nm)) => {
                    format!("{:.2} µm", *nm as f64 * 1e-3)
                }
                Some(units_rust_proto::ledare::length::Value::Um(um)) => {
                    format!("{um:.2} µm")
                }
                None => "?".to_owned(),
            };
            let tag = format!("{}={pos}", p.port);
            desc.push(tag.clone());
            if let Some(&idx) = net_index.get(&p.port) {
                ni.push(idx);
                for v in vias {
                    if v.net == Some(idx)
                        && matches!(v.kind.as_str(), "top" | "bot" | "left" | "right")
                    {
                        pin_overlays.push(OverlayKind::Badge {
                            l: [v.lx, v.ly],
                            p: [v.px, v.py],
                            label: tag.clone(),
                            tone: "info".to_owned(),
                        });
                    }
                }
            }
        }
        statements.push(StatementItem {
            id: "pins-at".to_owned(),
            kind: "pins_at".to_owned(),
            badge: "PIN".to_owned(),
            title: format!("pins_at({})", desc.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Fixes boundary port pin coordinate(s): {}.",
                desc.join(", ")
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: pin_overlays,
        });
    }
    if inputs.expanded.top_to_bottom {
        statements.push(StatementItem {
            id: "top-to-bottom".to_owned(),
            kind: "top_to_bottom".to_owned(),
            badge: "SYM".to_owned(),
            title: "top_to_bottom fill mirroring".to_owned(),
            source: String::new(),
            why: String::new(),
            detail: "Asks for dummy fill mirrored across the drawn box's middle row (across both \
                     x = 0 and the middle row inside the symmetric band, and across the middle \
                     row alone beyond it; no check on the drawn geometry)."
                .to_owned(),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, up) in inputs.expanded.unpaired.iter().enumerate() {
        let mut overlays = Vec::new();
        if let Some(&lr) = logical.contacts.get(&up.contact) {
            let pr = prop_pins
                .get(up.contact.as_str())
                .and_then(|s| s.rect.as_option())
                .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                .unwrap_or(lr);
            overlays.push(OverlayKind::Badge {
                l: [(lr[0] + lr[2]) * 0.5, (lr[1] + lr[3]) * 0.5],
                p: [(pr[0] + pr[2]) * 0.5, (pr[1] + pr[3]) * 0.5],
                label: "unpaired".to_owned(),
                tone: "warn".to_owned(),
            });
        }
        statements.push(StatementItem {
            id: format!("unpaired-{idx}"),
            kind: "unpaired".to_owned(),
            badge: "WARN".to_owned(),
            title: format!("Unpaired pin: {}", up.pin),
            source: format_loc(up.start),
            why: String::new(),
            detail: unpaired_detail(up),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }

    // Tap-distance latch-up reaches (`Rows.reaches` & `Rows.stepped`).
    for (idx, reach) in rows_prop.reaches.iter().enumerate() {
        let mut ent_ids = Vec::new();
        let mut overlays = Vec::new();
        if let (Some(&e_lo), Some(&e_hi)) = (
            entity_by_name.get(&reach.lower),
            entity_by_name.get(&reach.upper),
        ) {
            ent_ids.push(e_lo);
            if e_hi != e_lo {
                ent_ids.push(e_hi);
            }
            let lb_lo = entities[e_lo].l_box;
            let lb_hi = entities[e_hi].l_box;
            let pb_lo = entities[e_lo].p_box;
            let pb_hi = entities[e_hi].p_box;
            overlays.push(OverlayKind::Band {
                l: [
                    lb_lo[0].min(lb_hi[0]),
                    lb_lo[1].min(lb_hi[1]),
                    lb_lo[2].max(lb_hi[2]),
                    lb_lo[3].max(lb_hi[3]),
                ],
                p: [
                    pb_lo[0].min(pb_hi[0]),
                    pb_lo[1].min(pb_hi[1]),
                    pb_lo[2].max(pb_hi[2]),
                    pb_lo[3].max(pb_hi[3]),
                ],
                label: format!("tap ≤ {:.1} µm", reach.most as f64 * 1e-3),
                tone: "info".to_owned(),
            });
        }
        statements.push(StatementItem {
            id: format!("reach-{idx}"),
            kind: "tap_reach".to_owned(),
            badge: "TAP".to_owned(),
            title: format!(
                "Tap reach {} ↔ {} ≤ {:.2} µm",
                reach.lower,
                reach.upper,
                reach.most as f64 * 1e-3
            ),
            source: String::new(),
            why: reach.reason.trim().to_owned(),
            detail: format!(
                "Latch-up reach keeps row `{}` within {:.2} µm of `{}`.",
                reach.upper,
                reach.most as f64 * 1e-3,
                reach.lower
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays,
        });
    }
    for (idx, stepped) in rows_prop.stepped.iter().enumerate() {
        let ent_ids = entity_by_name
            .get(&stepped.row)
            .copied()
            .into_iter()
            .collect();
        let limits: Vec<String> = stepped
            .steps
            .iter()
            .map(|s| format!("{:.1} µm", s.limit as f64 * 1e-3))
            .collect();
        statements.push(StatementItem {
            id: format!("stepped-reach-{idx}"),
            kind: "tap_reach".to_owned(),
            badge: "TAP".to_owned(),
            title: format!("Stepped tap reach on {}", stepped.row),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Row `{}` uses {} stepped latch-up limit(s): {}.",
                stepped.row,
                stepped.steps.len(),
                limits.join(", ")
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays: Vec::new(),
        });
    }

    // Guard rings declared on tap rows (`Declarations` `Taps.ring`).
    if let Some(decl) = inputs.declarations {
        let mut rings: BTreeMap<String, (String, Vec<String>, String, String)> = BTreeMap::new();
        for frame in &decl.frames {
            for row in &frame.rows {
                if let Some(declared_row::Row::Taps(t)) = &row.row
                    && !t.ring.is_empty()
                {
                    let entry = rings.entry(t.ring.clone()).or_insert_with(|| {
                        (
                            t.net.clone(),
                            Vec::new(),
                            t.around.clone(),
                            t.source.clone().unwrap_or_default(),
                        )
                    });
                    entry.1.push(t.name.clone());
                }
            }
        }
        for (idx, (rname, (rnet, rrows, around, src))) in rings.into_iter().enumerate() {
            let ent_ids: Vec<usize> = rrows
                .iter()
                .filter_map(|r| entity_by_name.get(r).copied())
                .collect();
            let mut overlays = Vec::new();
            if !ent_ids.is_empty() {
                let mut lb = [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ];
                let mut pb = lb;
                for &ei in &ent_ids {
                    let e = &entities[ei];
                    lb[0] = lb[0].min(e.l_box[0] - 8.0);
                    lb[1] = lb[1].min(e.l_box[1] - 4.0);
                    lb[2] = lb[2].max(e.l_box[2] + 8.0);
                    lb[3] = lb[3].max(e.l_box[3] + 4.0);
                    pb[0] = pb[0].min(e.p_box[0] - 300.0);
                    pb[1] = pb[1].min(e.p_box[1] - 200.0);
                    pb[2] = pb[2].max(e.p_box[2] + 300.0);
                    pb[3] = pb[3].max(e.p_box[3] + 200.0);
                }
                overlays.push(OverlayKind::Band {
                    l: lb,
                    p: pb,
                    label: format!("guard ring {rname} ({rnet})"),
                    tone: "clear".to_owned(),
                });
            }
            let ni = net_index.get(&rnet).copied().into_iter().collect();
            statements.push(StatementItem {
                id: format!("ring-{idx}"),
                kind: "guard_ring".to_owned(),
                badge: "RING".to_owned(),
                title: format!("Guard ring {rname} ({rnet})"),
                source: src,
                why: String::new(),
                detail: format!(
                    "Guard ring `{rname}` tied to `{rnet}` via tap row(s) [{}]{}.",
                    rrows.join(", "),
                    if around.is_empty() {
                        String::new()
                    } else {
                        format!(" around `{around}`")
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            });
        }
    }

    // Placed child blocks' matched groups (`Rows.matched_groups`).
    for (idx, mg) in rows_prop.matched_groups.iter().enumerate() {
        let mut flags = Vec::new();
        if mg.no_unrelated_conductors {
            flags.push("no unrelated conductors");
        }
        if mg.equal_metal_coverage {
            flags.push("equal metal coverage");
        }
        let mut overlays = Vec::new();
        for member in &mg.held {
            for ch in &member.channels {
                let pr = [ch.x0 as f64, ch.y0 as f64, ch.x1 as f64, ch.y1 as f64];
                let lr = map_prop_rect_to_logical(pr, logical, rows_prop);
                overlays.push(OverlayKind::Band {
                    l: lr,
                    p: pr,
                    label: String::new(),
                    tone: "warn".to_owned(),
                });
            }
        }
        statements.push(StatementItem {
            id: format!("child-matched-{idx}"),
            kind: "matched_group".to_owned(),
            badge: "MCH".to_owned(),
            title: format!("Child matched group {}", mg.group),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Placed block matched group [{}]{}.",
                mg.members.join(", "),
                if flags.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", flags.join(", "))
                }
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }

    // Collect `Contact.no_cuts` restrictions for static summary.
    let mut no_cut_notes: Vec<String> = Vec::new();
    for row in &rows_prop.rows {
        for c in &row.contacts {
            for nc in &c.no_cuts {
                no_cut_notes.push(format!("{}: no {} ({})", c.name, nc.cut, nc.why.trim()));
            }
        }
    }

    // 6e. Lowering choices (`Drawn.choices` & `Drawn.cuts_kept` & `Drawn.end_rooms`).
    let mut rooms_decided = 0usize;
    let mut cuts_kept_count = 0usize;
    let mut open_orders_taken = 0usize;
    let mut sides_taken_count = 0usize;
    let mut end_rooms_count = 0usize;

    if let Some(drawn) = inputs.drawn {
        for (idx, ck) in drawn.cuts_kept.iter().enumerate() {
            cuts_kept_count += 1;
            statements.push(StatementItem {
                id: format!("cut-kept-{idx}"),
                kind: "cut_kept".to_owned(),
                badge: "1×".to_owned(),
                title: format!("Kept 1-cut: {}", ck.choice),
                source: String::new(),
                why: ck.why.trim().to_owned(),
                detail: format!("Lowering kept `{}` at a single cut.", ck.choice),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            });
        }

        if !drawn.end_rooms.is_empty() {
            end_rooms_count = drawn.end_rooms.len();
            let mut end_overlays = Vec::new();
            let mut end_ents = Vec::new();
            for owned in &drawn.end_rooms {
                if let Some(s) = owned.shape.as_option()
                    && let Some(r) = s.rect.as_option()
                {
                    let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                    let lr = if let Some(&ei) = entity_by_name.get(&owned.owner) {
                        if !end_ents.contains(&ei) {
                            end_ents.push(ei);
                        }
                        let lb = entities[ei].l_box;
                        entities[ei].overlays.push(OverlayKind::Band {
                            l: [lb[0] - 2.0, lb[1] - 2.0, lb[2] + 2.0, lb[3] + 2.0],
                            p: pr,
                            label: format!("end_room({})", s.layer),
                            tone: "warn".to_owned(),
                        });
                        [lb[0] - 2.0, lb[1] - 2.0, lb[2] + 2.0, lb[3] + 2.0]
                    } else {
                        map_prop_rect_to_logical(pr, logical, rows_prop)
                    };
                    end_overlays.push(OverlayKind::Band {
                        l: lr,
                        p: pr,
                        label: String::new(),
                        tone: "warn".to_owned(),
                    });
                }
            }
            statements.push(StatementItem {
                id: "end-rooms".to_owned(),
                kind: "end_rooms".to_owned(),
                badge: "PAD".to_owned(),
                title: format!("Kept end-pad rooms ({end_rooms_count})"),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Lowering reserved {end_rooms_count} end-pad keepout room(s) for finish-stage pad drawing."
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: end_ents,
                overlays: end_overlays,
            });
        }

        if let Some(ch) = drawn.choices.as_option() {
            let mut solver_room_ents = Vec::new();
            let mut solver_room_overlays = Vec::new();
            let mut solver_room_notes = Vec::new();
            for room in &ch.rooms {
                let way_txt = match room.way.as_known() {
                    Some(cut_choice::Way::X) => "2×X",
                    Some(cut_choice::Way::Y) => "2×Y",
                    Some(cut_choice::Way::ONE_CUT) => "1×",
                    _ => "?",
                };
                let mode_txt = room_mode_label(room.mode);
                for rv in &room.vias {
                    if let Some(&ei) = entity_by_name.get(&rv.via) {
                        entities[ei].prop_note.push_str(&format!(
                            " Cut choice: {way_txt} ({mode_txt}, `{}`).",
                            room.choice
                        ));
                        if !room.stated {
                            if !solver_room_ents.contains(&ei) {
                                solver_room_ents.push(ei);
                            }
                            let lb = entities[ei].l_box;
                            let pb = entities[ei].p_box;
                            solver_room_overlays.push(OverlayKind::Badge {
                                l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                                p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                                label: way_txt.to_owned(),
                                tone: "info".to_owned(),
                            });
                        }
                    }
                }
                if !room.stated {
                    rooms_decided += 1;
                    if solver_room_notes.len() < 8 {
                        solver_room_notes.push(format!("{}: {way_txt} ({mode_txt})", room.choice));
                    }
                }
            }
            if rooms_decided > 0 {
                statements.push(StatementItem {
                    id: "solver-rooms".to_owned(),
                    kind: "cut_rooms".to_owned(),
                    badge: "CUT".to_owned(),
                    title: format!("Solver via-cut choices ({rooms_decided})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering decided {} via cut room(s): {}{}.",
                        rooms_decided,
                        solver_room_notes.join("; "),
                        if rooms_decided > solver_room_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: solver_room_ents,
                    overlays: solver_room_overlays,
                });
            }

            let open_orders: Vec<_> = ch.orders.iter().filter(|o| o.open && !o.stated).collect();
            open_orders_taken = open_orders.len();
            if !open_orders.is_empty() {
                let mut ord_notes = Vec::new();
                let mut ord_overlays = Vec::new();
                let mut ord_ents = Vec::new();
                for ot in &open_orders {
                    let Some(ord) = ot.order.as_option() else {
                        continue;
                    };
                    let rel = format_ordered_relation(ord.relation.as_known());
                    if ord_notes.len() < 6 {
                        ord_notes.push(format!("{} {rel} {}", ord.first, ord.second));
                    }
                    if let (Some(&e1), Some(&e2)) = (
                        entity_by_name.get(&ord.first),
                        entity_by_name.get(&ord.second),
                    ) {
                        if !ord_ents.contains(&e1) {
                            ord_ents.push(e1);
                        }
                        if !ord_ents.contains(&e2) {
                            ord_ents.push(e2);
                        }
                        let b1l = entities[e1].l_box;
                        let b2l = entities[e2].l_box;
                        let b1p = entities[e1].p_box;
                        let b2p = entities[e2].p_box;
                        ord_overlays.push(OverlayKind::OrderArrow {
                            l: [
                                (b1l[0] + b1l[2]) * 0.5,
                                (b1l[1] + b1l[3]) * 0.5,
                                (b2l[0] + b2l[2]) * 0.5,
                                (b2l[1] + b2l[3]) * 0.5,
                            ],
                            p: [
                                (b1p[0] + b1p[2]) * 0.5,
                                (b1p[1] + b1p[3]) * 0.5,
                                (b2p[0] + b2p[2]) * 0.5,
                                (b2p[1] + b2p[3]) * 0.5,
                            ],
                            label: rel.to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "solver-orders".to_owned(),
                    kind: "order_taken".to_owned(),
                    badge: "ORD".to_owned(),
                    title: format!("Solver-chosen open orders ({open_orders_taken})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering completed {} open spatial order(s): {}{}.",
                        open_orders_taken,
                        ord_notes.join("; "),
                        if open_orders_taken > ord_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: ord_ents,
                    overlays: ord_overlays,
                });
            }

            if !ch.sides.is_empty() {
                sides_taken_count = ch.sides.len();
                let mut side_notes = Vec::new();
                let mut side_ents = Vec::new();
                let mut side_overlays = Vec::new();
                for sd in &ch.sides {
                    let rel = format_ordered_relation(sd.relation.as_known());
                    if side_notes.len() < 6 {
                        side_notes.push(format!("{}({}) {rel} {}", sd.via, sd.layer, sd.other));
                    }
                    if let Some(&ei) = entity_by_name.get(&sd.via) {
                        entities[ei]
                            .prop_note
                            .push_str(&format!(" Pad side ({}): {rel} `{}`.", sd.layer, sd.other));
                        if !side_ents.contains(&ei) {
                            side_ents.push(ei);
                        }
                        let lb = entities[ei].l_box;
                        let pb = entities[ei].p_box;
                        side_overlays.push(OverlayKind::Badge {
                            l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                            p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                            label: rel.to_owned(),
                            tone: "info".to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "solver-sides".to_owned(),
                    kind: "side_taken".to_owned(),
                    badge: "SIDE".to_owned(),
                    title: format!("Solver via-pad sides ({sides_taken_count})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering chose {} via pad side(s): {}{}.",
                        sides_taken_count,
                        side_notes.join("; "),
                        if sides_taken_count > side_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: side_ents,
                    overlays: side_overlays,
                });
            }

            for (idx, fg) in ch.frame_gaps.iter().enumerate() {
                let stated = format_gap(fg.stated.as_option());
                let mut fg_overlays = Vec::new();
                if let (Some(fl), Some(fr)) = (
                    frames.iter().find(|f| f.name == fg.left),
                    frames.iter().find(|f| f.name == fg.right),
                ) {
                    let ly0 = fl.l[1].min(fr.l[1]);
                    let ly1 = fl.l[3].max(fr.l[3]);
                    let py0 = fl.p[1].min(fr.p[1]);
                    let py1 = fl.p[3].max(fr.p[3]);
                    fg_overlays.push(OverlayKind::Band {
                        l: [fl.l[2].min(fr.l[0]), ly0, fl.l[2].max(fr.l[0]), ly1],
                        p: [fl.p[2].min(fr.p[0]), py0, fl.p[2].max(fr.p[0]), py1],
                        label: format!("↔ {:.2} µm", fg.nm as f64 * 1e-3),
                        tone: "clear".to_owned(),
                    });
                }
                statements.push(StatementItem {
                    id: format!("frame-gap-{idx}"),
                    kind: "gap".to_owned(),
                    badge: "GAP".to_owned(),
                    title: format!(
                        "Frame gap {} ↔ {}: {:.3} µm",
                        fg.left,
                        fg.right,
                        fg.nm as f64 * 1e-3
                    ),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowered gap between frames `{}` and `{}` is {:.3} µm (stated: {stated}).",
                        fg.left,
                        fg.right,
                        fg.nm as f64 * 1e-3
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: Vec::new(),
                    overlays: fg_overlays,
                });
            }
            let non_trivial_gaps: Vec<_> = ch.gaps.iter().filter(|g| g.nm > 0).collect();
            if !non_trivial_gaps.is_empty() {
                let summary: Vec<String> = non_trivial_gaps
                    .iter()
                    .take(6)
                    .map(|g| format!("{}–{}: {:.2} µm", g.upper, g.lower, g.nm as f64 * 1e-3))
                    .collect();
                let mut gap_ents = Vec::new();
                let mut gap_overlays = Vec::new();
                for g in &non_trivial_gaps {
                    let upper_ei = entity_by_name.get(g.upper.as_str()).copied();
                    let lower_ei = entity_by_name.get(g.lower.as_str()).copied();
                    for ei in [upper_ei, lower_ei].into_iter().flatten() {
                        if !gap_ents.contains(&ei) {
                            gap_ents.push(ei);
                        }
                    }
                    if let (Some(u), Some(l)) = (upper_ei, lower_ei) {
                        let ub_l = entities[u].l_box;
                        let lb_l = entities[l].l_box;
                        let ub_p = entities[u].p_box;
                        let lb_p = entities[l].p_box;
                        let lx0 = ub_l[0].min(lb_l[0]);
                        let lx1 = ub_l[2].max(lb_l[2]);
                        let ly0 = lb_l[3].min(ub_l[1]);
                        let ly1 = lb_l[3].max(ub_l[1]);
                        let px0 = ub_p[0].min(lb_p[0]);
                        let px1 = ub_p[2].max(lb_p[2]);
                        let py0 = lb_p[3].min(ub_p[1]);
                        let py1 = lb_p[3].max(ub_p[1]);
                        gap_overlays.push(OverlayKind::Band {
                            l: [lx0, ly0, lx1, ly1],
                            p: [px0, py0, px1, py1],
                            label: format!("↕ {:.2} µm", g.nm as f64 * 1e-3),
                            tone: "clear".to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "row-gaps".to_owned(),
                    kind: "gap".to_owned(),
                    badge: "GAP".to_owned(),
                    title: format!("Decided row gaps ({})", non_trivial_gaps.len()),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering decided {} row gaps: {}{}.",
                        non_trivial_gaps.len(),
                        summary.join("; "),
                        if non_trivial_gaps.len() > 6 {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: gap_ents,
                    overlays: gap_overlays,
                });
            }
        }
    }

    let anchored_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Anchored)
        .count();
    let slot_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Slot)
        .count();
    let free_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Free)
        .count();
    let via_count = graph
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, Some(node::Kind::Via(_))))
        .count();
    let stats = SummaryStats {
        row_count: logical.rows.len(),
        track_count: logical.tracks.len(),
        anchored_columns,
        slot_columns,
        free_columns,
        via_count,
        segment_count: graph.segments.len(),
        unordered_pairs: logical.unordered_column_pairs,
        unpaired_pins: inputs.expanded.unpaired.len(),
        rooms_decided,
        cuts_kept: cuts_kept_count,
        open_orders_taken,
        sides_taken: sides_taken_count,
        end_rooms_count,
        no_cut_notes,
        order_conflicts: logical.order_conflicts.clone(),
        contact_pairs: logical.contact_pairs,
        contacts_reversed: logical.contacts_reversed,
        contacts_off_mapping: logical.contacts_off_mapping,
    };
    (statements, stats)
}

pub(super) fn dedup_preserve(list: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    list.retain(|item| seen.insert(item.clone()));
}

#[allow(clippy::too_many_arguments)]
fn statement_from_proto(
    idx: usize,
    st: &statements_rust_proto::ledare::Statement,
    net_index: &BTreeMap<String, usize>,
    device_index: &BTreeMap<String, usize>,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &[EntityItem],
    devices: &[DeviceItem],
    nets: &mut [NetItem],
) -> Option<StatementItem> {
    match st.kind.as_ref()? {
        statement::Kind::Cleared(c) => {
            let ent_ids: Vec<usize> = c
                .rows
                .iter()
                .filter_map(|r| entity_by_name.get(r).copied())
                .collect();
            let overlays: Vec<OverlayKind> = ent_ids
                .iter()
                .map(|&ei| OverlayKind::Band {
                    l: entities[ei].l_box,
                    p: entities[ei].p_box,
                    label: format!("clear({})", entities[ei].name),
                    tone: "clear".to_owned(),
                })
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "cleared".to_owned(),
                badge: "CLR".to_owned(),
                title: format!("clear({})", c.rows.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Keeps unrelated routing metal clear above transistor gates of {}.",
                    c.rows.join(", ")
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            })
        }
        statement::Kind::Shielded(sh) => {
            let mut ni: Vec<usize> = Vec::new();
            if let Some(&i) = net_index.get(&sh.net) {
                ni.push(i);
                nets[i].rules.push(format!("shielded by {}", sh.by));
            }
            if let Some(&i) = net_index.get(&sh.by)
                && !ni.contains(&i)
            {
                ni.push(i);
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "shielded".to_owned(),
                badge: "SHD".to_owned(),
                title: format!("shield({}, by = {})", sh.net, sh.by),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Shields net `{}` with flanking `{}` conductors.",
                    sh.net, sh.by
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::SingleCuts(sc) => {
            let ni: Vec<usize> = sc
                .nets
                .iter()
                .filter_map(|n| net_index.get(n).copied())
                .collect();
            for &i in &ni {
                nets[i].rules.push("single_cuts".to_owned());
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "single_cuts".to_owned(),
                badge: "1×".to_owned(),
                title: format!("single_cuts([{}])", sc.nets.join(", ")),
                source: String::new(),
                why: sc.why.as_deref().unwrap_or("").trim().to_owned(),
                detail: format!(
                    "Allows single-cut vias on [{}]{}.",
                    sc.nets.join(", "),
                    if sc.at.is_empty() {
                        String::new()
                    } else {
                        format!(" at {}", sc.at.join(", "))
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::TwoCuts(tc) => {
            let axis = match tc.along.as_known() {
                Some(two_cuts::Axis::X) => " along x",
                Some(two_cuts::Axis::Y) => " along y",
                _ => "",
            };
            let ent_ids: Vec<usize> = tc
                .at
                .iter()
                .filter_map(|v| entity_by_name.get(v).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "two_cuts".to_owned(),
                badge: "2×".to_owned(),
                title: format!("two_cuts({}){axis}", tc.at.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!("Requires two-cut vias at {}{axis}.", tc.at.join(", ")),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays: Vec::new(),
            })
        }
        statement::Kind::Spaced(sp) => {
            let mut ni = Vec::new();
            for n in sp.a.iter().chain(&sp.b) {
                if let Some(&i) = net_index.get(n)
                    && !ni.contains(&i)
                {
                    ni.push(i);
                }
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "spaced".to_owned(),
                badge: "SPC".to_owned(),
                title: format!(
                    "spacing({}, {}) = {}×",
                    sp.a.join(", "),
                    sp.b.join(", "),
                    sp.times
                ),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Keeps [{}] at least {}× minimum space from [{}].",
                    sp.a.join(", "),
                    sp.times,
                    sp.b.join(", ")
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::Widened(w) => {
            let ni: Vec<usize> = w
                .nets
                .iter()
                .filter_map(|n| net_index.get(n).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "widened".to_owned(),
                badge: "WID".to_owned(),
                title: format!(
                    "width({}) = {:.3} µm",
                    w.nets.join(", "),
                    w.nm as f64 * 1e-3
                ),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Draws [{}] at {:.3} µm{}.",
                    w.nets.join(", "),
                    w.nm as f64 * 1e-3,
                    if w.layers.is_empty() {
                        String::new()
                    } else {
                        format!(" on {}", w.layers.join(", "))
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::SameMetal(sm) => {
            let cov = match sm.coverage.as_known() {
                Some(statements_rust_proto::ledare::same_metal::Coverage::NONE) => "none",
                Some(statements_rust_proto::ledare::same_metal::Coverage::EQUAL) => "equal",
                _ => "unspecified",
            };
            let dev_ids: Vec<usize> = sm
                .members
                .iter()
                .filter_map(|m| device_index.get(m).copied())
                .collect();
            let overlays: Vec<OverlayKind> = dev_ids
                .iter()
                .map(|&di| OverlayKind::Band {
                    l: devices[di].l_box,
                    p: devices[di].p_box,
                    label: format!("same_metal({cov})"),
                    tone: "warn".to_owned(),
                })
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "same_metal".to_owned(),
                badge: "MET".to_owned(),
                title: format!("same_metal([{}], {cov})", sm.members.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Requires `{cov}` metal coverage over gates of [{}].",
                    sm.members.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays,
            })
        }
        statement::Kind::Ordered(ord) => {
            let rel = format_ordered_relation(ord.relation.as_known());
            let mut ent_ids = Vec::new();
            let mut overlays = Vec::new();
            if let (Some(&e1), Some(&e2)) = (
                entity_by_name.get(&ord.first),
                entity_by_name.get(&ord.second),
            ) {
                ent_ids.push(e1);
                if e2 != e1 {
                    ent_ids.push(e2);
                }
                let b1l = entities[e1].l_box;
                let b2l = entities[e2].l_box;
                let b1p = entities[e1].p_box;
                let b2p = entities[e2].p_box;
                overlays.push(OverlayKind::OrderArrow {
                    l: [
                        (b1l[0] + b1l[2]) * 0.5,
                        (b1l[1] + b1l[3]) * 0.5,
                        (b2l[0] + b2l[2]) * 0.5,
                        (b2l[1] + b2l[3]) * 0.5,
                    ],
                    p: [
                        (b1p[0] + b1p[2]) * 0.5,
                        (b1p[1] + b1p[3]) * 0.5,
                        (b2p[0] + b2p[2]) * 0.5,
                        (b2p[1] + b2p[3]) * 0.5,
                    ],
                    label: rel.to_owned(),
                });
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "ordered".to_owned(),
                badge: "ORD".to_owned(),
                title: format!("order({} {rel} {})", ord.first, ord.second),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Pinned spatial order: `{}` {rel} `{}`{}.",
                    ord.first,
                    ord.second,
                    if ord.layers.is_empty() {
                        String::new()
                    } else {
                        format!(" on {}", ord.layers.join(", "))
                    }
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            })
        }
        statement::Kind::Sided(sd) => {
            let rel = format_ordered_relation(sd.relation.as_known());
            let ent_ids = entity_by_name.get(&sd.via).copied().into_iter().collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "sided".to_owned(),
                badge: "SIDE".to_owned(),
                title: format!("side({}({}) {rel} {})", sd.via, sd.layer, sd.other),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Pins via `{}` pads on {} {rel} `{}`.",
                    sd.via, sd.layer, sd.other
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays: Vec::new(),
            })
        }
        statement::Kind::Alike(al) => {
            let pairs: Vec<String> = al
                .gaps
                .iter()
                .map(|g| format!("{}–{}", g.upper, g.lower))
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "alike".to_owned(),
                badge: "EQ".to_owned(),
                title: format!("alike({})", pairs.join(", ")),
                source: String::new(),
                why: al.why.trim().to_owned(),
                detail: format!("Holds row gaps equal: {}.", pairs.join(", ")),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::LeastWidths(r) => {
            relaxation_stmt(idx, "least_widths", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoEndPads(r) => {
            relaxation_stmt(idx, "no_end_pads", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastSpaces(r) => {
            relaxation_stmt(idx, "least_spaces", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastEndCaps(r) => {
            relaxation_stmt(idx, "least_end_caps", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastEnclosures(r) => {
            relaxation_stmt(idx, "least_enclosures", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoNotchFill(r) => {
            relaxation_stmt(idx, "no_notch_fill", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoMatchedEnclosures(nm) => {
            let dev_ids: Vec<usize> = nm
                .devices
                .iter()
                .filter_map(|d| device_index.get(d).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "no_matched_enclosures".to_owned(),
                badge: "RLX".to_owned(),
                title: format!("no_matched_enclosures([{}])", nm.devices.join(", ")),
                source: String::new(),
                why: nm.why.as_deref().unwrap_or("").trim().to_owned(),
                detail: format!(
                    "Uses minimum via enclosures instead of matched-device enclosures on {}.",
                    nm.devices.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::AllowUnrelatedConductors(au) => {
            let dev_ids: Vec<usize> = au
                .members
                .iter()
                .filter_map(|d| device_index.get(d).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "allow_unrelated_conductors".to_owned(),
                badge: "RLX".to_owned(),
                title: format!("allow_unrelated_conductors([{}])", au.members.join(", ")),
                source: String::new(),
                why: au.why.trim().to_owned(),
                detail: format!(
                    "Permits unrelated routing conductors over gates of [{}].",
                    au.members.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
    }
}

fn relaxation_stmt(
    idx: usize,
    kind: &str,
    badge: &str,
    r: &RelaxationStatement,
    net_index: &BTreeMap<String, usize>,
    entity_by_name: &BTreeMap<String, usize>,
) -> Option<StatementItem> {
    let at_entities: Vec<usize> =
        r.at.iter()
            .filter_map(|v| entity_by_name.get(v).copied())
            .collect();
    // When `at` restricts a `no_end_pads` statement to specific vias, highlight
    // those vias instead of illuminating the entire net.
    let ni: Vec<usize> = if at_entities.is_empty() {
        r.nets
            .iter()
            .filter_map(|n| net_index.get(n).copied())
            .collect()
    } else {
        Vec::new()
    };
    let mut parts: Vec<String> = Vec::new();
    if !r.nets.is_empty() {
        parts.push(r.nets.join(", "));
    }
    if !r.layers.is_empty() {
        parts.push(format!("layers=[{}]", r.layers.join(", ")));
    }
    if !r.at.is_empty() {
        parts.push(format!("at=[{}]", r.at.join(", ")));
    }
    let scope = if parts.is_empty() {
        "cell".to_owned()
    } else {
        parts.join(", ")
    };
    Some(StatementItem {
        id: format!("stmt-{idx}"),
        kind: kind.to_owned(),
        badge: badge.to_owned(),
        title: format!("{kind}({scope})"),
        source: String::new(),
        why: r.why.trim().to_owned(),
        detail: format!("Guideline relaxation `{kind}` scoped to {scope}."),
        nets: ni,
        devices: Vec::new(),
        entities: at_entities,
        overlays: Vec::new(),
    })
}

fn format_ordered_relation(rel: Option<ordered::Relation>) -> &'static str {
    match rel {
        Some(ordered::Relation::LEFT_OF) => "left_of",
        Some(ordered::Relation::RIGHT_OF) => "right_of",
        Some(ordered::Relation::BELOW) => "below",
        Some(ordered::Relation::ABOVE) => "above",
        Some(ordered::Relation::RELATION_UNSPECIFIED) | None => "near",
    }
}

fn format_gap(g: Option<&placed_rust_proto::ledare::rows::Gap>) -> String {
    match g.and_then(|g| g.gap.as_ref()) {
        Some(gap::Gap::Nm(nm)) => format!("exact {:.3} µm", *nm as f64 * 1e-3),
        Some(gap::Gap::AtLeast(0)) => "auto".to_owned(),
        Some(gap::Gap::AtLeast(nm)) => format!("at least {:.3} µm", *nm as f64 * 1e-3),
        None => "auto".to_owned(),
    }
}

fn unpaired_detail(up: &expansion_rust_proto::ledare::stick::UnpairedPin) -> String {
    let reason = up.reason.trim();
    if reason.is_empty() {
        format!(
            "{} has no mirror image under `{}` as placed.",
            up.pin, up.statement
        )
    } else {
        let trimmed = reason.trim_end_matches('.');
        format!(
            "{} is unpaired under `{}` as placed: {trimmed}.",
            up.pin, up.statement
        )
    }
}

/// Display label for a decoded `RoomTaken.mode` enum value. Unrecognized
/// values (such as retired wire value `2` from pre-removal binary reports)
/// display as `"unknown"` rather than falling through to `"auto"`.
fn room_mode_label(mode: buffa::EnumValue<room_taken::Mode>) -> &'static str {
    match mode.as_known() {
        Some(room_taken::Mode::AUTO) => "auto",
        Some(room_taken::Mode::STATED) => "stated",
        _ => "unknown",
    }
}

pub(super) fn compute_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

pub(super) fn byte_to_line(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(i) => i + 1,
        Err(i) => i.max(1),
    }
}

#[cfg(test)]
mod tests {
    use expansion_rust_proto::ledare::stick::UnpairedPin;
    use placed_rust_proto::ledare::rows::{Gap, gap};

    use super::{
        byte_to_line, compute_line_starts, dedup_preserve, format_gap, room_mode_label,
        unpaired_detail,
    };

    #[test]
    fn maps_byte_offsets_to_one_based_lines() {
        let starts = compute_line_starts("first\nsecond\nthird");
        assert_eq!(starts, vec![0, 6, 13]);
        assert_eq!(byte_to_line(&starts, 0), 1);
        assert_eq!(byte_to_line(&starts, 5), 1);
        assert_eq!(byte_to_line(&starts, 6), 2);
        assert_eq!(byte_to_line(&starts, 13), 3);
        assert_eq!(byte_to_line(&starts, 99), 3);
    }

    #[test]
    fn deduplicates_in_insertion_order_and_formats_gaps() {
        let mut items = vec![
            "b".to_owned(),
            "a".to_owned(),
            "b".to_owned(),
            "c".to_owned(),
        ];
        dedup_preserve(&mut items);
        assert_eq!(items, vec!["b", "a", "c"]);

        let g = Gap {
            gap: Some(gap::Gap::AtLeast(250)),
            ..Default::default()
        };
        assert_eq!(format_gap(Some(&g)), "at least 0.250 µm");
    }

    #[test]
    fn unpaired_detail_uses_reason_when_present() {
        let plain = UnpairedPin {
            pin: "pair.out.sd.1".to_owned(),
            statement: "mirror_x".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            unpaired_detail(&plain),
            "pair.out.sd.1 has no mirror image under `mirror_x` as placed."
        );

        let stacked = UnpairedPin {
            pin: "a's pin g, of \"g\", in `upper`".to_owned(),
            statement: "mirror_y".to_owned(),
            reason: "multiple pins share its layer and x interval, and a mirror_y's vertical \
                     centre is unknown at expansion"
                .to_owned(),
            ..Default::default()
        };
        assert_eq!(
            unpaired_detail(&stacked),
            "a's pin g, of \"g\", in `upper` is unpaired under `mirror_y` as placed: multiple \
             pins share its layer and x interval, and a mirror_y's vertical centre is unknown at \
             expansion."
        );

        let with_period = UnpairedPin {
            pin: "p".to_owned(),
            statement: "half_turn".to_owned(),
            reason: "multiple pins share its layer and exact reflected window.".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            unpaired_detail(&with_period),
            "p is unpaired under `half_turn` as placed: multiple pins share its layer and exact \
             reflected window."
        );
    }

    #[test]
    fn room_mode_label_reports_unknown_for_unrecognized_values() {
        use buffa::EnumValue;
        use lowering_rust_proto::ledare::lowering::room_taken;

        assert_eq!(
            room_mode_label(EnumValue::from(room_taken::Mode::AUTO)),
            "auto"
        );
        assert_eq!(
            room_mode_label(EnumValue::from(room_taken::Mode::STATED)),
            "stated"
        );
        assert_eq!(
            room_mode_label(EnumValue::from(room_taken::Mode::MODE_UNSPECIFIED)),
            "unknown"
        );
        // Retired wire value 2 (formerly HEURISTIC) in older binary reports.
        assert_eq!(
            room_mode_label(EnumValue::<room_taken::Mode>::from(2)),
            "unknown"
        );
    }
}
