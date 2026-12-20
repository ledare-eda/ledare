// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end dual-PDK (`gf180mcuD` + `sky130A`) verification of checked
//! `PhysicalInterface` publication authored in both Stick (`.stk`) and
//! procedural scripts (`.stk.star`) across a 3-level hierarchy:
//! leaf inverter -> multi-site buffer -> two-frame landmark-aligned parent.

use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ExpectedInterfaceIdentity, InterfaceReport, PhysicalInterface, guarantee,
    requirement,
};

fn read_proto<M: buffa::Message + Default>(env_var: &str) -> M {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env {env_var}"));
    let path = rf.rlocation(&rel).expect("rlocation");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    build_decode::decode(&bytes).unwrap_or_else(|e| panic!("decode {env_var}: {e}"))
}

fn load_published(
    block: &str,
    pdk: &str,
) -> (
    PhysicalInterface,
    ExpectedInterfaceIdentity,
    InterfaceReport,
) {
    let key = |kind: &str| format!("{}_{}_{}", block.to_uppercase(), pdk.to_uppercase(), kind);
    let iface: PhysicalInterface = read_proto(&key("INTERFACE"));
    let ident: ExpectedInterfaceIdentity = read_proto(&key("IDENTITY"));
    let report: InterfaceReport = read_proto(&key("REPORT"));
    assert!(report.checked, "{block}/{pdk}: report must be checked");
    assert!(
        report.passed,
        "{block}/{pdk}: report must pass: {:#?}",
        report.entries
    );
    let id = iface.identity.as_option().expect("identity populated");
    assert!(
        !id.unchecked,
        "{block}/{pdk}: published interface must be checked"
    );
    assert_eq!(id.pdk, pdk, "{block}/{pdk}: pdk mismatch");
    let recomputed = physical_interface::expected_identity_of(&iface).expect("expected identity");
    assert_eq!(
        ident, recomputed,
        "{block}/{pdk}: identity expectation mismatch"
    );
    (iface, ident, report)
}

