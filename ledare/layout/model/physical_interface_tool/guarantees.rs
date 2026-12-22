// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether the drawn cell keeps the guarantees that its interface publishes.

use std::collections::{BTreeSet, HashMap};

use buffa::EnumValue;
use cell_tree::Tree;
use circuit_rust_proto::ledare::port;
use geometry::Rect;
use physical_interface::{PdkInterfaceRules, Region};
use physical_interface_rust_proto::ledare::{
    Axis, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic,
    MeasuredWitness, PhysicalInterface, guarantee,
};

fn edge_key(side: EnumValue<port::Edge>) -> String {
    match side.as_known() {
        Some(port::Edge::TOP) => "top".to_string(),
        Some(port::Edge::BOTTOM) => "bottom".to_string(),
        Some(port::Edge::LEFT) => "left".to_string(),
        Some(port::Edge::RIGHT) => "right".to_string(),
        _ => format!("edge_{}", side.to_i32()),
    }
}

pub(super) fn check_local_guarantees(
    iface: &PhysicalInterface,
    tree: &Tree,
    bounds: Rect,
    support_by_site: &HashMap<(String, String), Region>,
    pdk_rules: &PdkInterfaceRules,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut all_ok = true;
    let geometry = tree.geometry(0);
    let landmark_map: HashMap<&str, (i32, i64)> = iface
        .landmarks
        .iter()
        .map(|l| (l.name.as_str(), (l.axis.to_i32(), l.coordinate_quarter_nm)))
        .collect();

    let drawn_abut: BTreeSet<i32> = geometry.abutting.iter().map(|e| e.to_i32()).collect();
    let published_abut: BTreeSet<i32> = iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => Some(abut.edges.iter().map(|e| e.to_i32())),
            _ => None,
        })
        .flatten()
        .collect();
    let edge_label = |code: i32| -> String {
        match EnumValue::<port::Edge>::from(code).as_known() {
            Some(port::Edge::TOP) => "\"top\"".to_string(),
            Some(port::Edge::BOTTOM) => "\"bottom\"".to_string(),
            Some(port::Edge::LEFT) => "\"left\"".to_string(),
            Some(port::Edge::RIGHT) => "\"right\"".to_string(),
            _ => format!("{code}"),
        }
    };
    let mut saw_abut_guarantee = false;

    for (idx, g) in iface.guarantees.iter().enumerate() {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                saw_abut_guarantee = true;
                let missing: Vec<String> = abut
                    .edges
                    .iter()
                    .map(|e| e.to_i32())
                    .filter(|e| !drawn_abut.contains(e))
                    .map(edge_label)
                    .collect();
                let extra: Vec<String> = drawn_abut
                    .iter()
                    .copied()
                    .filter(|e| !published_abut.contains(e))
                    .map(edge_label)
                    .collect();
                let passed = missing.is_empty() && extra.is_empty();
                if !passed {
                    all_ok = false;
                }
                let mut diags = Vec::new();
                if !missing.is_empty() {
                    diags.push(InterfaceDiagnostic {
                        message: format!(
                            "declared abutting edges [{}] are not present on drawn cell's \
                             Geometry.abutting",
                            missing.join(", ")
                        ),
                        rule: "abutment".to_string(),
                        ..Default::default()
                    });
                }
                if !extra.is_empty() {
                    diags.push(InterfaceDiagnostic {
                        message: format!(
                            "drawn cell's Geometry.abutting includes undeclared sides [{}] not \
                             published by `abut(...)` in `guarantees`",
                            extra.join(", ")
                        ),
                        rule: "abutment".to_string(),
                        ..Default::default()
                    });
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:abutment:{idx}"),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    diagnostics: diags,
                    ..Default::default()
                });
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let actual = landmark_map.get(pos.landmark.as_str()).copied();
                let requested_qnm_wide = i128::from(pos.coordinate_nm) * 4;
                let passed = actual.is_some_and(|(ax, qnm)| {
                    ax == pos.axis.to_i32() && i128::from(qnm) == requested_qnm_wide
                });
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:line_at:{}", pos.landmark),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    witnesses: vec![MeasuredWitness {
                        label: pos.landmark.clone(),
                        unit: "quarter_nm".to_string(),
                        actual: actual.map(|(_, q)| q).unwrap_or(0),
                        requested: pos.coordinate_nm.checked_mul(4).unwrap_or(0),
                        detail: format!("requested {} nm", pos.coordinate_nm),
                        ..Default::default()
                    }],
                    diagnostics: if passed {
                        vec![]
                    } else {
                        vec![InterfaceDiagnostic {
                            message: format!(
                                "published position on landmark `{}` mismatch: actual {:?} vs \
                                 requested {} quarter-nm",
                                pos.landmark,
                                actual.map(|(_, q)| q),
                                requested_qnm_wide
                            ),
                            rule: "line_at".to_string(),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                });
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let found_site = iface
                    .ports
                    .iter()
                    .find(|p| p.name == offer.port)
                    .and_then(|p| p.sites.iter().find(|s| s.key == offer.site_key));
                let mut failure_reason: Option<String> = None;
                let passed = match found_site {
                    None => false,
                    Some(s) => match s.designated.as_option() {
                        None => false,
                        Some(d) => {
                            let end_matches = d.mating_ends.iter().any(|end| {
                                end.side == offer.side && (!offer.continuable || end.continuable)
                            });
                            let reaches_outline = match offer.side.as_known() {
                                Some(port::Edge::LEFT) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_HORIZONTAL)
                                        && d.x0 == bounds.x0
                                }
                                Some(port::Edge::RIGHT) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_HORIZONTAL)
                                        && d.x1 == bounds.x1
                                }
                                Some(port::Edge::BOTTOM) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_VERTICAL)
                                        && d.y0 == bounds.y0
                                }
                                Some(port::Edge::TOP) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_VERTICAL)
                                        && d.y1 == bounds.y1
                                }
                                _ => false,
                            };
                            let within_bounds = d.x0 < d.x1
                                && d.y0 < d.y1
                                && d.x0 >= bounds.x0
                                && d.x1 <= bounds.x1
                                && d.y0 >= bounds.y0
                                && d.y1 <= bounds.y1;
                            let metal_supported = within_bounds
                                && support_by_site
                                    .get(&(offer.port.clone(), offer.site_key.clone()))
                                    .is_some_and(|support| {
                                        support.contains_rect(&Rect::new(d.x0, d.y0, d.x1, d.y1))
                                    });
                            let mut ok =
                                end_matches && reaches_outline && within_bounds && metal_supported;
                            if ok && offer.continuable {
                                let (across, depth) = match d.orientation.as_known() {
                                    Some(Axis::AXIS_HORIZONTAL) => (
                                        i128::from(d.y1) - i128::from(d.y0),
                                        i128::from(d.x1) - i128::from(d.x0),
                                    ),
                                    Some(Axis::AXIS_VERTICAL) => (
                                        i128::from(d.x1) - i128::from(d.x0),
                                        i128::from(d.y1) - i128::from(d.y0),
                                    ),
                                    _ => (0, 0),
                                };
                                let grid = i128::from(pdk_rules.grid_nm);
                                if 2 * depth < across {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide but only {depth} nm deep; \
                                         continuation anchoring requires full-width depth of at \
                                         least half its width",
                                        offer.port, offer.site_key, s.layer
                                    ));
                                } else if grid > 0
                                    && (i128::from(d.x0) % grid != 0
                                        || i128::from(d.x1) % grid != 0
                                        || i128::from(d.y0) % grid != 0
                                        || i128::from(d.y1) % grid != 0)
                                {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         has off-grid strip bounds [{}, {}, {}, {}] on a {grid} nm \
                                         grid",
                                        offer.port, offer.site_key, s.layer, d.x0, d.y0, d.x1, d.y1
                                    ));
                                } else if grid > 0 && across % (2 * grid) != 0 {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide on a {grid} nm grid (an odd \
                                         number of grid steps across); continuation centre \
                                         placement requires an even number of grid steps",
                                        offer.port, offer.site_key, s.layer
                                    ));
                                } else if let Some(&min_w) =
                                    pdk_rules.layer_min_widths.get(&s.layer)
                                    && across < i128::from(min_w)
                                {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide, narrower than {layer} minimum \
                                         width {min_w} nm",
                                        offer.port,
                                        offer.site_key,
                                        s.layer,
                                        layer = s.layer
                                    ));
                                }
                            }
                            ok
                        }
                    },
                };
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!(
                        "guarantee:mating_offer:{}:{}:{}",
                        offer.port,
                        offer.site_key,
                        edge_key(offer.side)
                    ),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    port: offer.port.clone(),
                    site_key: offer.site_key.clone(),
                    diagnostics: if passed {
                        vec![]
                    } else {
                        vec![InterfaceDiagnostic {
                            message: failure_reason.unwrap_or_else(|| {
                                format!(
                                    "mating offer on `{}` site `{}` is not backed by drawn \
                                     same-net metal on a matching designated conductor end \
                                     reaching cell outline {bounds}",
                                    offer.port, offer.site_key
                                )
                            }),
                            rule: "mating_offer".to_string(),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                });
            }
            None => {
                all_ok = false;
            }
        }
    }
    if !saw_abut_guarantee && !drawn_abut.is_empty() {
        let extra: Vec<String> = drawn_abut.iter().copied().map(edge_label).collect();
        all_ok = false;
        entries.push(InterfaceCheckEntry {
            key: "guarantee:abutment:drawn_mismatch".to_string(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            diagnostics: vec![InterfaceDiagnostic {
                message: format!(
                    "drawn cell's Geometry.abutting declares sides [{}], but no `abut(...)` \
                     guarantee is published in `guarantees`",
                    extra.join(", ")
                ),
                rule: "abutment".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    all_ok
}
