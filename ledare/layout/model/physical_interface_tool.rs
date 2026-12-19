// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI tool for physical block interface emission (`emit`) and separate
//! publication gating (`validate`), invoked by `block_layout`'s
//! `LedarePhysicalInterfaceEmit` and `LedarePhysicalInterfaceValidate` actions.
//!
//! `emit` always writes both `<name>_<pdk>_interface_candidate.binpb` and
//! `<name>_<pdk>_interface_report.binpb` (even when a check fails) so
//! inspection targets never require validation success.
//!
//! `validate` is the separate gating action that publishes
//! `<name>_<pdk>_physical_interface.binpb` ONLY on success (refusing failed
//! checked reports, external-GDS projections, stale fingerprints, swapped
//! contracts, and unchecked interfaces presented to checked consumers).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Package};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use geometry::Rect;
use physical_interface::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, canonical_bytes, interface_digest, normalize,
    project_external_gds, proto_rect, sha256_hex, top_cell_fingerprint, validate_child_interface,
    validate_for_publication, validate_structure,
};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, ExpectedInterfaceIdentity, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity, InterfacePort, InterfaceReport,
    MeasuredWitness, PhysicalInterface, PortGroup, Site, guarantee,
};
use sha2::{Digest, Sha256};

#[cfg(test)]
#[path = "physical_interface_tool_tests.rs"]
mod tests;

struct ChildInput {
    field: String,
    target_label: String,
    cells_path: String,
    interface_path: String,
    expected_digest: Option<String>,
}

fn parse_child_arg(raw: &str) -> Result<ChildInput, String> {
    // Format: <field>|<target_label>|<cells_path>|<interface_path>[|<expected_digest>]
    // Field names are identifiers (no `|`); paths and digests have no `|`.
    let parts: Vec<&str> = raw.split('|').collect();
    if parts.len() != 4 && parts.len() != 5 {
        return Err(format!(
            "--child={raw}: expected <field>|<target_label>|<cells>|<interface>[|<expected_digest>]"
        ));
    }
    if parts[0].is_empty() || parts[1].is_empty() || parts[2].is_empty() || parts[3].is_empty() {
        return Err(format!(
            "--child={raw}: field, target_label, cells, and interface must be non-empty"
        ));
    }
    let expected_digest = parts
        .get(4)
        .filter(|s| !s.is_empty())
        .map(|s| (*s).to_string());
    Ok(ChildInput {
        field: parts[0].to_string(),
        target_label: parts[1].to_string(),
        cells_path: parts[2].to_string(),
        interface_path: parts[3].to_string(),
        expected_digest,
    })
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn write_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn find_top_module(package: &Package) -> Result<&Module, String> {
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("circuit package has no top module {:?}", package.top))
}