#[test]
fn leaf_inverters_publish_checked_interfaces_landmarks_and_bound_line_position_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        for block in ["inv_stick", "inv_script"] {
            let (iface, _, _) = load_published(block, pdk);
            let port_names: Vec<&str> = iface.ports.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(port_names, ["a", "y", "vdd", "vss"], "{block}/{pdk}");
            for p in &iface.ports {
                assert!(p.single_unnamed_site, "{block}/{pdk} port {}", p.name);
                assert_eq!(p.sites.len(), 1);
                assert_eq!(
                    p.sites[0].straight_orientation.as_known(),
                    Some(Axis::AXIS_VERTICAL),
                    "{block}/{pdk} port {} column must preserve vertical orientation",
                    p.name
                );
            }
            let lm = |name: &str| {
                iface
                    .landmarks
                    .iter()
                    .find(|l| l.name == name)
                    .unwrap_or_else(|| panic!("{block}/{pdk}: missing landmark {name}"))
            };
            assert_eq!(lm("vdd_rail").axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(lm("vss_rail").axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(lm("rails_mid").axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(
                lm("rails_mid").coordinate_quarter_nm * 2,
                lm("vdd_rail").coordinate_quarter_nm + lm("vss_rail").coordinate_quarter_nm,
                "{block}/{pdk}: rails_mid must be exact quarter-nm midpoint"
            );
            assert_eq!(lm("y_col").axis.as_known(), Some(Axis::AXIS_VERTICAL));
            assert_eq!(
                lm("y_col").coordinate_quarter_nm,
                0,
                "{block}/{pdk}: bound line_at(landmark(\"y_col\"), x = 0) must hold exactly"
            );
            assert!(
                iface
                    .guarantees
                    .iter()
                    .any(|g| matches!(g.kind, Some(guarantee::Kind::Abutment(_)))),
                "{block}/{pdk}: abutment guarantee missing"
            );
            assert!(
                iface.guarantees.iter().any(|g| matches!(
                    &g.kind,
                    Some(guarantee::Kind::PublishedPosition(pos))
                        if pos.landmark == "y_col" && pos.coordinate_nm == 0
                )),
                "{block}/{pdk}: PublishedPosition guarantee on y_col missing"
            );
        }
    }
}

#[test]
fn multi_site_buffers_publish_sites_optional_sites_policies_and_child_origins_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        for block in ["buf_stick", "buf_script"] {
            let (iface, _, _) = load_published(block, pdk);
            let port_names: Vec<&str> = iface.ports.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(port_names, ["a", "y", "vdd", "vss"], "{block}/{pdk}");

            // `a` and `y` copied from checked children X1.a / X2.y with exact SiteOrigins.
            let a_port = iface.ports.iter().find(|p| p.name == "a").unwrap();
            assert_eq!(a_port.sites[0].origins.len(), 1);
            assert_eq!(a_port.sites[0].origins[0].instance, "X1");
            assert_eq!(a_port.sites[0].origins[0].port, "a");

            let y_port = iface.ports.iter().find(|p| p.name == "y").unwrap();
            assert_eq!(y_port.sites[0].origins.len(), 1);
            assert_eq!(y_port.sites[0].origins[0].instance, "X2");
            assert_eq!(y_port.sites[0].origins[0].port, "y");

            // `vdd` has `left`, `right`, and optional `bus` (horizontal m4 track).
            let vdd = iface.ports.iter().find(|p| p.name == "vdd").unwrap();
            let mut vdd_keys: Vec<(&str, bool)> = vdd
                .sites
                .iter()
                .map(|s| (s.key.as_str(), s.optional_site))
                .collect();
            vdd_keys.sort();
            assert_eq!(
                vdd_keys,
                [("bus", true), ("left", false), ("right", false)],
                "{block}/{pdk}"
            );
            let bus_site = vdd.sites.iter().find(|s| s.key == "bus").unwrap();
            assert_eq!(
                bus_site.straight_orientation.as_known(),
                Some(Axis::AXIS_HORIZONTAL)
            );

            // `vss` has `left`, `right` (both non-optional).
            let vss = iface.ports.iter().find(|p| p.name == "vss").unwrap();
            let vss_keys: Vec<&str> = vss.sites.iter().map(|s| s.key.as_str()).collect();
            assert_eq!(vss_keys, ["left", "right"], "{block}/{pdk}");

            // Policies: `vdd` ALL_OF [left, right], `vss` ANY_OF [left, right].
            let vdd_req = iface
                .requirements
                .iter()
                .find(|r| r.port == "vdd")
                .expect("vdd req");
            let Some(requirement::Kind::Connect(c)) = &vdd_req.kind else {
                panic!("expected connect on vdd");
            };
            assert_eq!(c.form.as_known(), Some(ConnectForm::CONNECT_FORM_ALL_OF));
            assert_eq!(c.site_keys, ["left", "right"]);

            let vss_req = iface
                .requirements
                .iter()
                .find(|r| r.port == "vss")
                .expect("vss req");
            let Some(requirement::Kind::Connect(c)) = &vss_req.kind else {
                panic!("expected connect on vss");
            };
            assert_eq!(c.form.as_known(), Some(ConnectForm::CONNECT_FORM_ANY_OF));
            assert_eq!(c.site_keys, ["left", "right"]);

            // Landmarks `rails_mid` (from child X1) and `vdd_bus` (horizontal).
            assert!(iface.landmarks.iter().any(|l| l.name == "rails_mid"));
            assert!(iface.landmarks.iter().any(|l| l.name == "vdd_bus"));
        }
    }
}

#[test]
fn two_frame_parents_align_child_landmarks_filter_sites_and_export_unions_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        for block in ["cmp_stick", "cmp_script"] {
            let (iface, _, _) = load_published(block, pdk);
            let port_names: Vec<&str> = iface.ports.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(
                port_names,
                ["al", "ar", "yl", "yr", "vdd", "vss"],
                "{block}/{pdk}"
            );
            let (expected_layer, expected_axis) = if block == "cmp_stick" {
                ("m3", Axis::AXIS_VERTICAL)
            } else {
                ("m4", Axis::AXIS_HORIZONTAL)
            };
            for pname in ["vdd", "vss"] {
                let p = iface.ports.iter().find(|p| p.name == pname).unwrap();
                assert_eq!(p.sites.len(), 1);
                assert_eq!(p.sites[0].layer, expected_layer, "{block}/{pdk} {pname}");
                assert_eq!(
                    p.sites[0].straight_orientation.as_known(),
                    Some(expected_axis),
                    "{block}/{pdk} {pname} must stay straight after union"
                );
            }
            // Verify `left_mid` (XL's `rails_mid`) and `right_mid` (XR's `rails_mid`)
            // aligned to the EXACT same quarter-nm coordinate!
            let left_mid = iface
                .landmarks
                .iter()
                .find(|l| l.name == "left_mid")
                .expect("left_mid");
            let right_mid = iface
                .landmarks
                .iter()
                .find(|l| l.name == "right_mid")
                .expect("right_mid");
            assert_eq!(left_mid.axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(right_mid.axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(
                left_mid.coordinate_quarter_nm, right_mid.coordinate_quarter_nm,
                "{block}/{pdk}: align_lines must align XL and XR rails_mid landmarks exactly"
            );
        }
    }
}