fn build_ports_and_groups(
    top_module: &Module,
    bindings: Option<&SchematicBindings>,
    tree: &Tree,
) -> Result<(Vec<PortGroup>, Vec<InterfacePort>), String> {
    let mut no_connect_by_port: HashMap<&str, bool> = HashMap::new();
    if let Some(b) = bindings {
        for pb in &b.ports {
            no_connect_by_port.insert(pb.name.as_str(), pb.no_connect);
        }
    }

    // Collect pins from top cell by net, preserving authored pin order.
    let mut pins_by_net: HashMap<&str, Vec<(&str, Rect)>> = HashMap::new();
    for pin in cell_box::pins(tree, 0) {
        let rect = cell_tree::rect(pin.rect.as_option());
        pins_by_net
            .entry(pin.net.as_str())
            .or_default()
            .push((pin.layer.as_str(), rect));
    }

    let mut port_groups: Vec<PortGroup> = Vec::new();
    let mut active_group: Option<&str> = None;
    let mut ports: Vec<InterfacePort> = Vec::with_capacity(top_module.ports.len());

    for port in &top_module.ports {
        if port.group.is_empty() {
            active_group = None;
        } else if active_group != Some(port.group.as_str()) {
            active_group = Some(port.group.as_str());
            port_groups.push(PortGroup {
                name: port.group.clone(),
                ports: vec![port.name.clone()],
                ..Default::default()
            });
        } else if let Some(last) = port_groups.last_mut() {
            last.ports.push(port.name.clone());
        }

        let can_leave_open = no_connect_by_port
            .get(port.name.as_str())
            .copied()
            .unwrap_or(false);
        let pin_list = pins_by_net
            .get(port.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let single_unnamed_site = pin_list.len() == 1;
        let mut sites = Vec::with_capacity(pin_list.len());
        for (idx, &(layer, rect)) in pin_list.iter().enumerate() {
            let key = if single_unnamed_site {
                String::new()
            } else {
                format!("pin_{idx}")
            };
            let region = Region::from_rects([rect])
                .map_err(|e| format!("port `{}` pin {idx}: {e}", port.name))?;
            sites.push(Site {
                key,
                layer: layer.to_string(),
                region: MessageField::some(region.to_proto()),
                ..Default::default()
            });
        }

        ports.push(InterfacePort {
            name: port.name.clone(),
            group: port.group.clone(),
            can_leave_open,
            single_unnamed_site,
            sites,
            ..Default::default()
        });
    }

    Ok((port_groups, ports))
}

fn compute_declarations_digest(
    bindings_bytes: Option<&[u8]>,
    authored: Option<&PhysicalInterface>,
) -> Result<String, String> {
    let mut hasher = Sha256::new();
    if let Some(bytes) = bindings_bytes {
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    } else {
        hasher.update(0u64.to_le_bytes());
    }
    if let Some(authored) = authored {
        // Hash authored declarations WITHOUT target_label or runtime digests so
        // identical declarations across target aliases share declarations_digest.
        let mut decl_only = normalize(authored).map_err(|e| e.to_string())?;
        decl_only.identity = MessageField::none();
        let bytes = decl_only.encode_to_vec();
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    } else {
        hasher.update(0u64.to_le_bytes());
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn check_local_guarantees(
    iface: &PhysicalInterface,
    tree: &Tree,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut all_ok = true;
    let geometry = tree.geometry(0);
    let landmark_map: HashMap<&str, (i32, i64)> = iface
        .landmarks
        .iter()
        .map(|l| (l.name.as_str(), (l.axis.to_i32(), l.coordinate_quarter_nm)))
        .collect();

    for (idx, g) in iface.guarantees.iter().enumerate() {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                let drawn: Vec<i32> = geometry.abutting.iter().map(|e| e.to_i32()).collect();
                let missing: Vec<i32> = abut
                    .edges
                    .iter()
                    .map(|e| e.to_i32())
                    .filter(|e| !drawn.contains(e))
                    .collect();
                let passed = missing.is_empty();
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:abutment:{idx}"),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    diagnostics: if passed {
                        vec![]
                    } else {
                        vec![InterfaceDiagnostic {
                            message: format!(
                                "declared abutting edges {missing:?} are not present on drawn cell"
                            ),
                            rule: "abutment".to_string(),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                });
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let actual = landmark_map.get(pos.landmark.as_str()).copied();
                let requested_qnm = pos.coordinate_nm.saturating_mul(4);
                let passed =
                    actual.is_some_and(|(ax, qnm)| ax == pos.axis.to_i32() && qnm == requested_qnm);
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
                        requested: requested_qnm,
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
                                requested_qnm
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
                let passed = found_site.is_some_and(|s| {
                    s.designated.as_option().is_some_and(|d| {
                        d.mating_ends.iter().any(|end| {
                            end.side == offer.side && (!offer.continuable || end.continuable)
                        })
                    })
                });
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:mating_offer:{}:{}", offer.port, offer.site_key),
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
                            message: format!(
                                "mating offer on `{}` site `{}` is not backed by a matching \
                                 designated conductor end",
                                offer.port, offer.site_key
                            ),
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
    all_ok
}

fn run_emit(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut children_raw: Vec<ChildInput> = Vec::new();
    let mut checked_flag = false;

    for arg in args {
        if arg == "--checked" {
            checked_flag = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--child" {
            children_raw.push(parse_child_arg(value)?);
            continue;
        }
        match flag {
            "--cells"
            | "--circuit"
            | "--pdk-descriptor"
            | "--target-label"
            | "--pdk"
            | "--bindings"
            | "--authored-interface"
            | "--candidate"
            | "--report" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for emit")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let cells_path = req("--cells")?;
    let circuit_path = req("--circuit")?;
    let pdk_desc_path = req("--pdk-descriptor")?;
    let target_label = req("--target-label")?;
    let pdk = req("--pdk")?;
    let candidate_path = req("--candidate")?;
    let report_path = req("--report")?;

    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;
    let circuit_bytes = read_bytes(circuit_path)?;
    let package = build_decode::decode::<Package>(&circuit_bytes)
        .map_err(|e| format!("{circuit_path}: {e}"))?;
    let pdk_desc_bytes = read_bytes(pdk_desc_path)?;

    let bindings_bytes = match flags.get("--bindings") {
        Some(path) => Some(read_bytes(path)?),
        None => None,
    };
    let bindings = match &bindings_bytes {
        Some(bytes) => Some(
            build_decode::decode::<SchematicBindings>(bytes)
                .map_err(|e| format!("--bindings: {e}"))?,
        ),
        None => None,
    };
    let authored = match flags.get("--authored-interface") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            Some(
                build_decode::decode::<PhysicalInterface>(&bytes)
                    .map_err(|e| format!("{path}: {e}"))?,
            )
        }
        None => None,
    };

    let pdk_rules_digest = sha256_hex(&pdk_desc_bytes);
    let circuit_digest = sha256_hex(&circuit_bytes);
    let declarations_digest =
        compute_declarations_digest(bindings_bytes.as_deref(), authored.as_ref())?;

    // External GDS top cell always produces an unchecked projection.
    if tree.external(0).is_some() {
        let (mut iface, mut report) =
            project_external_gds(&tree, target_label, pdk).map_err(|e| e.to_string())?;
        if let Some(id) = iface.identity.as_option_mut() {
            id.pdk_rules_digest = pdk_rules_digest.clone();
            id.circuit_digest = circuit_digest.clone();
            id.declarations_digest = declarations_digest.clone();
        }
        if let Some(id) = report.identity.as_option_mut() {
            id.pdk_rules_digest = pdk_rules_digest;
            id.circuit_digest = circuit_digest;
            id.declarations_digest = declarations_digest;
        }
        write_bytes(candidate_path, &iface.encode_to_vec())?;
        write_bytes(report_path, &report.encode_to_vec())?;
        return Ok(());
    }

    let checked_mode = checked_flag || authored.is_some();

    // Sort children deterministically by field and reject duplicate fields.
    children_raw.sort_by(|a, b| a.field.cmp(&b.field));
    for pair in children_raw.windows(2) {
        if pair[0].field == pair[1].field {
            return Err(format!("--child gives field `{}` twice", pair[0].field));
        }
    }

    let mut entries: Vec<InterfaceCheckEntry> = Vec::new();
    let mut child_digests: Vec<ChildInterfaceDigest> = Vec::with_capacity(children_raw.len());
    let mut children_ok = true;

    for child in &children_raw {
        let c_cells = read_bytes(&child.cells_path)?;
        let c_tree = Tree::read(c_cells).map_err(|e| format!("{}: {e}", child.cells_path))?;
        let c_iface_bytes = read_bytes(&child.interface_path)?;
        let c_iface = build_decode::decode::<PhysicalInterface>(&c_iface_bytes)
            .map_err(|e| format!("{}: {e}", child.interface_path))?;
        let actual_fp = top_cell_fingerprint(&c_tree).map_err(|e| e.to_string())?;
        let actual_digest = interface_digest(&c_iface);
        let expected_digest = child
            .expected_digest
            .clone()
            .unwrap_or_else(|| actual_digest.clone());
        let expected = ExpectedInterfaceIdentity {
            target_label: child.target_label.clone(),
            pdk: pdk.to_string(),
            interface_digest: expected_digest,
            top_cell: c_tree.library().top.clone(),
            cell_fingerprint: actual_fp.clone(),
            ..Default::default()
        };

        if checked_mode {
            match validate_child_interface(&c_iface, &c_tree, &expected) {
                Ok(()) => {
                    entries.push(InterfaceCheckEntry {
                        key: format!("child:{}", child.field),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
                        ),
                        occurrence_path: child.field.clone(),
                        ..Default::default()
                    });
                }
                Err(err) => {
                    children_ok = false;
                    entries.push(InterfaceCheckEntry {
                        key: format!("child:{}", child.field),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: child.field.clone(),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: err.to_string(),
                            rule: "child_interface".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                }
            }
        } else {
            // Even in legacy/unmigrated mode, verify child cell & identity consistency.
            let c_id = c_iface.identity.as_option().ok_or_else(|| {
                format!(
                    "child `{}` ({}) interface missing identity",
                    child.field, child.target_label
                )
            })?;
            if c_id.target_label != child.target_label
                || c_id.pdk != pdk
                || c_id.top_cell != c_tree.library().top
                || c_id.cell_fingerprint != actual_fp
                || actual_digest != expected.interface_digest
            {
                return Err(format!(
                    "child `{}` ({}) interface identity does not match its drawn cells or \
                     expected digest",
                    child.field, child.target_label
                ));
            }
        }

        child_digests.push(ChildInterfaceDigest {
            field: child.field.clone(),
            target_label: child.target_label.clone(),
            interface_digest: actual_digest,
            ..Default::default()
        });
    }

    let bounds = bbox(&tree).map_err(|e| e.to_string())?;
    let cell_fp = top_cell_fingerprint(&tree).map_err(|e| e.to_string())?;
    let top_module = find_top_module(&package)?;

    let identity = InterfaceIdentity {
        target_label: target_label.to_string(),
        pdk: pdk.to_string(),
        pdk_rules_digest,
        circuit_digest,
        top_cell: tree.library().top.clone(),
        cell_fingerprint: cell_fp,
        declarations_digest,
        child_interfaces: child_digests,
        unchecked: !checked_mode,
        ..Default::default()
    };

    let (candidate, passed, summary) = if let Some(mut authored_iface) = authored {
        authored_iface.format_version = FORMAT_VERSION;
        authored_iface.semantics_version = SEMANTICS_VERSION;
        authored_iface.identity = MessageField::some(identity.clone());
        if authored_iface.outline.as_option().is_none() {
            authored_iface.outline = MessageField::some(proto_rect(bounds));
        }
        if authored_iface.ports.is_empty() {
            let (pgs, ps) = build_ports_and_groups(top_module, bindings.as_ref(), &tree)?;
            authored_iface.port_groups = pgs;
            authored_iface.ports = ps;
        }
        let candidate = match normalize(&authored_iface) {
            Ok(norm) => norm,
            Err(err) => {
                entries.push(InterfaceCheckEntry {
                    key: "structure:normalize".to_string(),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    ),
                    status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                    diagnostics: vec![InterfaceDiagnostic {
                        message: err.to_string(),
                        rule: "structure".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                let report = InterfaceReport {
                    format_version: FORMAT_VERSION,
                    semantics_version: SEMANTICS_VERSION,
                    identity: MessageField::some(identity),
                    passed: false,
                    checked: true,
                    summary: format!("failed: {err}"),
                    entries,
                    ..Default::default()
                };
                write_bytes(candidate_path, &authored_iface.encode_to_vec())?;
                write_bytes(report_path, &report.encode_to_vec())?;
                return Ok(());
            }
        };
        let structure_ok = match validate_structure(&candidate) {
            Ok(()) => true,
            Err(err) => {
                entries.push(InterfaceCheckEntry {
                    key: "structure:validate".to_string(),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    ),
                    status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                    diagnostics: vec![InterfaceDiagnostic {
                        message: err.to_string(),
                        rule: "structure".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                false
            }
        };
        let guarantees_ok = check_local_guarantees(&candidate, &tree, &mut entries);
        let ok = children_ok && structure_ok && guarantees_ok;
        let summary = if ok {
            "checked physical interface passed".to_string()
        } else {
            "checked physical interface failed; inspect report entries".to_string()
        };
        (candidate, ok, summary)
    } else {
        let (port_groups, ports) = build_ports_and_groups(top_module, bindings.as_ref(), &tree)?;
        let candidate = PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(identity.clone()),
            outline: MessageField::some(proto_rect(bounds)),
            port_groups,
            ports,
            ..Default::default()
        };
        let candidate = normalize(&candidate).map_err(|e| e.to_string())?;
        if checked_mode {
            let structure_ok = match validate_structure(&candidate) {
                Ok(()) => true,
                Err(err) => {
                    entries.push(InterfaceCheckEntry {
                        key: "structure:validate".to_string(),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: err.to_string(),
                            rule: "structure".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                    false
                }
            };
            let ok = children_ok && structure_ok;
            let summary = if ok {
                "checked physical interface passed".to_string()
            } else {
                "checked physical interface failed; inspect report entries".to_string()
            };
            (candidate, ok, summary)
        } else {
            entries.push(InterfaceCheckEntry {
                key: format!("legacy:{}", tree.library().top),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED),
                ..Default::default()
            });
            (
                candidate,
                false,
                "unmigrated legacy projection (unchecked)".to_string(),
            )
        }
    };

    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(identity),
        passed,
        checked: checked_mode,
        summary,
        entries,
        ..Default::default()
    };

    write_bytes(candidate_path, &candidate.encode_to_vec())?;
    write_bytes(report_path, &report.encode_to_vec())?;
    Ok(())
}

fn run_validate(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut children_raw: Vec<ChildInput> = Vec::new();
    let mut require_checked = false;

    for arg in args {
        if arg == "--require-checked" {
            require_checked = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--child" {
            children_raw.push(parse_child_arg(value)?);
            continue;
        }
        match flag {
            "--candidate"
            | "--report"
            | "--cells"
            | "--output"
            | "--expected-identity"
            | "--target-label"
            | "--pdk" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for validate")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let candidate_path = req("--candidate")?;
    let report_path = req("--report")?;
    let cells_path = req("--cells")?;
    let output_path = req("--output")?;

    let candidate_bytes = read_bytes(candidate_path)?;
    let candidate = build_decode::decode::<PhysicalInterface>(&candidate_bytes)
        .map_err(|e| format!("{candidate_path}: {e}"))?;
    let report_bytes = read_bytes(report_path)?;
    let report = build_decode::decode::<InterfaceReport>(&report_bytes)
        .map_err(|e| format!("{report_path}: {e}"))?;
    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;

    let expected = match flags.get("--expected-identity") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            Some(
                build_decode::decode::<ExpectedInterfaceIdentity>(&bytes)
                    .map_err(|e| format!("{path}: {e}"))?,
            )
        }
        None => None,
    };

    let published = validate_for_publication(
        &candidate,
        &report,
        &tree,
        expected.as_ref(),
        require_checked,
    )
    .map_err(|e| e.to_string())?;

    let pub_id = published
        .identity
        .as_option()
        .ok_or_else(|| "published interface missing identity".to_string())?;
    if let Some(target_label) = flags.get("--target-label")
        && &pub_id.target_label != target_label
    {
        return Err(format!(
            "candidate target_label {:?} does not match --target-label {:?}",
            pub_id.target_label, target_label
        ));
    }
    if let Some(pdk) = flags.get("--pdk")
        && &pub_id.pdk != pdk
    {
        return Err(format!(
            "candidate pdk {:?} does not match --pdk {:?}",
            pub_id.pdk, pdk
        ));
    }

    // Verify direct child bindings against candidate.identity.child_interfaces.
    children_raw.sort_by(|a, b| a.field.cmp(&b.field));
    for pair in children_raw.windows(2) {
        if pair[0].field == pair[1].field {
            return Err(format!("--child gives field `{}` twice", pair[0].field));
        }
    }
    let mut expected_children: Vec<ChildInterfaceDigest> = Vec::with_capacity(children_raw.len());
    for child in &children_raw {
        let c_cells = read_bytes(&child.cells_path)?;
        let c_tree = Tree::read(c_cells).map_err(|e| format!("{}: {e}", child.cells_path))?;
        let c_iface_bytes = read_bytes(&child.interface_path)?;
        let c_iface = build_decode::decode::<PhysicalInterface>(&c_iface_bytes)
            .map_err(|e| format!("{}: {e}", child.interface_path))?;
        let actual_fp = top_cell_fingerprint(&c_tree).map_err(|e| e.to_string())?;
        let actual_digest = interface_digest(&c_iface);
        let exp_digest = child
            .expected_digest
            .clone()
            .unwrap_or_else(|| actual_digest.clone());
        let child_expected = ExpectedInterfaceIdentity {
            target_label: child.target_label.clone(),
            pdk: pub_id.pdk.clone(),
            interface_digest: exp_digest,
            top_cell: c_tree.library().top.clone(),
            cell_fingerprint: actual_fp.clone(),
            ..Default::default()
        };
        if !pub_id.unchecked || require_checked {
            validate_child_interface(&c_iface, &c_tree, &child_expected)
                .map_err(|e| format!("child `{}`: {e}", child.field))?;
        } else {
            let c_id = c_iface
                .identity
                .as_option()
                .ok_or_else(|| format!("child `{}` interface missing identity", child.field))?;
            if c_id.target_label != child.target_label
                || c_id.pdk != pub_id.pdk
                || c_id.top_cell != c_tree.library().top
                || c_id.cell_fingerprint != actual_fp
                || actual_digest != child_expected.interface_digest
            {
                return Err(format!(
                    "child `{}` ({}) interface identity mismatch",
                    child.field, child.target_label
                ));
            }
        }
        expected_children.push(ChildInterfaceDigest {
            field: child.field.clone(),
            target_label: child.target_label.clone(),
            interface_digest: actual_digest,
            ..Default::default()
        });
    }
    if pub_id.child_interfaces != expected_children {
        return Err(format!(
            "candidate child_interfaces for {} do not match validated child inputs",
            pub_id.target_label
        ));
    }

    let bytes = canonical_bytes(&published).map_err(|e| e.to_string())?;
    write_bytes(output_path, &bytes)?;
    Ok(())
}

fn run(argv: &[String]) -> Result<(), String> {
    let Some((subcmd, rest)) = argv.split_first() else {
        return Err("expected subcommand `emit` or `validate`".to_string());
    };
    match subcmd.as_str() {
        "emit" => run_emit(rest),
        "validate" => run_validate(rest),
        other => Err(format!(
            "unknown subcommand `{other}` (expected `emit` or `validate`)"
        )),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("physical_interface_tool: {error}");
            ExitCode::FAILURE
        }
    }
}
