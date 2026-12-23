// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end dual-PDK (`gf180mcuD` + `sky130A`) verification of checked
//! `PhysicalInterface` publication authored in both Stick (`.stk`) and
//! procedural scripts (`.stk.star`) across a 3-level hierarchy:
//! leaf inverter -> multi-site buffer -> two-frame landmark-aligned parent.

use cell_rust_proto::ledare::{Library, cell};
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, DrawingBindings, ExpectedInterfaceIdentity, InterfaceCheckStatus,
    InterfaceReport, PhysicalInterface, guarantee, requirement,
};

fn read_bytes(env_var: &str) -> Vec<u8> {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env {env_var}"));
    let path = rf.rlocation(&rel).expect("rlocation");
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn read_proto<M: buffa::Message + Default>(env_var: &str) -> M {
    let bytes = read_bytes(env_var);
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

#[test]
fn three_stop_column_between_joins_and_whole_preserve_physical_pins_gds_labels_and_single_site() {
    let y_pins_of = |block: &str, pdk: &str| -> Vec<(String, i64, i64, i64, i64)> {
        let lib: Library = read_proto(&format!(
            "{}_{}_CELLS",
            block.to_uppercase(),
            pdk.to_uppercase()
        ));
        let top = lib
            .cells
            .iter()
            .find_map(|c| match (&c.body, c.name == lib.top) {
                (Some(cell::Body::Geometry(g)), true) => Some(g),
                _ => None,
            })
            .expect("top cell geometry");
        top.pins
            .iter()
            .filter(|p| p.net == "y")
            .map(|p| {
                let r = p.rect.as_option().expect("pin rect");
                (p.layer.clone(), r.x0, r.y0, r.x1, r.y1)
            })
            .collect()
    };
    let y_gds_labels_of = |block: &str, pdk: &str| -> Vec<(u16, u16, i32, i32, String)> {
        let lib: Library = read_proto(&format!(
            "{}_{}_CELLS",
            block.to_uppercase(),
            pdk.to_uppercase()
        ));
        let bytes = read_bytes(&format!(
            "{}_{}_GDS",
            block.to_uppercase(),
            pdk.to_uppercase()
        ));
        let gds_lib = gds::read(&bytes).expect("read gds");
        let top = gds_lib
            .structures
            .iter()
            .find(|s| s.name == lib.top)
            .unwrap_or_else(|| panic!("{block}/{pdk}: missing top gds structure {:?}", lib.top));
        let mut labels: Vec<(u16, u16, i32, i32, String)> = top
            .elements
            .iter()
            .filter_map(|el| match &el.kind {
                gds::ElementKind::Text(t) if t.string == "y" => Some((
                    t.layer,
                    t.text_type,
                    t.position.x,
                    t.position.y,
                    t.string.clone(),
                )),
                _ => None,
            })
            .collect();
        labels.sort();
        labels
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. `between_joins(y_pin, t_y_pmos, t_y_nmos)` produces 2 overlapping
        //    physical pin records and 2 centered GDS labels on `m3`, grouped
        //    into ONE public site whose canonical region equals their union.
        let mut authored_pins = y_pins_of("inv_three_stop_authored", pdk);
        assert_eq!(
            authored_pins.len(),
            2,
            "{pdk}: three-stop column between outer tracks must produce 2 pin shapes"
        );
        authored_pins.sort_by_key(|(_, x0, y0, x1, y1)| (*y0, *y1, *x0, *x1));
        let (ref l0, x0_a, y0_a, x1_a, y1_a) = authored_pins[0];
        let (ref l1, x0_b, y0_b, x1_b, y1_b) = authored_pins[1];
        assert_eq!(l0, "m3", "{pdk}: lower between_joins pin must lie on m3");
        assert_eq!(l1, "m3", "{pdk}: upper between_joins pin must lie on m3");
        assert_eq!(
            (x0_a, x1_a),
            (x0_b, x1_b),
            "{pdk}: both between_joins pin pieces must share the column's x span"
        );
        assert!(
            x0_a < x1_a && y0_a < y0_b && y0_b < y1_a && y1_a < y1_b,
            "{pdk}: between_joins pieces must overlap at the middle track: {authored_pins:?}"
        );
        let authored_labels = y_gds_labels_of("inv_three_stop_authored", pdk);
        assert_eq!(
            authored_labels.len(),
            2,
            "{pdk}: expected 2 GDS labels on y"
        );
        let expected_label_centers = |pins: &[(String, i64, i64, i64, i64)]| -> Vec<(i32, i32)> {
            let mut centers: Vec<(i32, i32)> = pins
                .iter()
                .map(|(_, x0, y0, x1, y1)| (((*x0 + *x1) / 2) as i32, ((*y0 + *y1) / 2) as i32))
                .collect();
            centers.sort();
            centers
        };
        let actual_authored_centers: Vec<(i32, i32)> = authored_labels
            .iter()
            .map(|&(_, _, x, y, _)| (x, y))
            .collect();
        assert_eq!(
            actual_authored_centers,
            expected_label_centers(&authored_pins),
            "{pdk}: between_joins GDS labels must sit at exact centers of the 2 physical pins"
        );
        let expected_m3_text = match pdk {
            "gf180mcuD" => (42u16, 10u16),
            "sky130A" => (70u16, 5u16),
            other => panic!("unexpected pdk {other}"),
        };
        assert_eq!(
            (authored_labels[0].0, authored_labels[0].1),
            expected_m3_text,
            "{pdk}: first between_joins GDS label must use the PDK's m3 text layer/type"
        );
        assert_eq!(
            (authored_labels[1].0, authored_labels[1].1),
            expected_m3_text,
            "{pdk}: second between_joins GDS label must use the PDK's m3 text layer/type"
        );
        let (iface, _, _) = load_published("inv_three_stop_authored", pdk);
        let y_port = iface.ports.iter().find(|p| p.name == "y").expect("y port");
        assert!(y_port.single_unnamed_site, "{pdk}: single unnamed site");
        assert_eq!(
            y_port.sites.len(),
            1,
            "{pdk}: two pieces must form one public site"
        );
        assert_eq!(
            y_port.sites[0].layer, "m3",
            "{pdk}: combined site must lie on m3"
        );
        let single_rect_of_site = |region: &physical_interface_rust_proto::ledare::CanonicalRegion| -> (i64, i64, i64, i64) {
            assert_eq!(
                region.slabs.len(),
                1,
                "{pdk}: expected single-slab rectangular site region, got {region:?}"
            );
            let slab = &region.slabs[0];
            assert_eq!(
                slab.y_intervals.len(),
                1,
                "{pdk}: expected single y-interval in site slab, got {slab:?}"
            );
            (slab.x0, slab.y_intervals[0].y0, slab.x1, slab.y_intervals[0].y1)
        };
        let between_site_rect =
            single_rect_of_site(y_port.sites[0].region.as_option().expect("site region"));
        assert_eq!(
            between_site_rect,
            (x0_a, y0_a, x1_a, y1_b),
            "{pdk}: published between_joins site region must equal exact union of the 2 pin shapes"
        );
        assert_eq!(
            y_port.sites[0].straight_orientation.as_known(),
            Some(Axis::AXIS_VERTICAL),
            "{pdk}: combined column site must preserve vertical orientation"
        );
        let bindings: DrawingBindings = read_proto(&format!(
            "INV_THREE_STOP_AUTHORED_{}_BINDINGS",
            pdk.to_uppercase()
        ));
        let y_backings: Vec<_> = bindings
            .site_backings
            .iter()
            .filter(|sb| sb.port == "y")
            .collect();
        assert_eq!(y_backings.len(), 1, "{pdk}: one SiteBacking for y");
        assert_eq!(
            y_backings[0].pin_indices.len(),
            2,
            "{pdk}: both pin_indices recorded"
        );
        assert_eq!(
            y_backings[0].pin_shape_ordinals,
            vec![0, 1],
            "{pdk}: both pin_shape_ordinals recorded under the single site"
        );

        // 2. Whole-column `expose(port("y"), y_pin)`: one whole-run physical pin record
        //    matching the union span of the three stops, one centered GDS label
        //    on the same m3 text layer/type, and one public site matching that pin.
        let whole_authored_pins = y_pins_of("inv_three_stop_whole_authored", pdk);
        assert_eq!(
            whole_authored_pins.len(),
            1,
            "{pdk}: whole three-stop column must produce 1 whole-run pin shape"
        );
        let (ref wl, wx0, wy0, wx1, wy1) = whole_authored_pins[0];
        assert_eq!(wl, "m3", "{pdk}: whole-column pin must lie on m3");
        assert_eq!(
            (wx0, wy0, wx1, wy1),
            (x0_a, y0_a, x1_a, y1_b),
            "{pdk}: whole-column pin must exactly span the outer stops of the three-stop column"
        );
        let whole_authored_labels = y_gds_labels_of("inv_three_stop_whole_authored", pdk);
        assert_eq!(
            whole_authored_labels.len(),
            1,
            "{pdk}: whole three-stop column must produce 1 GDS label on y"
        );
        assert_eq!(
            (whole_authored_labels[0].0, whole_authored_labels[0].1),
            expected_m3_text,
            "{pdk}: whole-column GDS label must use the PDK's m3 text layer/type"
        );
        assert_eq!(
            vec![(whole_authored_labels[0].2, whole_authored_labels[0].3)],
            expected_label_centers(&whole_authored_pins),
            "{pdk}: whole-column GDS label must sit at exact center of the whole-run pin"
        );
        let (whole_iface, _, _) = load_published("inv_three_stop_whole_authored", pdk);
        let whole_y = whole_iface
            .ports
            .iter()
            .find(|p| p.name == "y")
            .expect("y port");
        assert!(whole_y.single_unnamed_site);
        assert_eq!(whole_y.sites.len(), 1);
        assert_eq!(whole_y.sites[0].layer, "m3");
        let whole_site_rect = single_rect_of_site(
            whole_y.sites[0]
                .region
                .as_option()
                .expect("whole site region"),
        );
        assert_eq!(
            whole_site_rect,
            (wx0, wy0, wx1, wy1),
            "{pdk}: published whole-column site region must equal exact single pin rectangle"
        );
        assert_eq!(
            whole_site_rect, between_site_rect,
            "{pdk}: whole-column and between_joins public sites must expose the exact same region"
        );
    }
}

fn net_pins_of(block: &str, pdk: &str, net: &str) -> Vec<(String, i64, i64, i64, i64)> {
    let lib: Library = read_proto(&format!(
        "{}_{}_CELLS",
        block.to_uppercase(),
        pdk.to_uppercase()
    ));
    let top = lib
        .cells
        .iter()
        .find_map(|c| match (&c.body, c.name == lib.top) {
            (Some(cell::Body::Geometry(g)), true) => Some(g),
            _ => None,
        })
        .expect("top cell geometry");
    top.pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| {
            let r = p.rect.as_option().expect("pin rect");
            (p.layer.clone(), r.x0, r.y0, r.x1, r.y1)
        })
        .collect()
}

#[test]
fn multi_piece_rail_run_at_end_and_shared_via_between_joins_publish_full_geometry_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (iface, _, _) = load_published("inv_stick_selectors", pdk);

        // 1. `run_at_end(vdd, "left")` over a 2-piece tap-rail extension must publish
        //    the exact full physical pin rectangle (no truncation at the rail end).
        let vdd_pins = net_pins_of("inv_stick_selectors", pdk, "vdd");
        assert_eq!(
            vdd_pins.len(),
            1,
            "{pdk}: expected one exported vdd rail-extension pin"
        );
        let (ref pin_layer, px0, py0, px1, py1) = vdd_pins[0];
        assert_eq!(pin_layer, "m1", "{pdk}: vdd tap-rail extension must be m1");
        let vdd_port = iface.ports.iter().find(|p| p.name == "vdd").expect("vdd");
        assert_eq!(vdd_port.sites.len(), 1);
        let site = &vdd_port.sites[0];
        assert_eq!(site.layer, "m1");
        let region = physical_interface::Region::from_proto_normalized(
            site.region.as_option().expect("vdd site region"),
        )
        .expect("valid vdd region");
        let bounds = region.bounds().expect("non-empty bounds");
        assert_eq!(
            (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
            (px0, py0, px1, py1),
            "{pdk}: run_at_end(vdd, \"left\") site must match the full exported pin width without truncation"
        );

        // 2. `between_joins(w_input, a_pin, gate(nmos))` resolves the shared gate via
        //    even though `gate(pmos)` is the primary owner of the via stop.
        let a_port = iface.ports.iter().find(|p| p.name == "a").expect("a");
        assert_eq!(a_port.sites.len(), 1);
        assert_eq!(
            a_port.sites[0].straight_orientation.as_known(),
            Some(Axis::AXIS_HORIZONTAL),
            "{pdk}: horizontal input subrun must preserve horizontal orientation"
        );
    }
}

#[test]
fn procedural_rail_export_ignores_colliding_m3_segment_name_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (iface, _, _) = load_published("inv_script_rail_collision", pdk);
        let vdd_pins = net_pins_of("inv_script_rail_collision", pdk, "vdd");
        assert_eq!(
            vdd_pins.len(),
            1,
            "{pdk}: whole-rail export must emit one combined physical m1 pin"
        );
        let (ref pin_layer, px0, py0, px1, py1) = vdd_pins[0];
        assert_eq!(
            pin_layer, "m1",
            "{pdk}: physical vdd pin must stay on m1 rail, never redirected to m3 segment `vdd.rail.pin`"
        );
        let vdd_port = iface.ports.iter().find(|p| p.name == "vdd").expect("vdd");
        assert_eq!(vdd_port.sites.len(), 1);
        let site = &vdd_port.sites[0];
        assert_eq!(site.layer, "m1");
        assert_eq!(
            site.straight_orientation.as_known(),
            Some(Axis::AXIS_HORIZONTAL)
        );
        let region = physical_interface::Region::from_proto_normalized(
            site.region.as_option().expect("vdd site region"),
        )
        .expect("valid vdd region");
        let bounds = region.bounds().expect("non-empty bounds");
        assert_eq!(
            (px0, py0, px1, py1),
            (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
            "{pdk}: physical vdd pin must match the full published whole-rail site including both extensions"
        );
    }
}

#[test]
fn straight_diode_strap_publishes_vertical_orientation_and_midline_position_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (iface, _, _) = load_published("diode_strap", pdk);
        let ibias = iface
            .ports
            .iter()
            .find(|p| p.name == "ibias")
            .expect("ibias");
        assert_eq!(ibias.sites.len(), 1);
        assert_eq!(ibias.sites[0].layer, "m1");
        assert_eq!(
            ibias.sites[0].straight_orientation.as_known(),
            Some(Axis::AXIS_VERTICAL),
            "{pdk}: straight single-piece diode strap must preserve vertical orientation"
        );
        let bias_x = iface
            .landmarks
            .iter()
            .find(|l| l.name == "bias_x")
            .expect("bias_x landmark");
        assert_eq!(bias_x.axis.as_known(), Some(Axis::AXIS_VERTICAL));
        assert_eq!(
            bias_x.coordinate_quarter_nm, 0,
            "{pdk}: line_at(midline(bias_link), x = 0) must hold exactly"
        );
    }
}

#[test]
fn private_subcell_mirror_y_axis_resolves_and_positions_from_twice_axis_y_on_both_pdks() {
    let expected = [("gf180mcuD", 16200_i64), ("sky130A", 5880_i64)];
    for (pdk, y_nm) in expected {
        let (iface, _, _) = load_published("subcell_axis", pdk);
        let stage_axis = iface
            .landmarks
            .iter()
            .find(|l| l.name == "stage_axis")
            .expect("stage_axis landmark");
        assert_eq!(stage_axis.axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!(
            stage_axis.coordinate_quarter_nm,
            4 * y_nm,
            "{pdk}: axis(my) must match the private subcell's checked twice_axis_y height"
        );
    }
}

#[test]
fn nested_private_subcells_whole_forwards_landmarks_and_exact_sites_on_both_pdks() {
    use physical_interface_rust_proto::ledare::requirement_origin;

    for pdk in ["gf180mcuD", "sky130A"] {
        for (block, child_block) in [
            ("nested_private_stick", "grouped_buf_stick"),
            ("nested_private_script", "grouped_buf_script"),
        ] {
            let (iface, _, _) = load_published(block, pdk);
            let (child_iface, _, _) = load_published(child_block, pdk);

            // Child buffer publishes contiguous port group `io` = ["a", "y"].
            assert_eq!(child_iface.port_groups.len(), 1, "{child_block}/{pdk}");
            assert_eq!(child_iface.port_groups[0].name, "io");
            assert_eq!(child_iface.port_groups[0].ports, vec!["a", "y"]);

            let port_names: Vec<&str> = iface.ports.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(
                port_names,
                vec!["a_l", "y_l", "a_r", "y_r", "vdd", "vss"],
                "{block}/{pdk}"
            );

            // 1. Multi-level whole-forward `XB1.vdd` survives across `inner` -> `mid` -> `outer`
            //    even when local wires tap `XB1.vdd` inside both `inner` and `outer`: ALL 3 sites
            //    (`left`, `right`, optional `bus`) are preserved with zero silent edge filtering
            //    and direct-child SiteOrigin `XB1` (never leaking `inner` or `mid`).
            let vdd = iface.ports.iter().find(|p| p.name == "vdd").expect("vdd");
            assert!(!vdd.single_unnamed_site, "{block}/{pdk}");
            let vdd_keys: Vec<(&str, bool)> = vdd
                .sites
                .iter()
                .map(|s| (s.key.as_str(), s.optional_site))
                .collect();
            let child_vdd = child_iface
                .ports
                .iter()
                .find(|p| p.name == "vdd")
                .expect("child vdd");
            let child_vdd_keys: Vec<(&str, bool)> = child_vdd
                .sites
                .iter()
                .map(|s| (s.key.as_str(), s.optional_site))
                .collect();
            assert_eq!(
                vdd_keys, child_vdd_keys,
                "{block}/{pdk}: forwarded vdd sites must match child declaration order & optional flags"
            );
            assert_eq!(
                vdd.sites.len(),
                3,
                "{block}/{pdk}: no silent edge filtering on forwarded vdd sites"
            );
            for site in &vdd.sites {
                assert_eq!(
                    site.origins.len(),
                    1,
                    "{block}/{pdk}: vdd site {:?} origin count",
                    site.key
                );
                assert_eq!(site.origins[0].instance, "XB1");
                assert_eq!(site.origins[0].port, "vdd");
                assert_eq!(site.origins[0].site_key, site.key);
            }

            // 2. Whole-forward requirements emitted for `a_l` (`XB1.a`), `a_r` (`XB2.a`),
            //    `y_r` (`XB2.y`), and `vdd` (`XB1.vdd`), while rewritten `y_l` and explicit
            //    multi-site `vss` have NO WholeForwardRequirement.
            let wf_map: std::collections::BTreeMap<&str, (&str, &str)> = iface
                .requirements
                .iter()
                .filter_map(|r| match &r.kind {
                    Some(requirement::Kind::WholeForward(wf)) => {
                        let origin = r.origin.as_option().expect("whole_forward origin");
                        assert!(matches!(
                            &origin.source,
                            Some(requirement_origin::Source::Child(c))
                                if c.instance == wf.instance && c.child_port == wf.child_port
                        ));
                        Some((
                            r.port.as_str(),
                            (wf.instance.as_str(), wf.child_port.as_str()),
                        ))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                wf_map.get("a_l"),
                Some(&("XB1", "a")),
                "{block}/{pdk}: a_l whole-forwarded from XB1.a through 2 private cuts"
            );
            assert_eq!(wf_map.get("a_r"), Some(&("XB2", "a")));
            assert_eq!(wf_map.get("y_r"), Some(&("XB2", "y")));
            assert_eq!(wf_map.get("vdd"), Some(&("XB1", "vdd")));
            assert!(
                !wf_map.contains_key("y_l"),
                "{block}/{pdk}: y_l was rewritten"
            );
            assert!(
                !wf_map.contains_key("vss"),
                "{block}/{pdk}: vss is explicit"
            );

            // 3. Rewritten `y_l` carries native m4 wire metal from `inner` with empty `origins`
            //    (never leaking private subcell names `inner` or `mid`).
            let yl = iface.ports.iter().find(|p| p.name == "y_l").expect("y_l");
            assert!(yl.single_unnamed_site, "{block}/{pdk}");
            assert_eq!(yl.sites.len(), 1);
            assert_eq!(yl.sites[0].layer, "m4");
            assert!(
                yl.sites[0].origins.is_empty(),
                "{block}/{pdk}: private native metal must not emit private subcell SiteOrigin: {:?}",
                yl.sites[0].origins
            );

            // 4. Explicit multi-site `vss` (`b1` selected via `contact_set(r_mid, net("vss"), only_sites=["main"])`,
            //    `b2` from `XB2.vss` `"left"`) preserves direct-child `SiteOrigin`s across 2 private cuts
            //    and carries `connect(port("vss"), all_sites = True)`.
            let vss = iface.ports.iter().find(|p| p.name == "vss").expect("vss");
            let vss_b1 = vss.sites.iter().find(|s| s.key == "b1").expect("vss.b1");
            let vss_b2 = vss.sites.iter().find(|s| s.key == "b2").expect("vss.b2");
            assert_eq!(vss_b1.origins.len(), 1);
            assert_eq!(
                (
                    vss_b1.origins[0].instance.as_str(),
                    vss_b1.origins[0].port.as_str(),
                    vss_b1.origins[0].site_key.as_str()
                ),
                ("XB1", "vss", "left"),
                "{block}/{pdk}: vss.b1 must preserve XB1.vss.left SiteOrigin through 2 private cuts"
            );
            assert_eq!(vss_b2.origins.len(), 1);
            assert_eq!(
                (
                    vss_b2.origins[0].instance.as_str(),
                    vss_b2.origins[0].port.as_str(),
                    vss_b2.origins[0].site_key.as_str()
                ),
                ("XB2", "vss", "left")
            );
            assert!(
                iface.requirements.iter().any(|r| {
                    r.port == "vss"
                        && matches!(
                            &r.kind,
                            Some(requirement::Kind::Connect(c))
                                if c.form.as_known() == Some(ConnectForm::CONNECT_FORM_ALL_OF)
                                    && c.site_keys == vec!["b1", "b2"]
                        )
                }),
                "{block}/{pdk}: expected connect(vss, all_sites = True)"
            );

            // 5. Private landmark propagated across 2 cuts aligns exactly with XB2's `rails_mid`.
            let prop_mid = iface
                .landmarks
                .iter()
                .find(|l| l.name == "propagated_mid")
                .expect("propagated_mid");
            let right_mid = iface
                .landmarks
                .iter()
                .find(|l| l.name == "right_mid")
                .expect("right_mid");
            assert_eq!(prop_mid.axis.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(
                prop_mid.coordinate_quarter_nm, right_mid.coordinate_quarter_nm,
                "{block}/{pdk}: aligned 2-level private landmark must equal XB2 rails_mid"
            );

            // 6. External wiring integration across 2-level private cuts:
            //    - `WholeForward` on `vdd` resolves child `all_of = ["left", "right"]` cleanly,
            //      and `forward_group` members (`a_l`, `a_r`, `y_r`) resolve `[all_of [""]]`.
            //    - `vdd` derives `can_leave_open = false` because `XB1.vdd:right` stays on a
            //      separate external component from `XB1.vdd:left` + `XB2.vdd`, whereas `vss`
            //      (whose children both allow `any_of` and share the external `right` bridge)
            //      and all signal ports derive `can_leave_open = true`.
            let vdd_wf = iface
                .requirements
                .iter()
                .find_map(|r| match (&r.port == "vdd", &r.kind) {
                    (true, Some(requirement::Kind::WholeForward(wf))) => Some(wf),
                    _ => None,
                })
                .expect("vdd WholeForwardRequirement");
            assert_eq!(
                vdd_wf.resolved_connects.len(),
                1,
                "{block}/{pdk}: expected resolved connect on forwarded vdd"
            );
            assert_eq!(
                vdd_wf.resolved_connects[0].form.as_known(),
                Some(ConnectForm::CONNECT_FORM_ALL_OF),
                "{block}/{pdk}"
            );
            assert_eq!(
                vdd_wf.resolved_connects[0].site_keys,
                vec!["left", "right"],
                "{block}/{pdk}"
            );
            for sig_port in ["a_l", "a_r", "y_r"] {
                let wf = iface
                    .requirements
                    .iter()
                    .find_map(|r| match (r.port == sig_port, &r.kind) {
                        (true, Some(requirement::Kind::WholeForward(wf))) => Some(wf),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{block}/{pdk}: missing WholeForward on {sig_port}"));
                assert_eq!(
                    wf.resolved_connects.len(),
                    1,
                    "{block}/{pdk}: expected resolved connect on {sig_port}"
                );
                assert_eq!(
                    wf.resolved_connects[0].site_keys,
                    vec![""],
                    "{block}/{pdk}: {sig_port}"
                );
            }
            assert!(
                !vdd.can_leave_open,
                "{block}/{pdk}: vdd with disconnected XB1.vdd:right must derive can_leave_open=false"
            );
            assert!(
                vss.can_leave_open,
                "{block}/{pdk}: vss bridged on any_of right sites must derive can_leave_open=true"
            );
            for sig_port in ["a_l", "a_r", "y_l", "y_r"] {
                let p = iface
                    .ports
                    .iter()
                    .find(|p| p.name == sig_port)
                    .expect("signal port");
                assert!(
                    p.can_leave_open,
                    "{block}/{pdk}: {sig_port} must derive can_leave_open=true"
                );
            }
        }
    }
}

#[test]
fn private_subcell_preserves_backing_pins_and_native_site_names() {
    for pdk in ["GF180MCUD", "SKY130A"] {
        let flat_cells: Library = read_proto(&format!("INV_THREE_STOP_AUTHORED_{pdk}_CELLS"));
        let priv_cells: Library = read_proto(&format!("INV_THREE_STOP_PRIVATE_{pdk}_CELLS"));
        let priv_bindings: DrawingBindings =
            read_proto(&format!("INV_THREE_STOP_PRIVATE_{pdk}_BINDINGS"));

        let top_y_pins = |lib: &Library| -> Vec<(String, i64, i64, i64, i64)> {
            let top = lib
                .cells
                .iter()
                .rev()
                .find(|c| c.name == lib.top)
                .expect("top cell");
            let Some(cell::Body::Geometry(g)) = &top.body else {
                panic!("expected Geometry body for {}", lib.top);
            };
            let mut pins: Vec<_> = g
                .pins
                .iter()
                .filter(|p| p.net == "y")
                .map(|p| {
                    let r = p.rect.as_option().expect("pin rect");
                    (p.layer.clone(), r.x0, r.y0, r.x1, r.y1)
                })
                .collect();
            pins.sort();
            pins
        };

        let flat_y = top_y_pins(&flat_cells);
        let priv_y = top_y_pins(&priv_cells);
        assert_eq!(
            flat_y.len(),
            2,
            "{pdk}: expected 2 physical y pins on flat three-stop inverter"
        );
        assert_eq!(
            priv_y.len(),
            flat_y.len(),
            "{pdk}: private subcell forwarding must preserve individual backing y pin count"
        );

        let a_fwds: Vec<_> = priv_bindings
            .forwarded_copies
            .iter()
            .filter(|fc| fc.parent_port == "a")
            .collect();
        assert!(
            !a_fwds.is_empty(),
            "{pdk}: expected ForwardedCopy for private subcell port a"
        );
        for fc in &a_fwds {
            assert_eq!(
                fc.child_site_key, "access_a",
                "{pdk}: native private site key must survive flattening into ForwardedCopy: {fc:?}"
            );
        }

        let y_fwds: Vec<_> = priv_bindings
            .forwarded_copies
            .iter()
            .filter(|fc| fc.parent_port == "y")
            .collect();
        assert_eq!(
            y_fwds.len(),
            2,
            "{pdk}: expected one ForwardedCopy per preserved backing y pin: {y_fwds:?}"
        );
        for fc in &y_fwds {
            assert_eq!(
                fc.child_site_key, "",
                "{pdk}: single unnamed private y site must not acquire synthetic pin_N origins: {fc:?}"
            );
        }

        let y_sb = priv_bindings
            .site_backings
            .iter()
            .find(|sb| sb.port == "y")
            .expect("y site_backing");
        assert_eq!(
            y_sb.pin_indices.len(),
            2,
            "{pdk}: y site_backing must reference both preserved physical y pins: {y_sb:?}"
        );
    }
}

#[test]
fn continuable_blocks_publish_and_preserve_strips_across_both_pdks() {
    use circuit_rust_proto::ledare::port;

    fn strip_of<'a>(
        iface: &'a PhysicalInterface,
        port_name: &str,
    ) -> (
        &'a str,
        &'a physical_interface_rust_proto::ledare::DesignatedConductor,
    ) {
        let p = iface
            .ports
            .iter()
            .find(|p| p.name == port_name)
            .unwrap_or_else(|| panic!("missing port {port_name}"));
        assert_eq!(p.sites.len(), 1);
        let site = &p.sites[0];
        let des = site
            .designated
            .as_option()
            .unwrap_or_else(|| panic!("port {port_name} missing DesignatedConductor"));
        (site.layer.as_str(), des)
    }
    let cont_ends = |des: &physical_interface_rust_proto::ledare::DesignatedConductor| {
        let mut ends: Vec<port::Edge> = des
            .mating_ends
            .iter()
            .filter(|e| e.continuable)
            .filter_map(|e| e.side.as_known())
            .collect();
        ends.sort_by_key(|e| *e as i32);
        ends
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        let (inv_stk, _, _) = load_published("inv_cont_stick", pdk);
        let (inv_scr, _, _) = load_published("inv_cont_script", pdk);
        let (par_stk, _, _) = load_published("cont_parent_stick", pdk);
        let (par_scr, _, _) = load_published("cont_parent_script", pdk);
        let (turned, _, _) = load_published("turned_cont_stick", pdk);

        // 1. Leaf inverters (Stick and Script) publish identical continuable axes & ends on both PDKs.
        for (name, inv) in [("inv_cont_stick", &inv_stk), ("inv_cont_script", &inv_scr)] {
            let out = inv.outline.as_option().expect("outline");
            let (vdd_l, vdd_d) = strip_of(inv, "vdd");
            assert_eq!(vdd_l, "m1", "{name}/{pdk}");
            assert_eq!(vdd_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!((vdd_d.x0, vdd_d.x1), (out.x0, out.x1), "{name}/{pdk}");
            assert_eq!(cont_ends(vdd_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

            let (vss_l, vss_d) = strip_of(inv, "vss");
            assert_eq!(vss_l, "m1", "{name}/{pdk}");
            assert_eq!(vss_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!((vss_d.x0, vss_d.x1), (out.x0, out.x1), "{name}/{pdk}");
            assert_eq!(cont_ends(vss_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

            let (a_l, a_d) = strip_of(inv, "a");
            assert_eq!(a_l, "m3", "{name}/{pdk}");
            assert_eq!(a_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
            assert_eq!((a_d.y0, a_d.y1), (out.y0, out.y1), "{name}/{pdk}");
            assert_eq!(cont_ends(a_d), vec![port::Edge::TOP, port::Edge::BOTTOM]);

            let (y_l, y_d) = strip_of(inv, "y");
            assert_eq!(y_l, "m3", "{name}/{pdk}");
            assert_eq!(y_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
            assert_eq!(y_d.y1, out.y1, "{name}/{pdk}");
            assert_eq!(cont_ends(y_d), vec![port::Edge::TOP]);

            let mut offer_ends: Vec<(&str, port::Edge)> = inv
                .guarantees
                .iter()
                .filter_map(|g| match &g.kind {
                    Some(guarantee::Kind::MatingOffer(m)) if m.continuable => {
                        Some((m.port.as_str(), m.side.as_known().expect("known side")))
                    }
                    _ => None,
                })
                .collect();
            offer_ends.sort_by_key(|(p, e)| (*p, *e as i32));
            assert_eq!(
                offer_ends,
                vec![
                    ("a", port::Edge::TOP),
                    ("a", port::Edge::BOTTOM),
                    ("vdd", port::Edge::LEFT),
                    ("vdd", port::Edge::RIGHT),
                    ("vss", port::Edge::LEFT),
                    ("vss", port::Edge::RIGHT),
                    ("y", port::Edge::TOP),
                ],
                "{name}/{pdk}: expected MatingOfferGuarantees for all 7 continuable ends"
            );
        }

        let inv_vdd_w = {
            let (_, d) = strip_of(&inv_stk, "vdd");
            d.y1 - d.y0
        };
        let inv_vss_w = {
            let (_, d) = strip_of(&inv_stk, "vss");
            d.y1 - d.y0
        };
        assert_eq!(
            inv_vdd_w,
            {
                let (_, d) = strip_of(&inv_scr, "vdd");
                d.y1 - d.y0
            },
            "{pdk}: Stick and Script leaf inverters must produce matching vdd rail width"
        );
        assert_eq!(
            inv_vss_w,
            {
                let (_, d) = strip_of(&inv_scr, "vss");
                d.y1 - d.y0
            },
            "{pdk}: Stick and Script leaf inverters must produce matching vss rail width"
        );

        // 2. Both Stick parent (with private subcell) and Script parent (with reversed & via-split
        //    bridges) preserve exact rail strip widths across the full parent span and preserve
        //    intact forwarded `a` and one-ended `y` continuable strips.
        for (name, par) in [
            ("cont_parent_stick", &par_stk),
            ("cont_parent_script", &par_scr),
        ] {
            let out = par.outline.as_option().expect("outline");
            let (_, vdd_d) = strip_of(par, "vdd");
            assert_eq!(vdd_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!((vdd_d.x0, vdd_d.x1), (out.x0, out.x1), "{name}/{pdk}");
            assert_eq!(vdd_d.y1 - vdd_d.y0, inv_vdd_w, "{name}/{pdk}: vdd width");
            assert_eq!(cont_ends(vdd_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

            let (_, vss_d) = strip_of(par, "vss");
            assert_eq!(vss_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!((vss_d.x0, vss_d.x1), (out.x0, out.x1), "{name}/{pdk}");
            assert_eq!(vss_d.y1 - vss_d.y0, inv_vss_w, "{name}/{pdk}: vss width");
            assert_eq!(cont_ends(vss_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

            let (_, a_d) = strip_of(par, "a");
            assert_eq!(a_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
            assert_eq!(cont_ends(a_d), vec![port::Edge::TOP]);

            let (_, y_d) = strip_of(par, "y");
            assert_eq!(y_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
            assert_eq!(cont_ends(y_d), vec![port::Edge::TOP]);
        }

        // Verify the m2 side branch off `v_vss_mid` in `cont_parent_script` did NOT inherit the wide m1 rail width!
        let scr_cells: Library =
            read_proto(&format!("CONT_PARENT_SCRIPT_{}_CELLS", pdk.to_uppercase()));
        let top_geom = scr_cells
            .cells
            .iter()
            .find(|c| c.name == scr_cells.top)
            .and_then(|c| match &c.body {
                Some(cell::Body::Geometry(g)) => Some(g),
                _ => None,
            })
            .expect("cont_parent_script top geometry");
        // Measure the exact width of `vss_m2_branch` at the top edge of the parent outline
        // (independent of canonical slab splitting around the `v_vss_mid` pad).
        let par_scr_out = par_scr.outline.as_option().expect("outline");
        let top_m2_slabs: Vec<&cell_rust_proto::ledare::Rect> = top_geom
            .shapes
            .iter()
            .filter(|s| s.layer == "m2" && s.net == "vss")
            .filter_map(|s| s.rect.as_option())
            .filter(|r| r.y1 == par_scr_out.y1)
            .collect();
        assert!(
            !top_m2_slabs.is_empty(),
            "{pdk}: expected vertical m2 side branch reaching top edge on vss in cont_parent_script"
        );
        let branch_x0 = top_m2_slabs.iter().map(|r| r.x0).min().unwrap();
        let branch_x1 = top_m2_slabs.iter().map(|r| r.x1).max().unwrap();
        let branch_w = branch_x1 - branch_x0;
        assert!(
            branch_w < inv_vss_w,
            "{pdk}: m2 side branch width {branch_w} must remain narrower than continued m1 rail \
             width {inv_vss_w}"
        );

        // 3. Turned 90-degree Stick parent continues vertical m1 rails both above and below and
        //    preserves rotated horizontal `a` and one-ended `to = "left"` `y`.
        let t_out = turned.outline.as_option().expect("outline");
        let (tvdd_l, tvdd_d) = strip_of(&turned, "vdd");
        assert_eq!(tvdd_l, "m1", "turned/{pdk}");
        assert_eq!(tvdd_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
        assert_eq!((tvdd_d.y0, tvdd_d.y1), (t_out.y0, t_out.y1), "turned/{pdk}");
        assert_eq!(tvdd_d.x1 - tvdd_d.x0, inv_vdd_w, "turned/{pdk}: vdd width");
        assert_eq!(cont_ends(tvdd_d), vec![port::Edge::TOP, port::Edge::BOTTOM]);

        let (tvss_l, tvss_d) = strip_of(&turned, "vss");
        assert_eq!(tvss_l, "m1", "turned/{pdk}");
        assert_eq!(tvss_d.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
        assert_eq!((tvss_d.y0, tvss_d.y1), (t_out.y0, t_out.y1), "turned/{pdk}");
        assert_eq!(tvss_d.x1 - tvss_d.x0, inv_vss_w, "turned/{pdk}: vss width");
        assert_eq!(cont_ends(tvss_d), vec![port::Edge::TOP, port::Edge::BOTTOM]);

        let (ta_l, ta_d) = strip_of(&turned, "a");
        assert_eq!(ta_l, "m3", "turned/{pdk}");
        assert_eq!(ta_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!(cont_ends(ta_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

        let (ty_l, ty_d) = strip_of(&turned, "y");
        assert_eq!(ty_l, "m3", "turned/{pdk}");
        assert_eq!(ty_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!(ty_d.x0, t_out.x0, "turned/{pdk}");
        assert_eq!(cont_ends(ty_d), vec![port::Edge::LEFT]);

        // 4. Reversed tap-rail extensions and via-aliased continuation tail publish
        //    identical full-span continuable supply strips on both PDKs.
        let (inv_rev, _, _) = load_published("inv_cont_reversed_script", pdk);
        let rev_out = inv_rev.outline.as_option().expect("outline");
        let (rvdd_l, rvdd_d) = strip_of(&inv_rev, "vdd");
        assert_eq!(rvdd_l, "m1", "inv_cont_reversed_script/{pdk}");
        assert_eq!(rvdd_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!((rvdd_d.x0, rvdd_d.x1), (rev_out.x0, rev_out.x1));
        assert_eq!(rvdd_d.y1 - rvdd_d.y0, inv_vdd_w);
        assert_eq!(cont_ends(rvdd_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);
        let (rvss_l, rvss_d) = strip_of(&inv_rev, "vss");
        assert_eq!(rvss_l, "m1", "inv_cont_reversed_script/{pdk}");
        assert_eq!(rvss_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!((rvss_d.x0, rvss_d.x1), (rev_out.x0, rev_out.x1));
        assert_eq!(rvss_d.y1 - rvss_d.y0, inv_vss_w);
        assert_eq!(cont_ends(rvss_d), vec![port::Edge::LEFT, port::Edge::RIGHT]);

        // 5. Exporting a tap-rail extension segment with `along = <rail>` publishes
        //    a left-continuable m1 strip in both Stick and Procedural on both PDKs.
        for name in ["inv_cont_rail_ext_stick", "inv_cont_rail_ext_script"] {
            let (ext_iface, _, _) = load_published(name, pdk);
            let ext_out = ext_iface.outline.as_option().expect("outline");
            let (evdd_l, evdd_d) = strip_of(&ext_iface, "vdd");
            assert_eq!(evdd_l, "m1", "{name}/{pdk}");
            assert_eq!(evdd_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
            assert_eq!(evdd_d.x0, ext_out.x0, "{name}/{pdk}");
            assert_eq!(evdd_d.y1 - evdd_d.y0, inv_vdd_w, "{name}/{pdk}");
            assert_eq!(cont_ends(evdd_d), vec![port::Edge::LEFT]);
        }

        // 6. Procedural parent sharing an ordinary terminal between uncontinued `vdd_l`
        //    and continued `run(vdd_bridge)` publishes cleanly without redundant width.
        let (ord_run, _, _) = load_published("cont_ordinary_run_script", pdk);
        let ord_out = ord_run.outline.as_option().expect("outline");
        let (ovdd_l, ovdd_d) = strip_of(&ord_run, "vdd");
        assert_eq!(ovdd_l, "m1", "cont_ordinary_run_script/{pdk}");
        assert_eq!(ovdd_d.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
        assert_eq!(ovdd_d.x1, ord_out.x1, "cont_ordinary_run_script/{pdk}");
        assert_eq!(
            ovdd_d.y1 - ovdd_d.y0,
            inv_vdd_w,
            "cont_ordinary_run_script/{pdk}"
        );
        assert_eq!(cont_ends(ovdd_d), vec![port::Edge::RIGHT]);
    }
}

#[test]
fn mating_offers_reaches_group_checked_abutment_facing_meet_and_line_at_parity_on_both_pdks() {
    use circuit_rust_proto::ledare::port;

    let mating_ends_of = |iface: &PhysicalInterface, port_name: &str| -> Vec<(port::Edge, bool)> {
        let p = iface
            .ports
            .iter()
            .find(|p| p.name == port_name)
            .unwrap_or_else(|| panic!("missing port {port_name}"));
        let d = p.sites[0]
            .designated
            .as_option()
            .unwrap_or_else(|| panic!("missing designated strip on {port_name}"));
        let mut ends: Vec<(port::Edge, bool)> = d
            .mating_ends
            .iter()
            .map(|e| (e.side.as_known().expect("edge"), e.continuable))
            .collect();
        ends.sort_by_key(|(s, _)| *s as i32);
        ends
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Both Stick and Procedural grouped leaves publish four-sided abutment, `reaches_group`,
        //    agreed `continuable` + `reaches` on `vdd`, optional `x = None` landmark preservation,
        //    `y_col` guaranteed at `x = 0`, and `rails_mid` locally positioned at `y = 0`.
        for leaf_name in ["mating_leaf_stick", "mating_leaf_script"] {
            let (leaf, _, _) = load_published(leaf_name, pdk);
            let abut_edges: Vec<port::Edge> = leaf
                .guarantees
                .iter()
                .filter_map(|g| match &g.kind {
                    Some(guarantee::Kind::Abutment(a)) => Some(a.edges.as_slice()),
                    _ => None,
                })
                .flatten()
                .filter_map(|e| e.as_known())
                .collect();
            assert_eq!(
                abut_edges.len(),
                4,
                "{leaf_name}/{pdk}: expected all 4 abutting sides"
            );
            assert_eq!(
                mating_ends_of(&leaf, "a"),
                vec![(port::Edge::TOP, false), (port::Edge::BOTTOM, false)],
                "{leaf_name}/{pdk}: a via reaches_group"
            );
            assert_eq!(
                mating_ends_of(&leaf, "y"),
                vec![(port::Edge::TOP, false), (port::Edge::BOTTOM, false)],
                "{leaf_name}/{pdk}: y via reaches_group"
            );
            assert_eq!(
                mating_ends_of(&leaf, "vdd"),
                vec![(port::Edge::LEFT, true), (port::Edge::RIGHT, true)],
                "{leaf_name}/{pdk}: continuable + reaches agree on vdd"
            );
            assert_eq!(
                mating_ends_of(&leaf, "vss"),
                vec![(port::Edge::LEFT, true), (port::Edge::RIGHT, true)],
                "{leaf_name}/{pdk}: continuable vss"
            );

            // `vdd_rail` stays published despite `line_at(..., y = None)`; `y_col == 0`; `a_col == -3000 nm`.
            assert!(
                leaf.landmarks.iter().any(|l| l.name == "vdd_rail"),
                "{leaf_name}/{pdk}: vdd_rail landmark must remain published"
            );
            let y_col = leaf
                .landmarks
                .iter()
                .find(|l| l.name == "y_col")
                .expect("y_col");
            assert_eq!(y_col.coordinate_quarter_nm, 0, "{leaf_name}/{pdk}");
            let a_col = leaf
                .landmarks
                .iter()
                .find(|l| l.name == "a_col")
                .expect("a_col");
            assert_eq!(
                a_col.coordinate_quarter_nm,
                -3000 * 4,
                "{leaf_name}/{pdk}: local statement line_at(midline(a_pin), x = -3000)"
            );
            assert!(
                leaf.guarantees.iter().any(|g| matches!(
                    &g.kind,
                    Some(guarantee::Kind::PublishedPosition(pos))
                        if pos.landmark == "y_col" && pos.coordinate_nm == 0
                )),
                "{leaf_name}/{pdk}: PublishedPosition guarantee on y_col expected"
            );
            assert!(
                !leaf.guarantees.iter().any(|g| matches!(
                    &g.kind,
                    Some(guarantee::Kind::PublishedPosition(pos))
                        if pos.landmark == "vdd_rail" || pos.landmark == "a_col"
                )),
                "{leaf_name}/{pdk}: y = None and statement-only line_at must not publish PublishedPosition"
            );
        }

        // 2. Moving `line_at(landmark("y_col"), x = 0)` from `guarantees` to `statements`
        //    preserves drawn geometry, landmarks, and extraction points identically, while
        //    dropping only the published `PublishedPosition` guarantee!
        let (leaf_g, _, _) = load_published("mating_leaf_stick", pdk);
        let (leaf_s, _, _) = load_published("mating_leaf_stmt_stick", pdk);
        assert_eq!(
            leaf_g.landmarks, leaf_s.landmarks,
            "{pdk}: landmarks must match identically between guarantees and statements"
        );
        assert_eq!(
            leaf_g.outline, leaf_s.outline,
            "{pdk}: outline must match identically between guarantees and statements"
        );
        assert!(
            !leaf_s
                .guarantees
                .iter()
                .any(|g| matches!(&g.kind, Some(guarantee::Kind::PublishedPosition(_)))),
            "{pdk}: statement-only line_at must not publish PublishedPosition guarantee"
        );
        let cells_g: Library =
            read_proto(&format!("MATING_LEAF_STICK_{}_CELLS", pdk.to_uppercase()));
        let cells_s: Library = read_proto(&format!(
            "MATING_LEAF_STMT_STICK_{}_CELLS",
            pdk.to_uppercase()
        ));
        fn top_geom(lib: &Library) -> &cell_rust_proto::ledare::Geometry {
            lib.cells
                .iter()
                .find_map(|c| match (&c.body, c.name == lib.top) {
                    (Some(cell::Body::Geometry(g)), true) => Some(g.as_ref()),
                    _ => None,
                })
                .expect("top geometry")
        }
        assert_eq!(
            top_geom(&cells_g),
            top_geom(&cells_s),
            "{pdk}: moving line_at(landmark) between guarantees and statements must preserve identical geometry"
        );
        let bind_g: DrawingBindings = read_proto(&format!(
            "MATING_LEAF_STICK_{}_BINDINGS",
            pdk.to_uppercase()
        ));
        let bind_s: DrawingBindings = read_proto(&format!(
            "MATING_LEAF_STMT_STICK_{}_BINDINGS",
            pdk.to_uppercase()
        ));
        assert_eq!(
            bind_g.site_backings, bind_s.site_backings,
            "{pdk}: extraction points and site backings must remain identical"
        );

        // 3. Both Stick and Procedural parents stack X1 over X2 at zero gap with facing-end `meet`
        //    and re-offer forwarded `a` (top ONLY) and `y` (bottom ONLY), clearing child ends.
        for par_name in ["mating_parent_stick", "mating_parent_script"] {
            let (par, _, _) = load_published(par_name, pdk);
            assert_eq!(
                mating_ends_of(&par, "a"),
                vec![(port::Edge::TOP, false)],
                "{par_name}/{pdk}: forwarded X1.a must re-offer top ONLY"
            );
            assert_eq!(
                mating_ends_of(&par, "y"),
                vec![(port::Edge::BOTTOM, false)],
                "{par_name}/{pdk}: forwarded X2.y must re-offer bottom ONLY"
            );
            assert_eq!(
                mating_ends_of(&par, "vdd"),
                vec![(port::Edge::TOP, false), (port::Edge::BOTTOM, false)],
                "{par_name}/{pdk}"
            );
            assert_eq!(
                mating_ends_of(&par, "vss"),
                vec![(port::Edge::TOP, false), (port::Edge::BOTTOM, false)],
                "{par_name}/{pdk}"
            );
            let mid_x = par
                .landmarks
                .iter()
                .find(|l| l.name == "mid_x")
                .expect("mid_x");
            let x2_a_x = par
                .landmarks
                .iter()
                .find(|l| l.name == "x2_a_x")
                .expect("x2_a_x");
            assert_eq!(
                mid_x.coordinate_quarter_nm, x2_a_x.coordinate_quarter_nm,
                "{par_name}/{pdk}: facing-end meet must align X1.y_col and X2.a_col identically"
            );
            let supply_mid = par
                .landmarks
                .iter()
                .find(|l| l.name == "supply_mid")
                .expect("supply_mid");
            assert_eq!(
                supply_mid.coordinate_quarter_nm, 0,
                "{par_name}/{pdk}: bound midpoint supply_mid must sit at x = 0"
            );
        }
    }
}

#[test]
fn forwarded_partial_column_abutment_and_reaches_along_rail_on_both_pdks() {
    use circuit_rust_proto::ledare::port;

    fn site_of<'a>(
        iface: &'a PhysicalInterface,
        port_name: &str,
    ) -> &'a physical_interface_rust_proto::ledare::Site {
        let p = iface
            .ports
            .iter()
            .find(|p| p.name == port_name)
            .unwrap_or_else(|| panic!("missing port {port_name}"));
        assert_eq!(p.sites.len(), 1, "expected single site on {port_name}");
        &p.sites[0]
    }
    let mating_ends_of = |iface: &PhysicalInterface, port_name: &str| -> Vec<(port::Edge, bool)> {
        let d = site_of(iface, port_name)
            .designated
            .as_option()
            .unwrap_or_else(|| panic!("missing designated strip on {port_name}"));
        let mut ends: Vec<(port::Edge, bool)> = d
            .mating_ends
            .iter()
            .map(|e| (e.side.as_known().expect("edge"), e.continuable))
            .collect();
        ends.sort_by_key(|(s, _)| *s as i32);
        ends
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Both a child-block wrapper and a private-subcell wrapper forwarding
        //    an `edge_part(a_pin, "top")` partial column with `reaches(port("a"), to = "top")`,
        //    `reaches(port("y"), to = "top")`, and `abut("top")` pass abutment checks while
        //    keeping the public `a` access site strictly partial (not enlarged to the
        //    full-height backing M3 column).
        let (leaf, _, _) = load_published("mating_partial_leaf_stick", pdk);
        let leaf_out = leaf.outline.as_option().expect("leaf outline");
        let leaf_a = site_of(&leaf, "a").designated.as_option().expect("leaf a");
        assert_eq!(leaf_a.y1, leaf_out.y1, "partial_leaf/{pdk}");
        assert!(
            leaf_a.y0 > leaf_out.y0,
            "partial_leaf/{pdk}: edge_part site must remain strictly shorter than full height ({} vs {})",
            leaf_a.y0,
            leaf_out.y0
        );
        let partial_height = leaf_a.y1 - leaf_a.y0;
        let full_height = leaf_out.y1 - leaf_out.y0;

        for wrapper_name in [
            "mating_partial_wrapper_stick",
            "mating_partial_subcell_stick",
        ] {
            let (wrap, _, _) = load_published(wrapper_name, pdk);
            let wrap_out = wrap.outline.as_option().expect("wrapper outline");
            let wrap_a_site = site_of(&wrap, "a");
            let wrap_a_des = wrap_a_site
                .designated
                .as_option()
                .expect("wrapper a designated");
            assert_eq!(
                mating_ends_of(&wrap, "a"),
                vec![(port::Edge::TOP, false)],
                "{wrapper_name}/{pdk}: a must offer top mating end"
            );
            assert_eq!(
                mating_ends_of(&wrap, "y"),
                vec![(port::Edge::TOP, false)],
                "{wrapper_name}/{pdk}: y must offer top mating end"
            );
            assert_eq!(wrap_a_des.y1, wrap_out.y1, "{wrapper_name}/{pdk}");
            assert_eq!(
                wrap_a_des.y1 - wrap_a_des.y0,
                partial_height,
                "{wrapper_name}/{pdk}: forwarded partial site height must not be enlarged"
            );
            assert!(
                wrap_a_des.y0 > wrap_out.y0,
                "{wrapper_name}/{pdk}: forwarded partial site must stay strictly above bottom edge"
            );
            // Verify public site region bounds match the partial designated strip (not full height).
            let reg = wrap_a_site.region.as_option().expect("wrapper a region");
            let reg_y0 = reg
                .slabs
                .iter()
                .flat_map(|s| &s.y_intervals)
                .map(|iv| iv.y0)
                .min()
                .expect("non-empty slabs");
            let reg_y1 = reg
                .slabs
                .iter()
                .flat_map(|s| &s.y_intervals)
                .map(|iv| iv.y1)
                .max()
                .expect("non-empty slabs");
            assert_eq!(
                (reg_y0, reg_y1),
                (wrap_a_des.y0, wrap_a_des.y1),
                "{wrapper_name}/{pdk}: public site region must not be widened to backing column"
            );

            // Confirm the underlying full-height M3 backing conductor truly spans full cell height.
            let lib: Library = read_proto(&format!(
                "{}_{}_CELLS",
                wrapper_name.to_uppercase(),
                pdk.to_uppercase()
            ));
            let has_full_height_m3_a = lib.cells.iter().any(|c| match &c.body {
                Some(cell::Body::Geometry(g)) => g.shapes.iter().any(|s| {
                    s.layer == "m3"
                        && s.net == "a"
                        && s.rect
                            .as_option()
                            .is_some_and(|r| r.y1 - r.y0 == full_height)
                }),
                _ => false,
            });
            assert!(
                has_full_height_m3_a,
                "{wrapper_name}/{pdk}: expected full-height backing M3 rectangle on net a"
            );
        }

        // 2. Exporting a tap-rail left extension with `reaches(port("vdd"), to = "left", along = rail)`
        //    succeeds via the shared `resolve_along_contribution` helper in both Stick and
        //    Procedural on both PDKs.
        let (ref_leaf, _, _) = load_published("mating_leaf_stick", pdk);
        let ref_vdd_w = {
            let d = site_of(&ref_leaf, "vdd")
                .designated
                .as_option()
                .expect("ref vdd");
            d.y1 - d.y0
        };
        for rail_ext_name in ["mating_rail_ext_stick", "mating_rail_ext_script"] {
            let (iface, _, _) = load_published(rail_ext_name, pdk);
            let out = iface.outline.as_option().expect("outline");
            let vdd_site = site_of(&iface, "vdd");
            assert_eq!(vdd_site.layer, "m1", "{rail_ext_name}/{pdk}");
            let vdd_des = vdd_site.designated.as_option().expect("vdd designated");
            assert_eq!(
                vdd_des.orientation.as_known(),
                Some(Axis::AXIS_HORIZONTAL),
                "{rail_ext_name}/{pdk}"
            );
            assert_eq!(vdd_des.x0, out.x0, "{rail_ext_name}/{pdk}");
            assert!(
                vdd_des.x1 < out.x1,
                "{rail_ext_name}/{pdk}: left rail extension must not span to right edge"
            );
            assert_eq!(
                vdd_des.y1 - vdd_des.y0,
                ref_vdd_w,
                "{rail_ext_name}/{pdk}: extension strip must match rail width"
            );
            assert_eq!(
                mating_ends_of(&iface, "vdd"),
                vec![(port::Edge::LEFT, false)],
                "{rail_ext_name}/{pdk}: reaches(..., to = left, along = rail) must offer non-continuable left end"
            );
        }
    }
}

#[test]
fn external_wiring_end_to_end_passing_and_failing_dual_pdk_stick_and_script() {
    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Derived `can_leave_open` across real Stick & script layouts:
        //    - `out_dual.y` bridges X1.y and X2.y internally -> `can_leave_open = true`.
        //    - `out_split.yl` loads only `XL.y:left` with `XR.a` while forwarding both
        //      sites under `all_of` -> `can_leave_open = false`; `out_split.yr` inherits `true`.
        //    - `open_ok` leaves `out_dual.y` open via `no_connect()` -> passes with
        //      `DELIBERATELY_UNUSED`.
        //    - `buf_adj` joins abutting `inv_rail` M1 `vdd` rails via a direct mating seam.
        for style in ["stick", "script"] {
            let (dual_iface, _, _) = load_published(&format!("out_dual_{style}"), pdk);
            let dual_y = dual_iface.ports.iter().find(|p| p.name == "y").unwrap();
            assert!(
                dual_y.can_leave_open,
                "out_dual_{style}/{pdk}: internally bridged y must derive can_leave_open=true"
            );

            let (split_iface, _, _) = load_published(&format!("out_split_{style}"), pdk);
            let split_yl = split_iface.ports.iter().find(|p| p.name == "yl").unwrap();
            let split_yr = split_iface.ports.iter().find(|p| p.name == "yr").unwrap();
            assert!(
                !split_yl.can_leave_open,
                "out_split_{style}/{pdk}: split load on yl must derive can_leave_open=false"
            );
            assert!(
                split_yr.can_leave_open,
                "out_split_{style}/{pdk}: forwarded yr must inherit can_leave_open=true"
            );

            let (_, _, open_ok_rep) = load_published(&format!("open_ok_{style}"), pdk);
            assert!(
                open_ok_rep.entries.iter().any(|e| {
                    e.key == "external_wiring:open_pin:X1:y"
                        && e.status.as_known()
                            == Some(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED,
                            )
                }),
                "open_ok_{style}/{pdk}: expected DELIBERATELY_UNUSED entry for X1.y, got {:?}",
                open_ok_rep.entries
            );

            let (buf_adj_iface, _, _) = load_published(&format!("buf_adj_{style}"), pdk);
            let adj_vdd = buf_adj_iface
                .ports
                .iter()
                .find(|p| p.name == "vdd")
                .unwrap();
            assert!(
                adj_vdd.can_leave_open,
                "buf_adj_{style}/{pdk}: direct M1 mating seam between X1.vdd and X2.vdd must join them"
            );
        }

        // Private subcell `pass_through(unit)` forwarding `X1`'s pins to the
        // parent's `contact_set(stage, net)` exports preserves child support.
        let (sub_iface, _, sub_rep) = load_published("open_ok_subcell_stick", pdk);
        let sub_ports: Vec<&str> = sub_iface.ports.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            sub_ports,
            ["a", "vdd", "vss"],
            "open_ok_subcell_stick/{pdk}"
        );
        assert!(
            sub_rep.entries.iter().any(|e| {
                e.key == "external_wiring:open_pin:X1:y"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED)
            }),
            "open_ok_subcell_stick/{pdk}: expected DELIBERATELY_UNUSED entry for X1.y, got {:?}",
            sub_rep.entries
        );

        // 2. Deliberately failing dual-PDK fixtures (both Stick and script):
        //    (a) Unfed required site with flat connectivity through child (`cmp_*_unfed`).
        for block in ["cmp_stick_unfed_checked", "cmp_script_unfed_checked"] {
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(rep.checked, "{block}/{pdk}");
            assert!(!rep.passed, "{block}/{pdk}: unfed required sites must fail");
            let unfed: Vec<String> = rep
                .entries
                .iter()
                .filter_map(|e| e.counterexample.as_option())
                .flat_map(|ce| ce.unfed_branches.iter().cloned())
                .collect();
            assert!(
                unfed.iter().any(|b| b.contains("XL.vdd:right")),
                "{block}/{pdk}: missing XL.vdd:right counterexample in {unfed:?}"
            );
            assert!(
                unfed.iter().any(|b| b.contains("XR.vdd:left")),
                "{block}/{pdk}: missing XR.vdd:left counterexample in {unfed:?}"
            );
            let cov_diags: Vec<_> = rep
                .entries
                .iter()
                .filter(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                })
                .flat_map(|e| e.diagnostics.iter())
                .filter(|d| d.rule == "connect_coverage")
                .collect();
            assert_eq!(
                cov_diags.len(),
                2,
                "{block}/{pdk}: expected 2 connect_coverage diagnostics, got {cov_diags:?}"
            );
            for diag in &cov_diags {
                let decl = diag.declaring_location.as_option().unwrap_or_else(|| {
                    panic!("{block}/{pdk}: missing declaring_location on {diag:?}")
                });
                let use_loc = diag
                    .using_location
                    .as_option()
                    .unwrap_or_else(|| panic!("{block}/{pdk}: missing using_location on {diag:?}"));
                assert!(
                    !decl.file.is_empty() && decl.line > 0,
                    "{block}/{pdk}: invalid declaring_location {decl:?}"
                );
                assert!(
                    !use_loc.file.is_empty() && use_loc.line > 0,
                    "{block}/{pdk}: invalid using_location {use_loc:?}"
                );
            }
            // Partially failing `vdd` net must preserve successful per-choice
            // coverage witnesses (`XL.vdd:left` and `XR.vdd:right`) alongside
            // the two failing choices.
            let covered_vdd: Vec<_> = rep
                .entries
                .iter()
                .filter(|e| {
                    e.port == "vdd"
                        && e.key.starts_with("external_wiring:coverage:vdd:")
                        && e.status.as_known()
                            == Some(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                            )
                })
                .collect();
            assert_eq!(
                covered_vdd.len(),
                2,
                "{block}/{pdk}: expected 2 covered vdd choice entries alongside failures, got {:?}",
                rep.entries
            );
            for (inst, sk) in [("XL", "left"), ("XR", "right")] {
                let entry = covered_vdd
                    .iter()
                    .find(|e| e.occurrence_path == inst && e.site_key == sk)
                    .unwrap_or_else(|| {
                        panic!(
                            "{block}/{pdk}: missing covered choice entry for {inst}.vdd:{sk} in \
                             {covered_vdd:?}"
                        )
                    });
                assert!(
                    !entry.component_paths.is_empty(),
                    "{block}/{pdk}: covered {inst}.vdd:{sk} missing component_paths"
                );
                assert!(
                    !entry.covering_requirements.is_empty(),
                    "{block}/{pdk}: covered {inst}.vdd:{sk} missing covering_requirements"
                );
            }
        }

        //    (a2) Repeated `connect` declarations on one port (`all_of` satisfied,
        //         `any_of` insufficient): diagnostics must point to the second
        //         `connect` line rather than the first, and preserve satisfied witnesses.
        for (block, expected_any_of_line) in [
            ("cmp_multi_connect_stick_checked", 22u32),
            ("cmp_multi_connect_script_checked", 63u32),
        ] {
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(rep.checked, "{block}/{pdk}");
            assert!(!rep.passed, "{block}/{pdk}: insufficient any_of must fail");
            let cov_diags: Vec<_> = rep
                .entries
                .iter()
                .filter(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                })
                .flat_map(|e| e.diagnostics.iter())
                .filter(|d| d.rule == "connect_coverage")
                .collect();
            assert_eq!(
                cov_diags.len(),
                2,
                "{block}/{pdk}: expected 2 connect_coverage diagnostics, got {cov_diags:?}"
            );
            for diag in &cov_diags {
                let decl = diag.declaring_location.as_option().unwrap_or_else(|| {
                    panic!("{block}/{pdk}: missing declaring_location on {diag:?}")
                });
                assert_eq!(
                    decl.line, expected_any_of_line,
                    "{block}/{pdk}: expected second connect declaration at line \
                     {expected_any_of_line}, got {decl:?}"
                );
            }
            let covered_vdd: Vec<_> = rep
                .entries
                .iter()
                .filter(|e| {
                    e.port == "vdd"
                        && e.key.starts_with("external_wiring:coverage:vdd:")
                        && e.status.as_known()
                            == Some(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                            )
                })
                .collect();
            assert_eq!(
                covered_vdd.len(),
                2,
                "{block}/{pdk}: expected 2 covered vdd witnesses alongside failures, got \
                 {covered_vdd:?}"
            );
            assert!(
                covered_vdd.iter().all(|e| {
                    !e.component_paths.is_empty()
                        && e.covering_requirements
                            .iter()
                            .any(|r| r.contains("all_of") && r.contains("Lleft"))
                }),
                "{block}/{pdk}: expected Lleft all_of witnesses in {covered_vdd:?}"
            );
        }

        //    (a3) Composite private-subcell rail site via landing (`cont_parent_probe_stick`)
        //         publishes cleanly on both PDKs.
        let probe_rep: InterfaceReport = read_proto(&format!(
            "CONT_PARENT_PROBE_STICK_{}_REPORT",
            pdk.to_uppercase()
        ));
        assert!(
            probe_rep.checked && probe_rep.passed,
            "cont_parent_probe_stick/{pdk}: composite private-site via landing must pass: {:?}",
            probe_rep.entries
        );

        //    (b) `no_connect()` on child port with derived `can_leave_open = false`
        //        (direct child in Stick & script, and across an explicit private subcell cut).
        for block in [
            "open_bad_stick_checked",
            "open_bad_subcell_stick_checked",
            "open_bad_script_checked",
        ] {
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(rep.checked, "{block}/{pdk}");
            assert!(
                !rep.passed,
                "{block}/{pdk}: no_connect on can_leave_open=false must fail"
            );
            let nc_diag = rep
                .entries
                .iter()
                .filter(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                })
                .flat_map(|e| e.diagnostics.iter())
                .find(|d| d.rule == "no_connect")
                .unwrap_or_else(|| {
                    panic!(
                        "{block}/{pdk}: missing no_connect violation in {:?}",
                        rep.entries
                    )
                });
            let nc_decl = nc_diag.declaring_location.as_option().unwrap_or_else(|| {
                panic!("{block}/{pdk}: missing declaring_location on {nc_diag:?}")
            });
            let nc_use = nc_diag
                .using_location
                .as_option()
                .unwrap_or_else(|| panic!("{block}/{pdk}: missing using_location on {nc_diag:?}"));
            assert!(
                !nc_decl.file.is_empty(),
                "{block}/{pdk}: empty declaring_location on {nc_diag:?}"
            );
            assert!(
                !nc_use.file.is_empty() && nc_use.line > 0,
                "{block}/{pdk}: invalid using_location on {nc_diag:?}"
            );
        }

        //    (c) Locally optional site on a private subcell cut does not waive a child's
        //        required `connect` feed (`private_opt_unfed_stick_checked`).
        {
            let block = "private_opt_unfed_stick_checked";
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(rep.checked, "{block}/{pdk}");
            assert!(
                !rep.passed,
                "{block}/{pdk}: unfed child-required site hidden behind private optional_sites must fail"
            );
            let unfed: Vec<String> = rep
                .entries
                .iter()
                .filter_map(|e| e.counterexample.as_option())
                .flat_map(|ce| ce.unfed_branches.iter().cloned())
                .collect();
            assert!(
                unfed.iter().any(|b| b.contains("X1.vdd:right")),
                "{block}/{pdk}: missing X1.vdd:right counterexample in {unfed:?}"
            );
            assert!(
                rep.entries.iter().any(|e| {
                    e.key == "external_wiring:net:vss"
                        && e.status.as_known()
                            == Some(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                            )
                }),
                "{block}/{pdk}: forwarded any_of port vss across private cut must still pass"
            );
        }

        //    (d) `union` across two adjacent sites of one child without an external join.
        for block in [
            "union_unbridged_stick_checked",
            "union_unbridged_script_checked",
        ] {
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(rep.checked, "{block}/{pdk}");
            assert!(
                !rep.passed,
                "{block}/{pdk}: unbridged union across child sites must fail"
            );
            let union_diag = rep
                .entries
                .iter()
                .filter(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                })
                .flat_map(|e| e.diagnostics.iter())
                .find(|d| {
                    d.rule == "export_union"
                        && d.message.contains("X1.vdd:left")
                        && d.message.contains("X1.vdd:right")
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{block}/{pdk}: missing export_union violation naming both operands in {:?}",
                        rep.entries
                    )
                });
            let u_decl = union_diag
                .declaring_location
                .as_option()
                .unwrap_or_else(|| {
                    panic!("{block}/{pdk}: missing declaring_location on {union_diag:?}")
                });
            let u_use = union_diag.using_location.as_option().unwrap_or_else(|| {
                panic!("{block}/{pdk}: missing using_location on {union_diag:?}")
            });
            assert!(
                !u_decl.file.is_empty() && u_decl.line > 0,
                "{block}/{pdk}: invalid declaring_location {u_decl:?}"
            );
            assert!(
                !u_use.file.is_empty() && u_use.line > 0,
                "{block}/{pdk}: invalid using_location {u_use:?}"
            );
        }
    }
}

#[test]
fn external_wiring_integrates_mating_seams_continuations_and_private_subcells_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Direct horizontal mating seam (`meet`) connects internal net `mid` between X1.y
        //    and X2.a, while continued M1 straps/segments attach both X1 and X2 supply rails.
        for block in ["mating_parent_stick", "mating_parent_script"] {
            let (iface, _, rep) = load_published(block, pdk);
            for port in &iface.ports {
                assert!(
                    port.can_leave_open,
                    "{block}/{pdk}: port `{}` must derive can_leave_open=true",
                    port.name
                );
            }
            let mid_entry = rep
                .entries
                .iter()
                .find(|e| e.key == "external_wiring:internal:mid")
                .unwrap_or_else(|| panic!("{block}/{pdk}: missing external_wiring:internal:mid"));
            assert_eq!(
                mid_entry.status.as_known(),
                Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
                "{block}/{pdk}"
            );
            assert!(
                mid_entry
                    .component_paths
                    .iter()
                    .any(|p| p.nodes == vec!["site:X1.y@m3", "site:X2.a@m3"]),
                "{block}/{pdk}: expected direct mating seam path between X1.y and X2.a, got {:?}",
                mid_entry.component_paths
            );
            assert!(
                mid_entry.attachment_events.iter().any(|a| {
                    a.instance == "X1" && a.port == "y" && a.layer == "m3" && a.cut_count == 0
                }) && mid_entry.attachment_events.iter().any(|a| {
                    a.instance == "X2" && a.port == "a" && a.layer == "m3" && a.cut_count == 0
                }),
                "{block}/{pdk}: expected M3 seam attachment events on X1.y and X2.a, got {:?}",
                mid_entry.attachment_events
            );
            for supply in ["vdd", "vss"] {
                let sup_entry = rep
                    .entries
                    .iter()
                    .find(|e| e.key == format!("external_wiring:net:{supply}"))
                    .unwrap_or_else(|| panic!("{block}/{pdk}: missing net entry for {supply}"));
                assert_eq!(
                    sup_entry.status.as_known(),
                    Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT),
                    "{block}/{pdk}: {supply}"
                );
                assert!(
                    sup_entry.attachment_events.iter().any(|a| {
                        a.instance == "X1"
                            && a.port == supply
                            && a.layer == "m1"
                            && a.cut_count == 0
                    }) && sup_entry.attachment_events.iter().any(|a| {
                        a.instance == "X2"
                            && a.port == supply
                            && a.layer == "m1"
                            && a.cut_count == 0
                    }),
                    "{block}/{pdk}: expected M1 continuation attachments for {supply}, got {:?}",
                    sup_entry.attachment_events
                );
            }
        }

        // 2. Continued wires/rails (private subcell Stick, reversed/via-split Script, and
        //    90-degree-turned upright Stick columns) count as valid M1 external attachments.
        for block in [
            "cont_parent_stick",
            "cont_parent_script",
            "turned_cont_stick",
        ] {
            let (iface, _, rep) = load_published(block, pdk);
            for port in &iface.ports {
                assert!(
                    port.can_leave_open,
                    "{block}/{pdk}: port `{}` must derive can_leave_open=true",
                    port.name
                );
            }
            for supply in ["vdd", "vss"] {
                let sup_entry = rep
                    .entries
                    .iter()
                    .find(|e| e.key == format!("external_wiring:net:{supply}"))
                    .unwrap_or_else(|| panic!("{block}/{pdk}: missing net entry for {supply}"));
                assert_eq!(
                    sup_entry.status.as_known(),
                    Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT),
                    "{block}/{pdk}: {supply}"
                );
                assert!(
                    sup_entry.attachment_events.iter().any(|a| {
                        a.instance == "X1"
                            && a.port == supply
                            && a.layer == "m1"
                            && a.cut_count == 0
                    }) && sup_entry.attachment_events.iter().any(|a| {
                        a.instance == "X2"
                            && a.port == supply
                            && a.layer == "m1"
                            && a.cut_count == 0
                    }),
                    "{block}/{pdk}: expected M1 continuation attachments on X1 & X2 {supply}, got {:?}",
                    sup_entry.attachment_events
                );
            }
        }
        // Confirm separated-frame script bridge and 90-degree turned column traverse their
        // continued M1 parent wires directly between X1.vdd and X2.vdd.
        let (_, _, script_cont_rep) = load_published("cont_parent_script", pdk);
        let script_vdd = script_cont_rep
            .entries
            .iter()
            .find(|e| e.key == "external_wiring:net:vdd")
            .expect("cont_parent_script vdd");
        assert!(
            script_vdd
                .component_paths
                .iter()
                .any(|p| p.nodes == vec!["site:X1.vdd@m1", "wire:vdd_bridge:m1", "site:X2.vdd@m1"]),
            "cont_parent_script/{pdk}: expected path through wire:vdd_bridge:m1, got {:?}",
            script_vdd.component_paths
        );
        let (_, _, turned_rep) = load_published("turned_cont_stick", pdk);
        let turned_vdd = turned_rep
            .entries
            .iter()
            .find(|e| e.key == "external_wiring:net:vdd")
            .expect("turned_cont_stick vdd");
        assert!(
            turned_vdd.component_paths.iter().any(|p| {
                p.nodes.first().map(String::as_str) == Some("site:X1.vdd@m1")
                    && p.nodes.last().map(String::as_str) == Some("site:X2.vdd@m1")
                    && p.nodes.iter().any(|n| n.starts_with("wire:col_vdd/"))
            }),
            "turned_cont_stick/{pdk}: expected path through col_vdd continuation, got {:?}",
            turned_vdd.component_paths
        );

        // 3. Forwarded partial column across both child-block and private-subcell wrappers
        //    passes external wiring and derives `can_leave_open = true` on every port.
        for block in [
            "mating_partial_wrapper_stick",
            "mating_partial_subcell_stick",
        ] {
            let (iface, _, rep) = load_published(block, pdk);
            for port in &iface.ports {
                assert!(
                    port.can_leave_open,
                    "{block}/{pdk}: port `{}` must derive can_leave_open=true",
                    port.name
                );
                assert!(
                    rep.entries.iter().any(|e| {
                        e.key == format!("external_wiring:net:{}", port.name)
                            && e.status.as_known()
                                == Some(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                                )
                    }),
                    "{block}/{pdk}: expected COVERED_BY_REQUIREMENT on port `{}`",
                    port.name
                );
            }
        }
    }
}

#[test]
fn external_wiring_bridged_private_rail_cut_witness_and_nested_via_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Cross-layer M2-bridged private M1 site via landing passes cleanly
        //    on both PDKs and derives `can_leave_open = true` for `vdd`.
        let (bridged_iface, _, bridged_rep) = load_published("bridged_private_rail_script", pdk);
        assert!(
            bridged_rep.checked && bridged_rep.passed,
            "bridged_private_rail_script/{pdk}: bridged private-site via landing must pass: {:?}",
            bridged_rep.entries
        );
        let bridged_vdd_port = bridged_iface
            .ports
            .iter()
            .find(|p| p.name == "vdd")
            .expect("bridged vdd port");
        assert!(
            bridged_vdd_port.can_leave_open,
            "bridged_private_rail_script/{pdk}: vdd must derive can_leave_open=true"
        );
        assert!(
            bridged_rep.entries.iter().any(|e| {
                e.key == "external_wiring:net:vdd"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
            }),
            "bridged_private_rail_script/{pdk}: expected COVERED_BY_REQUIREMENT on vdd: {:?}",
            bridged_rep.entries
        );
        assert!(
            bridged_rep
                .entries
                .iter()
                .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
            "bridged_private_rail_script/{pdk}: unexpected via_landing violation: {:?}",
            bridged_rep.entries
        );

        // 2. Composite private-site via landing emits physically accurate cut
        //    witnesses and edges on both PDKs:
        //    - gf180mcuD (x = 0): two horizontal cuts split 1 on X1 and 1 on X2.
        //    - sky130A (x = 260): pad overhangs X1 while both cuts lie strictly
        //      on X2, so X1 has zero cut attachment events and its component
        //      path traverses `via_cut:v:via1 -> site:X2.vdd@m1 -> site:X1.vdd@m1`.
        let (_, _, cut_rep) = load_published("cut_witness_script", pdk);
        assert!(
            cut_rep.checked && cut_rep.passed,
            "cut_witness_script/{pdk}: composite private-site landing must pass: {:?}",
            cut_rep.entries
        );
        let cut_vdd = cut_rep
            .entries
            .iter()
            .find(|e| e.key == "external_wiring:net:vdd")
            .unwrap_or_else(|| panic!("cut_witness_script/{pdk}: missing external_wiring:net:vdd"));
        let x1_cuts: Vec<u32> = cut_vdd
            .attachment_events
            .iter()
            .filter(|a| a.instance == "X1" && a.port == "vdd" && a.cut_count > 0)
            .map(|a| a.cut_count)
            .collect();
        let x2_cuts: Vec<u32> = cut_vdd
            .attachment_events
            .iter()
            .filter(|a| a.instance == "X2" && a.port == "vdd" && a.cut_count > 0)
            .map(|a| a.cut_count)
            .collect();
        if pdk == "gf180mcuD" {
            assert_eq!(
                x1_cuts,
                vec![1],
                "cut_witness_script/gf180mcuD: expected exactly 1 physical cut on X1, got {:?}",
                cut_vdd.attachment_events
            );
            assert_eq!(
                x2_cuts,
                vec![1],
                "cut_witness_script/gf180mcuD: expected exactly 1 physical cut on X2, got {:?}",
                cut_vdd.attachment_events
            );
        } else {
            assert!(
                x1_cuts.is_empty(),
                "cut_witness_script/sky130A: X1 has zero overlapping cuts and must emit no cut \
                 event: {:?}",
                cut_vdd.attachment_events
            );
            assert_eq!(
                x2_cuts,
                vec![2],
                "cut_witness_script/sky130A: expected 2 physical cuts on X2, got {:?}",
                cut_vdd.attachment_events
            );
            let x1_path = cut_vdd
                .component_paths
                .iter()
                .find(|p| p.nodes.last().map(String::as_str) == Some("site:X1.vdd@m1"))
                .unwrap_or_else(|| {
                    panic!(
                        "cut_witness_script/sky130A: missing component path ending at X1.vdd: {:?}",
                        cut_vdd.component_paths
                    )
                });
            let len = x1_path.nodes.len();
            assert!(
                len >= 3
                    && x1_path.nodes[len - 3] == "via_cut:v:via1"
                    && x1_path.nodes[len - 2] == "site:X2.vdd@m1"
                    && x1_path.nodes[len - 1] == "site:X1.vdd@m1",
                "cut_witness_script/sky130A: path to X1 must traverse via_cut -> X2 -> X1, got {:?}",
                x1_path.nodes
            );
        }

        // 3. Nested private via (`outer/v` inside depth-2 `outer -> inner`)
        //    emits a non-duplicated `via_landing` entry key and points its
        //    `using_location` to the exact `land("v", ...)` line inside `outer`.
        let nested_rep: InterfaceReport = read_proto(&format!(
            "NESTED_PRIVATE_VIA_UNBRIDGED_SCRIPT_CHECKED_{}_FAILED_REPORT",
            pdk.to_uppercase()
        ));
        assert!(
            nested_rep.checked,
            "nested_private_via_unbridged_script/{pdk}"
        );
        assert!(
            !nested_rep.passed,
            "nested_private_via_unbridged_script/{pdk}: unbridged nested via must fail"
        );
        let via_entry = nested_rep
            .entries
            .iter()
            .find(|e| e.key == "external_wiring:via_landing:vdd:m1:outer/v")
            .unwrap_or_else(|| {
                panic!(
                    "nested_private_via_unbridged_script/{pdk}: missing non-duplicated key \
                     external_wiring:via_landing:vdd:m1:outer/v in {:?}",
                    nested_rep
                        .entries
                        .iter()
                        .map(|e| &e.key)
                        .collect::<Vec<_>>()
                )
            });
        assert_eq!(
            via_entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            "nested_private_via_unbridged_script/{pdk}"
        );
        let via_diag = via_entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "via_landing")
            .expect("via_landing diagnostic");
        let decl_loc = via_diag
            .declaring_location
            .as_option()
            .expect("declaring_location");
        let use_loc = via_diag.using_location.as_option().expect("using_location");
        assert!(
            decl_loc
                .file
                .ends_with("nested_private_via_unbridged_script.stk.star")
                && decl_loc.line == 12,
            "nested_private_via_unbridged_script/{pdk}: expected declaring_location at line 12, \
             got {decl_loc:?}"
        );
        assert!(
            use_loc
                .file
                .ends_with("nested_private_via_unbridged_script.stk.star")
                && use_loc.line == 34,
            "nested_private_via_unbridged_script/{pdk}: expected using_location at line 34 \
             (land(\"v\", ...)), got {use_loc:?}"
        );
    }
}

#[test]
fn external_wiring_private_union_terminal_locations_and_passing_choice_witnesses_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Unbridged private union MUST fail unconditionally with `export_union`
        //    even when the child uses `any_of` and the enclosing via lands wholly
        //    inside `X1.vdd:left` (`x = -1200`), so no via landing is deferred.
        let single_rep: InterfaceReport = read_proto(&format!(
            "PRIVATE_UNION_SINGLE_LANDING_SCRIPT_CHECKED_{}_FAILED_REPORT",
            pdk.to_uppercase()
        ));
        assert!(
            single_rep.checked && !single_rep.passed,
            "private_union_single_landing_script/{pdk}: unbridged private union must fail even \
             with single-site via landing"
        );
        assert!(
            single_rep
                .entries
                .iter()
                .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
            "private_union_single_landing_script/{pdk}: single-site via landing must not report \
             via_landing violation: {:?}",
            single_rep.entries
        );
        let ps_entry = single_rep
            .entries
            .iter()
            .find(|e| {
                e.key.starts_with("external_wiring:private_site:")
                    && e.port == "vdd"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            })
            .unwrap_or_else(|| {
                panic!(
                    "private_union_single_landing_script/{pdk}: missing private_site violation in \
                     {:?}",
                    single_rep.entries
                )
            });
        let ps_diag = ps_entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "export_union")
            .unwrap_or_else(|| {
                panic!(
                    "private_union_single_landing_script/{pdk}: expected export_union diagnostic, \
                     got {ps_entry:?}"
                )
            });
        assert!(
            ps_diag.message.contains("X1.vdd:left") && ps_diag.message.contains("X1.vdd:right"),
            "private_union_single_landing_script/{pdk}: export_union must name both child sites: \
             {}",
            ps_diag.message
        );
        let ps_decl = ps_diag
            .declaring_location
            .as_option()
            .expect("declaring_location");
        let ps_use = ps_diag.using_location.as_option().expect("using_location");
        assert!(
            ps_decl
                .file
                .ends_with("private_union_single_landing_script.stk.star")
                && ps_decl.line == 19,
            "private_union_single_landing_script/{pdk}: expected declaring_location at line 19 \
             (private port union), got {ps_decl:?}"
        );
        assert!(
            ps_use
                .file
                .ends_with("private_union_single_landing_script.stk.star")
                && ps_use.line == 12,
            "private_union_single_landing_script/{pdk}: expected using_location at line 12 \
             (X1 placement), got {ps_use:?}"
        );

        // 2. Device terminal `connect_coverage` diagnostics point `using_location`
        //    to the exact `pmos` and `nmos` row declarations on BOTH Procedural
        //    (private subcell-scoped) and Stick (top-level) layouts across both PDKs,
        //    including when the NMOS row is renamed to `"MP"` (colliding with
        //    schematic PMOS `"MP"`).
        for (block, file_suffix, decl_line, pmos_line, nmos_line) in [
            (
                "terminal_loc_script_checked",
                "terminal_loc_script.stk.star",
                116u32,
                15u32,
                16u32,
            ),
            (
                "terminal_loc_stick_checked",
                "terminal_loc_stick.stk",
                10u32,
                43u32,
                49u32,
            ),
            (
                "terminal_loc_collision_script_checked",
                "terminal_loc_collision_script.stk.star",
                116u32,
                15u32,
                16u32,
            ),
            (
                "terminal_loc_collision_stick_checked",
                "terminal_loc_collision_stick.stk",
                10u32,
                43u32,
                49u32,
            ),
        ] {
            let term_rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(
                term_rep.checked && !term_rep.passed,
                "{block}/{pdk}: unfed device gates on yl must fail"
            );
            for (endpoint, expected_use_line) in [("MP.g", pmos_line), ("MN.g", nmos_line)] {
                let entry = term_rep
                    .entries
                    .iter()
                    .find(|e| {
                        e.port == "yl"
                            && e.status.as_known()
                                == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                            && e.required_declaration.contains(endpoint)
                    })
                    .unwrap_or_else(|| {
                        panic!(
                            "{block}/{pdk}: missing violated coverage entry for `{endpoint}` in \
                             {:?}",
                            term_rep.entries
                        )
                    });
                let diag = entry
                    .diagnostics
                    .iter()
                    .find(|d| d.rule == "connect_coverage")
                    .expect("connect_coverage diagnostic");
                let decl = diag
                    .declaring_location
                    .as_option()
                    .expect("declaring_location");
                let use_loc = diag.using_location.as_option().expect("using_location");
                assert!(
                    decl.file.ends_with(file_suffix) && decl.line == decl_line,
                    "{block}/{pdk}/{endpoint}: expected declaring_location at {file_suffix}:\
                     {decl_line}, got {decl:?}"
                );
                assert!(
                    use_loc.file.ends_with(file_suffix) && use_loc.line == expected_use_line,
                    "{block}/{pdk}/{endpoint}: expected using_location at {file_suffix}:\
                     {expected_use_line}, got {use_loc:?}"
                );
            }
        }

        // 3. Passing exported net with two distinct `any_of` choices per child
        //    (`any_of(["left", "bus"])` and `any_of(["left", "right"])`) publishes
        //    cleanly on both PDKs and preserves BOTH `external_wiring:net:vdd` AND
        //    all 4 distinct per-choice witness entries with `required_declaration`.
        let (_, _, pass_rep) = load_published("cmp_dual_any_pass_script", pdk);
        assert!(
            pass_rep.checked && pass_rep.passed,
            "cmp_dual_any_pass_script/{pdk}: must pass and publish cleanly: {:?}",
            pass_rep.entries
        );
        assert!(
            pass_rep.entries.iter().any(|e| {
                e.key == "external_wiring:net:vdd"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
            }),
            "cmp_dual_any_pass_script/{pdk}: missing summary external_wiring:net:vdd entry"
        );
        let cov_vdd: Vec<_> = pass_rep
            .entries
            .iter()
            .filter(|e| {
                e.port == "vdd"
                    && e.key.starts_with("external_wiring:coverage:vdd:")
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
            })
            .collect();
        assert_eq!(
            cov_vdd.len(),
            4,
            "cmp_dual_any_pass_script/{pdk}: expected all 4 per-choice vdd coverage witnesses on \
             passing net, got {cov_vdd:?}"
        );
        for (inst, decl) in [
            ("XL", "XL.vdd requires any_of [\"left\", \"bus\"]"),
            ("XL", "XL.vdd requires any_of [\"left\", \"right\"]"),
            ("XR", "XR.vdd requires any_of [\"left\", \"bus\"]"),
            ("XR", "XR.vdd requires any_of [\"left\", \"right\"]"),
        ] {
            let entry = cov_vdd
                .iter()
                .find(|e| e.occurrence_path == inst && e.required_declaration == decl)
                .unwrap_or_else(|| {
                    panic!(
                        "cmp_dual_any_pass_script/{pdk}: missing per-choice witness for \
                         ({inst}, {decl:?}) in {cov_vdd:?}"
                    )
                });
            assert!(
                !entry.component_paths.is_empty(),
                "cmp_dual_any_pass_script/{pdk}: ({inst}, {decl:?}) missing component_paths"
            );
            assert!(
                !entry.covering_requirements.is_empty(),
                "cmp_dual_any_pass_script/{pdk}: ({inst}, {decl:?}) missing covering_requirements"
            );
        }

        // 4. Internal (non-exported) net `yl` with two distinct child `any_of`
        //    choices:
        //    (a) Passing (`["left", "bus"]` and `["left", "right"]`): publishes
        //        cleanly on both PDKs and preserves both independent child
        //        `SATISFIED_LOCALLY` witness entries alongside
        //        `external_wiring:internal:yl`.
        let (int_pass_iface, _, int_pass_rep) = load_published("internal_choice_pass_script", pdk);
        assert!(
            int_pass_iface.ports.iter().all(|p| p.name != "yl"),
            "internal_choice_pass_script/{pdk}: yl must be internal (not exported)"
        );
        assert!(
            int_pass_rep.checked && int_pass_rep.passed,
            "internal_choice_pass_script/{pdk}: must pass and publish cleanly: {:?}",
            int_pass_rep.entries
        );
        assert!(
            int_pass_rep.entries.iter().any(|e| {
                e.key == "external_wiring:internal:yl"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
            }),
            "internal_choice_pass_script/{pdk}: missing external_wiring:internal:yl summary"
        );
        let int_pass_choices: Vec<_> = int_pass_rep
            .entries
            .iter()
            .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
            .collect();
        for decl in [
            "XL.y requires any_of [\"left\", \"bus\"]",
            "XL.y requires any_of [\"left\", \"right\"]",
        ] {
            let entry = int_pass_choices
                .iter()
                .find(|e| e.occurrence_path == "XL" && e.required_declaration == decl)
                .unwrap_or_else(|| {
                    panic!(
                        "internal_choice_pass_script/{pdk}: missing per-choice internal witness \
                         for {decl:?} in {int_pass_choices:?}"
                    )
                });
            assert_eq!(
                entry.status.as_known(),
                Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
                "internal_choice_pass_script/{pdk}: {decl:?}"
            );
            assert_eq!(entry.port, "yl");
            assert!(
                entry.covering_requirements.is_empty(),
                "internal_choice_pass_script/{pdk}: local witness must have empty covering_requirements"
            );
            assert!(
                !entry.component_paths.is_empty(),
                "internal_choice_pass_script/{pdk}: {decl:?} missing component_paths"
            );
            assert!(
                !entry.attachment_events.is_empty(),
                "internal_choice_pass_script/{pdk}: {decl:?} missing attachment_events"
            );
        }

        //    (b) Failing (`["left", "bus"]` and `["right", "bus"]`): `left`,
        //        `MP.g`, and `MN.g` share the main component while `right` and
        //        `bus` are disconnected -> counterexample must report only
        //        `["XL.y:bus", "XL.y:right"]` (never `XL.y:left`, `MN.g`,
        //        `MP.g`, and never duplicating `XL.y:bus`), and per-choice
        //        entries must record independent `SATISFIED_LOCALLY` vs
        //        `VIOLATED` results.
        let int_fail_rep: InterfaceReport = read_proto(&format!(
            "INTERNAL_CHOICE_FAIL_SCRIPT_CHECKED_{}_FAILED_REPORT",
            pdk.to_uppercase()
        ));
        assert!(
            int_fail_rep.checked && !int_fail_rep.passed,
            "internal_choice_fail_script/{pdk}: unfed internal any_of([right, bus]) must fail"
        );
        let int_fail_summary = int_fail_rep
            .entries
            .iter()
            .find(|e| e.key == "external_wiring:internal:yl")
            .unwrap_or_else(|| {
                panic!(
                    "internal_choice_fail_script/{pdk}: missing external_wiring:internal:yl in \
                     {:?}",
                    int_fail_rep.entries
                )
            });
        assert_eq!(
            int_fail_summary.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            "internal_choice_fail_script/{pdk}"
        );
        let int_fail_ce = int_fail_summary
            .counterexample
            .as_option()
            .expect("internal failure counterexample");
        assert_eq!(
            int_fail_ce.unfed_branches,
            vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
            "internal_choice_fail_script/{pdk}: unfed_branches must exclude connected group \
             (XL.y:left, MN.g, MP.g) and never duplicate XL.y:bus"
        );
        assert!(
            int_fail_ce.connected_sites.iter().any(|s| s == "XL.y:left")
                && int_fail_ce
                    .connected_sites
                    .iter()
                    .any(|s| s.contains("MP.g"))
                && int_fail_ce
                    .connected_sites
                    .iter()
                    .any(|s| s.contains("MN.g")),
            "internal_choice_fail_script/{pdk}: connected_sites must include XL.y:left, MP.g, MN.g: \
             {:?}",
            int_fail_ce.connected_sites
        );

        let int_fail_choices: Vec<_> = int_fail_rep
            .entries
            .iter()
            .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
            .collect();
        let sat_left_bus = int_fail_choices
            .iter()
            .find(|e| {
                e.occurrence_path == "XL"
                    && e.required_declaration == "XL.y requires any_of [\"left\", \"bus\"]"
            })
            .unwrap_or_else(|| {
                panic!(
                    "internal_choice_fail_script/{pdk}: missing SATISFIED_LOCALLY entry for \
                     any_of([left, bus]) in {int_fail_choices:?}"
                )
            });
        assert_eq!(
            sat_left_bus.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
            "internal_choice_fail_script/{pdk}"
        );
        assert!(
            !sat_left_bus.component_paths.is_empty(),
            "internal_choice_fail_script/{pdk}: satisfied choice must carry component_paths"
        );

        let bad_right_bus = int_fail_choices
            .iter()
            .find(|e| {
                e.occurrence_path == "XL"
                    && e.required_declaration == "XL.y requires any_of [\"right\", \"bus\"]"
            })
            .unwrap_or_else(|| {
                panic!(
                    "internal_choice_fail_script/{pdk}: missing VIOLATED entry for \
                     any_of([right, bus]) in {int_fail_choices:?}"
                )
            });
        assert_eq!(
            bad_right_bus.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            "internal_choice_fail_script/{pdk}"
        );
        assert_eq!(
            bad_right_bus
                .counterexample
                .as_option()
                .expect("choice ce")
                .unfed_branches,
            vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
            "internal_choice_fail_script/{pdk}"
        );
        for ep in ["MP.g", "MN.g"] {
            let term = int_fail_choices
                .iter()
                .find(|e| e.required_declaration.contains(ep))
                .unwrap_or_else(|| {
                    panic!(
                        "internal_choice_fail_script/{pdk}: missing terminal entry for {ep} in \
                         {int_fail_choices:?}"
                    )
                });
            assert_eq!(
                term.status.as_known(),
                Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
                "internal_choice_fail_script/{pdk}: {ep} must be SATISFIED_LOCALLY"
            );
        }
    }
}

#[test]
fn private_forward_incidental_clip_and_explicit_row_named_rows_regressions_on_both_pdks() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use cell_tree::Tree;
    use circuit_rust_proto::ledare::Package;
    use external_wiring::{ExternalWiringInput, PlacedChildInput, check_external_wiring};
    use pdk_rust_proto::ledare::Pdk;
    use physical_interface_rust_proto::ledare::{ContributionKind, PrivateSite, RunContribution};

    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Unchanged private forward of `buf_adj_any_script` where an outer M1
        //    wire feeds `left` and incidentally clips `right` by exactly 50x100 nm:
        //    must pass on both PDKs without false `export_union`, while a genuine
        //    disconnected private union on the same dual-PDK bindings (as well as
        //    end-to-end `private_union_single_landing_script`) still fails with
        //    `export_union`.
        let (clip_iface, _, clip_rep) = load_published("private_forward_clip_script", pdk);
        assert!(
            clip_rep.checked && clip_rep.passed,
            "private_forward_clip_script/{pdk}: must pass and publish cleanly: {:?}",
            clip_rep.entries
        );
        let (buf_iface, _, _) = load_published("buf_adj_any_script", pdk);
        let clip_db: DrawingBindings = read_proto(&format!(
            "PRIVATE_FORWARD_CLIP_SCRIPT_{}_BINDINGS",
            pdk.to_uppercase()
        ));
        let pdk_proto: Pdk = read_proto(&format!("{}_DESCRIPTOR", pdk.to_uppercase()));
        let pkg: Package = read_proto(&format!(
            "PRIVATE_FORWARD_CLIP_SCRIPT_{}_CIRCUIT",
            pdk.to_uppercase()
        ));
        let top_module = pkg
            .modules
            .iter()
            .find(|m| m.name == pkg.top)
            .unwrap_or_else(|| panic!("private_forward_clip_script/{pdk}: missing top module"));
        let tree = Tree::read(read_bytes(&format!(
            "PRIVATE_FORWARD_CLIP_SCRIPT_{}_CELLS",
            pdk.to_uppercase()
        )))
        .expect("read cells tree");
        let prints = physical_interface::tree_fingerprints(&tree).expect("tree fingerprints");
        let placed_scan = physical_interface::placed_child_instances(&tree, &prints);
        let x1_placed = placed_scan
            .instances
            .get("X1")
            .unwrap_or_else(|| panic!("private_forward_clip_script/{pdk}: missing placed X1"));
        let placed_children = [PlacedChildInput {
            instance: "X1",
            transform: x1_placed.transform,
            interface: &buf_iface,
        }];

        let left_ps = clip_db
            .private_sites
            .iter()
            .find(|ps| ps.port == "vdd" && ps.site_key == "left" && ps.layer == "m1")
            .unwrap_or_else(|| {
                panic!(
                    "private_forward_clip_script/{pdk}: missing forwarded m1 left private site \
                     in {:?}",
                    clip_db.private_sites
                )
            });
        let right_ps = clip_db
            .private_sites
            .iter()
            .find(|ps| ps.port == "vdd" && ps.site_key == "right" && ps.layer == "m1")
            .unwrap_or_else(|| {
                panic!(
                    "private_forward_clip_script/{pdk}: missing forwarded m1 right private site \
                     in {:?}",
                    clip_db.private_sites
                )
            });
        let left_reg = physical_interface::Region::from_proto_normalized(
            left_ps.region.as_option().expect("left region"),
        )
        .expect("normalized left region");
        let right_reg = physical_interface::Region::from_proto_normalized(
            right_ps.region.as_option().expect("right region"),
        )
        .expect("normalized right region");
        let left_bounds = left_reg.bounds().expect("left bounds");
        let right_bounds = right_reg.bounds().expect("right bounds");
        let feed_rect = clip_db
            .run_contributions
            .iter()
            .find(|rc| {
                rc.net == "vdd"
                    && rc.layer == "m1"
                    && rc.kind.as_known() == Some(ContributionKind::CONTRIBUTION_WIRE)
            })
            .and_then(|rc| rc.rect.as_option())
            .unwrap_or_else(|| {
                panic!(
                    "private_forward_clip_script/{pdk}: missing M1 feed wire contribution in {:?}",
                    clip_db.run_contributions
                )
            });

        // Build an outer M1 parent wire joined to `feed` across `left` that
        // incidentally clips `right` by exactly 50x100 nm (< m1 min_width_nm
        // on both gf180mcuD and sky130A).
        let clip_rect = cell_rust_proto::ledare::Rect {
            x0: feed_rect.x0,
            y0: right_bounds.y1 - 100,
            x1: right_bounds.x0 + 50,
            y1: right_bounds.y1 + 200,
            ..Default::default()
        };
        let ox = clip_rect.x1.min(right_bounds.x1) - clip_rect.x0.max(right_bounds.x0);
        let oy = clip_rect.y1.min(right_bounds.y1) - clip_rect.y0.max(right_bounds.y0);
        assert_eq!(
            (ox, oy),
            (50, 100),
            "private_forward_clip_script/{pdk}: expected exact 50x100 nm clip on right site"
        );
        let mut db_with_clip = clip_db.clone();
        db_with_clip.run_contributions.push(RunContribution {
            contribution_id: "clip_arm".to_string(),
            run_id: "clip_arm".to_string(),
            net: "vdd".to_string(),
            layer: "m1".to_string(),
            rect: MessageField::some(clip_rect),
            kind: EnumValue::Known(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        });
        let open_pins = BTreeSet::new();
        let clip_res = check_external_wiring(&ExternalWiringInput {
            candidate: &clip_iface,
            tree: &tree,
            pdk: &pdk_proto,
            drawing_bindings: &db_with_clip,
            top_module,
            open_pins: &open_pins,
            placed_children: &placed_children,
        });
        assert!(
            clip_res.passed,
            "private_forward_clip_script/{pdk}: incidental 50x100 nm M1 clip on right must not \
             falsely fail export_union: {:?}",
            clip_res.entries
        );
        assert_eq!(
            clip_res.derived_can_leave_open.get("vdd").copied(),
            Some(true),
            "private_forward_clip_script/{pdk}: single-child any_of([left, right]) fed at left \
             derives can_leave_open=true"
        );
        assert!(
            clip_res.entries.iter().any(|e| {
                e.port == "vdd"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
            }),
            "private_forward_clip_script/{pdk}: expected COVERED_BY_REQUIREMENT witness on vdd: \
             {:?}",
            clip_res.entries
        );

        // On the same dual-PDK bindings and clipping wire, a genuine unbridged
        // private union spanning `left ∪ right` must still be rejected with
        // `export_union`.
        let mut db_unbridged_union = db_with_clip;
        db_unbridged_union
            .private_sites
            .retain(|ps| !(ps.port == "vdd" && ps.layer == "m1"));
        let union_reg = physical_interface::Region::from_rects([geometry::Rect::new(
            left_bounds.x0.min(right_bounds.x0),
            left_bounds.y0.min(right_bounds.y0),
            left_bounds.x1.max(right_bounds.x1),
            left_bounds.y1.max(right_bounds.y1),
        )])
        .expect("union region");
        db_unbridged_union.private_sites.push(PrivateSite {
            scope: left_ps.scope.clone(),
            port: "vdd".to_string(),
            site_key: "merged".to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(union_reg.to_proto()),
            ..Default::default()
        });
        let union_res = check_external_wiring(&ExternalWiringInput {
            candidate: &clip_iface,
            tree: &tree,
            pdk: &pdk_proto,
            drawing_bindings: &db_unbridged_union,
            top_module,
            open_pins: &open_pins,
            placed_children: &placed_children,
        });
        assert!(
            !union_res.passed,
            "private_forward_clip_script/{pdk}: genuine unbridged private union must still fail"
        );
        assert!(
            union_res.entries.iter().any(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.diagnostics.iter().any(|d| d.rule == "export_union")
            }),
            "private_forward_clip_script/{pdk}: unbridged private union must report export_union: \
             {:?}",
            union_res.entries
        );

        // 2. Authored layouts with a user row literally named `"rows"` sharing
        //    `MN` with an earlier row `"nmos_top"` (both nested private-subcell
        //    script and single-level Stick) must resolve the `"rows"` terminal's
        //    `using_location` to the `"rows"` declaration line, not `"nmos_top"`.
        for (block, file_suffix, decl_line, pmos_line, top_line, rows_line) in [
            (
                "terminal_loc_rows_script_checked",
                "terminal_loc_rows_script.stk.star",
                132u32,
                15u32,
                16u32,
                18u32,
            ),
            (
                "terminal_loc_rows_stick_checked",
                "terminal_loc_rows_stick.stk",
                10u32,
                43u32,
                49u32,
                61u32,
            ),
        ] {
            let rep: InterfaceReport = read_proto(&format!(
                "{}_{}_FAILED_REPORT",
                block.to_uppercase(),
                pdk.to_uppercase()
            ));
            assert!(
                rep.checked && !rep.passed,
                "{block}/{pdk}: unfed device gates on yl must fail"
            );
            let mp_entry = rep
                .entries
                .iter()
                .find(|e| {
                    e.port == "yl"
                        && e.status.as_known()
                            == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                        && e.required_declaration.contains("MP.g")
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{block}/{pdk}: missing violated entry for MP.g in {:?}",
                        rep.entries
                    )
                });
            let mp_diag = mp_entry
                .diagnostics
                .iter()
                .find(|d| d.rule == "connect_coverage")
                .expect("MP.g connect_coverage diagnostic");
            assert_eq!(
                mp_diag.using_location.as_option().map(|l| l.line),
                Some(pmos_line),
                "{block}/{pdk}: MP.g using_location must point to pmos row line {pmos_line}"
            );

            let mn_use_lines: Vec<u32> = rep
                .entries
                .iter()
                .filter(|e| {
                    e.port == "yl"
                        && e.status.as_known()
                            == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                        && e.required_declaration.contains("MN.g")
                })
                .map(|e| {
                    let diag = e
                        .diagnostics
                        .iter()
                        .find(|d| d.rule == "connect_coverage")
                        .expect("MN.g connect_coverage diagnostic");
                    let decl = diag
                        .declaring_location
                        .as_option()
                        .expect("declaring_location");
                    assert!(
                        decl.file.ends_with(file_suffix) && decl.line == decl_line,
                        "{block}/{pdk}: expected declaring_location at {file_suffix}:{decl_line}, \
                         got {decl:?}"
                    );
                    let use_loc = diag.using_location.as_option().expect("using_location");
                    assert!(
                        use_loc.file.ends_with(file_suffix),
                        "{block}/{pdk}: unexpected using_location file {use_loc:?}"
                    );
                    use_loc.line
                })
                .collect();
            assert!(
                mn_use_lines.contains(&top_line) && mn_use_lines.contains(&rows_line),
                "{block}/{pdk}: expected MN.g diagnostics pointing to both nmos_top ({top_line}) \
                 and explicit row named `rows` ({rows_line}), got {mn_use_lines:?}"
            );
        }
    }
}

#[test]
fn private_union_incidental_clip_regressions_on_both_pdks() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use cell_tree::Tree;
    use circuit_rust_proto::ledare::Package;
    use external_wiring::{ExternalWiringInput, PlacedChildInput, check_external_wiring};
    use pdk_rust_proto::ledare::Pdk;
    use physical_interface_rust_proto::ledare::{ContributionKind, RunContribution};

    for (pdk, clip_w, clip_h) in [("gf180mcuD", 190i64, 130i64), ("sky130A", 100i64, 100i64)] {
        // 1. Authored `private_union_clip_script` places `X1` (`buf_adj_any_script`),
        //    joins M1 wire `b` to `X1.vdd:left`, and exports `union(left, run(b))`
        //    from private subcell `inner`: must publish cleanly on both PDKs.
        let (union_iface, _, union_rep) = load_published("private_union_clip_script", pdk);
        assert!(
            union_rep.checked && union_rep.passed,
            "private_union_clip_script/{pdk}: must pass and publish cleanly: {:?}",
            union_rep.entries
        );
        let (buf_iface, _, _) = load_published("buf_adj_any_script", pdk);
        let union_db: DrawingBindings = read_proto(&format!(
            "PRIVATE_UNION_CLIP_SCRIPT_{}_BINDINGS",
            pdk.to_uppercase()
        ));
        let pdk_proto: Pdk = read_proto(&format!("{}_DESCRIPTOR", pdk.to_uppercase()));
        let pkg: Package = read_proto(&format!(
            "PRIVATE_UNION_CLIP_SCRIPT_{}_CIRCUIT",
            pdk.to_uppercase()
        ));
        let top_module = pkg
            .modules
            .iter()
            .find(|m| m.name == pkg.top)
            .unwrap_or_else(|| panic!("private_union_clip_script/{pdk}: missing top module"));
        let tree = Tree::read(read_bytes(&format!(
            "PRIVATE_UNION_CLIP_SCRIPT_{}_CELLS",
            pdk.to_uppercase()
        )))
        .expect("read cells tree");
        let prints = physical_interface::tree_fingerprints(&tree).expect("tree fingerprints");
        let placed_scan = physical_interface::placed_child_instances(&tree, &prints);
        let x1_placed = placed_scan
            .instances
            .get("X1")
            .unwrap_or_else(|| panic!("private_union_clip_script/{pdk}: missing placed X1"));
        let placed_children = [PlacedChildInput {
            instance: "X1",
            transform: x1_placed.transform,
            interface: &buf_iface,
        }];

        let x1_vdd = buf_iface
            .ports
            .iter()
            .find(|p| p.name == "vdd")
            .expect("buf_adj_any_script vdd port");
        let placed_site_bounds = |key: &str| {
            let site = x1_vdd
                .sites
                .iter()
                .find(|s| s.key == key)
                .unwrap_or_else(|| panic!("missing X1.vdd:{key}"));
            let local = physical_interface::Region::from_proto_normalized(
                site.region.as_option().expect("site region"),
            )
            .expect("normalized site region");
            local
                .transform(&x1_placed.transform)
                .expect("transformed site region")
                .bounds()
                .expect("site bounds")
        };
        let left_bounds = placed_site_bounds("left");
        let right_bounds = placed_site_bounds("right");

        let inner_ps = union_db
            .private_sites
            .iter()
            .find(|ps| ps.scope == "inner" && ps.port == "vdd" && ps.layer == "m1")
            .unwrap_or_else(|| {
                panic!(
                    "private_union_clip_script/{pdk}: missing inner.vdd M1 PrivateSite in {:?}",
                    union_db.private_sites
                )
            });
        let inner_ps_reg = physical_interface::Region::from_proto_normalized(
            inner_ps.region.as_option().expect("inner.vdd region"),
        )
        .expect("normalized inner.vdd region");
        assert!(
            !inner_ps_reg.is_rectangle(),
            "private_union_clip_script/{pdk}: inner.vdd union(left, run(b)) must be nonrectangular"
        );

        let b_rect = union_db
            .run_contributions
            .iter()
            .find(|rc| {
                rc.net == "vdd"
                    && rc.layer == "m1"
                    && rc.kind.as_known() == Some(ContributionKind::CONTRIBUTION_WIRE)
            })
            .and_then(|rc| rc.rect.as_option())
            .unwrap_or_else(|| {
                panic!(
                    "private_union_clip_script/{pdk}: missing inner/b M1 wire contribution in {:?}",
                    union_db.run_contributions
                )
            });

        // 2. Extend `inner/b` with an M1 arm joined across `X1.vdd:left` that
        //    incidentally clips unselected `X1.vdd:right` by exact sub-min-width
        //    dimensions (190x130 nm on gf180mcuD, 100x100 nm on sky130A), and
        //    include that arm in `inner.vdd`'s `PrivateSite` (`union(left, run(b))`)
        //    and forwarded public `vdd` site: MUST PASS cleanly on both PDKs!
        let clip_rect = cell_rust_proto::ledare::Rect {
            x0: b_rect.x0,
            y0: right_bounds.y1 - clip_h,
            x1: right_bounds.x0 + clip_w,
            y1: right_bounds.y1 + 200,
            ..Default::default()
        };
        let ox = clip_rect.x1.min(right_bounds.x1) - clip_rect.x0.max(right_bounds.x0);
        let oy = clip_rect.y1.min(right_bounds.y1) - clip_rect.y0.max(right_bounds.y0);
        assert_eq!(
            (ox, oy),
            (clip_w, clip_h),
            "private_union_clip_script/{pdk}: expected exact {clip_w}x{clip_h} nm clip on right"
        );
        let clip_geom = geometry::Rect::new(clip_rect.x0, clip_rect.y0, clip_rect.x1, clip_rect.y1);
        let mut union_rects = inner_ps_reg.rects();
        union_rects.push(clip_geom);
        let extended_union_reg =
            physical_interface::Region::from_rects(union_rects).expect("extended union region");

        let mut db_clip_union = union_db.clone();
        db_clip_union.run_contributions.push(RunContribution {
            contribution_id: "inner/clip_arm".to_string(),
            run_id: "inner/b".to_string(),
            scope: "inner".to_string(),
            net: "vdd".to_string(),
            layer: "m1".to_string(),
            rect: MessageField::some(clip_rect),
            kind: EnumValue::Known(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        });
        for ps in &mut db_clip_union.private_sites {
            if ps.scope == "inner" && ps.port == "vdd" && ps.layer == "m1" {
                ps.region = MessageField::some(extended_union_reg.to_proto());
            }
        }
        let mut iface_clip_union = union_iface.clone();
        for port in &mut iface_clip_union.ports {
            if port.name == "vdd" {
                for site in &mut port.sites {
                    if site.layer == "m1" {
                        site.region = MessageField::some(extended_union_reg.to_proto());
                    }
                }
            }
        }

        let open_pins = BTreeSet::new();
        let res_pass = check_external_wiring(&ExternalWiringInput {
            candidate: &iface_clip_union,
            tree: &tree,
            pdk: &pdk_proto,
            drawing_bindings: &db_clip_union,
            top_module,
            open_pins: &open_pins,
            placed_children: &placed_children,
        });
        assert!(
            res_pass.passed,
            "private_union_clip_script/{pdk}: private union(left, run(b)) clipping right by \
             {clip_w}x{clip_h} nm must pass publication/external wiring: {:?}",
            res_pass.entries
        );
        assert_eq!(
            res_pass.derived_can_leave_open.get("vdd").copied(),
            Some(true),
            "private_union_clip_script/{pdk}: fed left choice must derive can_leave_open=true"
        );
        assert!(
            res_pass.entries.iter().any(|e| {
                e.port == "vdd"
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
            }),
            "private_union_clip_script/{pdk}: expected COVERED_BY_REQUIREMENT witness on vdd: {:?}",
            res_pass.entries
        );

        // 3. Adding an empty uncovered gap to `inner.vdd` on the same clipping
        //    wire MUST fail with `export_gap` (not falsely blaming clipped `right`
        //    for `export_union`).
        let mut db_clip_gap = db_clip_union.clone();
        let mut gap_rects = extended_union_reg.rects();
        gap_rects.push(geometry::Rect::new(
            left_bounds.x0 - 200,
            left_bounds.y0,
            left_bounds.x0,
            left_bounds.y1,
        ));
        let gap_reg = physical_interface::Region::from_rects(gap_rects).expect("gap region");
        for ps in &mut db_clip_gap.private_sites {
            if ps.scope == "inner" && ps.port == "vdd" && ps.layer == "m1" {
                ps.region = MessageField::some(gap_reg.to_proto());
            }
        }
        let res_gap = check_external_wiring(&ExternalWiringInput {
            candidate: &iface_clip_union,
            tree: &tree,
            pdk: &pdk_proto,
            drawing_bindings: &db_clip_gap,
            top_module,
            open_pins: &open_pins,
            placed_children: &placed_children,
        });
        assert!(!res_gap.passed);
        assert!(
            res_gap.entries.iter().any(|e| {
                e.key.starts_with("external_wiring:private_site:inner:vdd:")
                    && e.diagnostics.iter().any(|d| d.rule == "export_gap")
            }),
            "private_union_clip_script/{pdk}: uncovered gap with incidental clip must report \
             export_gap: {:?}",
            res_gap.entries
        );

        // 4. On the same dual-PDK bindings and clipping wire, a genuine
        //    unbridged private union spanning `left ∪ right ∪ b ∪ clip_arm`
        //    MUST STILL FAIL with `export_union` naming both `X1.vdd:left` and
        //    `X1.vdd:right`.
        let mut db_unbridged = db_clip_union;
        let mut unbridged_rects = extended_union_reg.rects();
        unbridged_rects.push(right_bounds);
        let unbridged_reg =
            physical_interface::Region::from_rects(unbridged_rects).expect("unbridged region");
        for ps in &mut db_unbridged.private_sites {
            if ps.scope == "inner" && ps.port == "vdd" && ps.layer == "m1" {
                ps.region = MessageField::some(unbridged_reg.to_proto());
            }
        }
        let res_unbridged = check_external_wiring(&ExternalWiringInput {
            candidate: &iface_clip_union,
            tree: &tree,
            pdk: &pdk_proto,
            drawing_bindings: &db_unbridged,
            top_module,
            open_pins: &open_pins,
            placed_children: &placed_children,
        });
        assert!(
            !res_unbridged.passed,
            "private_union_clip_script/{pdk}: genuine unbridged private union must still fail"
        );
        assert!(
            res_unbridged.entries.iter().any(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.diagnostics.iter().any(|d| {
                        d.rule == "export_union"
                            && d.message.contains("X1.vdd:left")
                            && d.message.contains("X1.vdd:right")
                    })
            }),
            "private_union_clip_script/{pdk}: unbridged private union must report export_union \
             naming both X1.vdd:left and X1.vdd:right: {:?}",
            res_unbridged.entries
        );
    }
}

fn load_top_geometry(block: &str, pdk: &str) -> cell_rust_proto::ledare::Geometry {
    let lib: Library = read_proto(&format!(
        "{}_{}_CELLS",
        block.to_uppercase(),
        pdk.to_uppercase()
    ));
    lib.cells
        .iter()
        .find_map(|c| match (&c.body, c.name == lib.top) {
            (Some(cell::Body::Geometry(g)), true) => Some((**g).clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{block}/{pdk}: missing top cell geometry"))
}

fn site_region_of(iface: &PhysicalInterface, port_name: &str) -> physical_interface::Region {
    let port = iface
        .ports
        .iter()
        .find(|p| p.name == port_name)
        .unwrap_or_else(|| panic!("missing port {port_name}"));
    assert_eq!(port.sites.len(), 1, "expected single site for {port_name}");
    physical_interface::Region::from_proto_normalized(
        port.sites[0].region.as_option().expect("site region"),
    )
    .expect("valid canonical site region")
}

fn placed_region(
    top: &cell_rust_proto::ledare::Geometry,
    instance: &str,
    child_region: &physical_interface::Region,
) -> physical_interface::Region {
    let p = top
        .placements
        .iter()
        .find(|p| p.name == instance)
        .unwrap_or_else(|| panic!("missing placement {instance}"));
    let t = geometry::Transform {
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    };
    child_region
        .transform(&t)
        .unwrap_or_else(|e| panic!("transform {instance}: {e}"))
}

fn proto_to_rect(r: &cell_rust_proto::ledare::Rect) -> geometry::Rect {
    geometry::Rect::new(r.x0, r.y0, r.x1, r.y1)
}

#[test]
fn nonrectangular_stick_and_procedural_parents_route_strictly_inside_exact_sites_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (child_iface, _, _) = load_published("nonrect_child", pdk);
        let child_a = site_region_of(&child_iface, "a");
        let child_y = site_region_of(&child_iface, "y");
        assert!(
            !child_a.is_rectangle(),
            "{pdk}: child `a` must be nonrectangular (inverted-U)"
        );
        assert!(
            !child_y.is_rectangle(),
            "{pdk}: child `y` must be nonrectangular (L-shape)"
        );
        assert_eq!(
            child_a.maximal_rectangles().len(),
            3,
            "{pdk}: inverted-U `a` must have 3 maximal rectangles"
        );
        assert_eq!(
            child_y.maximal_rectangles().len(),
            2,
            "{pdk}: L-shape `y` must have 2 maximal rectangles"
        );

        for parent in ["nonrect_parent_stick", "nonrect_parent_script"] {
            let (parent_iface, _, _) = load_published(parent, pdk);
            // Re-exported nonrectangular sites remain nonrectangular.
            assert!(
                !site_region_of(&parent_iface, "a").is_rectangle(),
                "{parent}/{pdk}: passed-through `a` must remain nonrectangular"
            );
            assert!(
                !site_region_of(&parent_iface, "y").is_rectangle(),
                "{parent}/{pdk}: passed-through `y` must remain nonrectangular"
            );

            let top = load_top_geometry(parent, pdk);
            let x1_y = placed_region(&top, "X1", &child_y);
            let x2_a = placed_region(&top, "X2", &child_a);
            let x1_y_bounds = x1_y.bounds().expect("x1.y bounds");
            let x2_a_bounds = x2_a.bounds().expect("x2.a bounds");

            let mut cuts_on_x1_y = 0usize;
            let mut cuts_on_x2_a = 0usize;
            for shape in &top.shapes {
                if shape.net != "mid" {
                    continue;
                }
                let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
                if shape.layer == "via3" {
                    if r.overlaps(&x1_y_bounds) {
                        assert!(
                            x1_y.contains_rect(&r),
                            "{parent}/{pdk}: via3 cut {r:?} on X1.y landed outside exact L-shape"
                        );
                        cuts_on_x1_y += 1;
                    }
                    if r.overlaps(&x2_a_bounds) {
                        assert!(
                            x2_a.contains_rect(&r),
                            "{parent}/{pdk}: via3 cut {r:?} on X2.a landed outside exact inverted-U"
                        );
                        cuts_on_x2_a += 1;
                    }
                }
                if shape.layer == "m3" {
                    if r.overlaps(&x1_y_bounds) {
                        assert!(
                            x1_y.contains_rect(&r),
                            "{parent}/{pdk}: parent m3 shape (relaxed_strip={}) {r:?} on X1.y overhung L-shape",
                            shape.relaxed_strip
                        );
                    }
                    if r.overlaps(&x2_a_bounds) {
                        assert!(
                            x2_a.contains_rect(&r),
                            "{parent}/{pdk}: parent m3 shape (relaxed_strip={}) {r:?} on X2.a overhung inverted-U",
                            shape.relaxed_strip
                        );
                    }
                }
            }
            assert!(
                cuts_on_x1_y > 0,
                "{parent}/{pdk}: expected at least one via3 cut landing on L-shaped X1.y"
            );
            assert!(
                cuts_on_x2_a > 0,
                "{parent}/{pdk}: expected at least one via3 cut landing on inverted-U X2.a"
            );
        }
    }
}

#[test]
fn nonrectangular_mirrored_stick_parent_preserves_exact_region_symmetry_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (child_iface, _, _) = load_published("nonrect_child", pdk);
        let child_a = site_region_of(&child_iface, "a");
        let child_y = site_region_of(&child_iface, "y");

        let (_parent_iface, _, _) = load_published("nonrect_mirror_stick", pdk);
        let top = load_top_geometry("nonrect_mirror_stick", pdk);

        let xl_a = placed_region(&top, "XL", &child_a);
        let xr_a = placed_region(&top, "XR", &child_a);
        let xl_y = placed_region(&top, "XL", &child_y);
        let xr_y = placed_region(&top, "XR", &child_y);

        // Compute the mirror_x axis (twice_axis_x) from XL and XR bounds and verify
        // exact canonical region reflection equality for both inverted-U `a` and L `y`.
        let xl_ab = xl_a.bounds().expect("xl.a bounds");
        let xr_ab = xr_a.bounds().expect("xr.a bounds");
        let twice_axis_x = xl_ab.x0 + xr_ab.x1;
        assert_eq!(
            xl_a.reflect(Some(i128::from(twice_axis_x)), None)
                .expect("reflect xl.a"),
            xr_a,
            "{pdk}: mirrored XL.a and XR.a inverted-U regions must reflect onto each other"
        );
        assert_eq!(
            xl_y.reflect(Some(i128::from(twice_axis_x)), None)
                .expect("reflect xl.y"),
            xr_y,
            "{pdk}: mirrored XL.y and XR.y L-shaped regions must reflect onto each other"
        );

        let check_mirror_pair =
            |net_l: &str,
             reg_l: &physical_interface::Region,
             net_r: &str,
             reg_r: &physical_interface::Region| {
                let mut cuts_l = Vec::new();
                let mut cuts_r = Vec::new();
                let b_l = reg_l.bounds().expect("left bounds");
                let b_r = reg_r.bounds().expect("right bounds");
                for shape in &top.shapes {
                    let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
                    if shape.net == net_l && shape.layer == "via3" && r.overlaps(&b_l) {
                        assert!(
                            reg_l.contains_rect(&r),
                            "{pdk}: via3 cut {r:?} on {net_l} exited exact site"
                        );
                        cuts_l.push(r);
                    }
                    if shape.net == net_r && shape.layer == "via3" && r.overlaps(&b_r) {
                        assert!(
                            reg_r.contains_rect(&r),
                            "{pdk}: via3 cut {r:?} on {net_r} exited exact site"
                        );
                        cuts_r.push(r);
                    }
                    if shape.net == net_l && shape.layer == "m3" && r.overlaps(&b_l) {
                        assert!(
                            reg_l.contains_rect(&r),
                            "{pdk}: parent m3 shape {r:?} on {net_l} overhung exact site"
                        );
                    }
                    if shape.net == net_r && shape.layer == "m3" && r.overlaps(&b_r) {
                        assert!(
                            reg_r.contains_rect(&r),
                            "{pdk}: parent m3 shape {r:?} on {net_r} overhung exact site"
                        );
                    }
                }
                assert!(!cuts_l.is_empty(), "{pdk}: missing via3 cuts on {net_l}");
                assert_eq!(
                    cuts_l.len(),
                    cuts_r.len(),
                    "{pdk}: mirrored cut counts on {net_l}/{net_r}"
                );
                let mut mirrored_l: Vec<geometry::Rect> = cuts_l
                    .iter()
                    .map(|r| {
                        geometry::Rect::new(twice_axis_x - r.x1, r.y0, twice_axis_x - r.x0, r.y1)
                    })
                    .collect();
                mirrored_l.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
                cuts_r.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
                assert_eq!(
                    mirrored_l, cuts_r,
                    "{pdk}: via3 cuts on {net_l} and {net_r} must be exact mirror images"
                );
            };

        check_mirror_pair("al", &xl_a, "ar", &xr_a);
        check_mirror_pair("yl", &xl_y, "yr", &xr_y);
    }
}

#[test]
fn nonrectangular_procedural_parent_access_routes_cleanly_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let (child_iface, _, _) = load_published("nonrect_child", pdk);
        let child_a = site_region_of(&child_iface, "a");
        let child_y = site_region_of(&child_iface, "y");

        let (parent_iface, _, _) = load_published("nonrect_parent_access_script", pdk);
        assert!(
            !site_region_of(&parent_iface, "a").is_rectangle(),
            "{pdk}: passed-through `a` must remain nonrectangular"
        );
        assert!(
            !site_region_of(&parent_iface, "y").is_rectangle(),
            "{pdk}: passed-through `y` must remain nonrectangular"
        );

        let top = load_top_geometry("nonrect_parent_access_script", pdk);
        let x1_y = placed_region(&top, "X1", &child_y);
        let x2_a = placed_region(&top, "X2", &child_a);
        let x1_y_bounds = x1_y.bounds().expect("x1.y bounds");
        let x2_a_bounds = x2_a.bounds().expect("x2.a bounds");

        let mut x1_m3_touches = 0usize;
        let mut cuts_on_x2_a = 0usize;
        let mut total_mid_cuts = 0usize;
        for shape in &top.shapes {
            if shape.net != "mid" {
                continue;
            }
            let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
            if shape.layer == "via3" {
                total_mid_cuts += 1;
                if r.overlaps(&x2_a_bounds) {
                    assert!(
                        x2_a.contains_rect(&r),
                        "{pdk}: via3 cut {r:?} on X2.a landed outside exact inverted-U"
                    );
                    cuts_on_x2_a += 1;
                }
            }
            if shape.layer == "m3" && r.overlaps(&x1_y_bounds) {
                x1_m3_touches += 1;
            }
        }
        assert!(
            x1_m3_touches > 0,
            "{pdk}: expected downward access() m3 escape touching L-shaped X1.y"
        );
        assert!(
            cuts_on_x2_a > 0 && total_mid_cuts > cuts_on_x2_a,
            "{pdk}: expected via3 cuts on both access landing and X2.a (total={total_mid_cuts}, on_x2_a={cuts_on_x2_a})"
        );
    }
}

#[test]
fn nonrectangular_inverted_u_downward_access_and_shared_terminal_pass_drc_lvs_on_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        // 1. Downward access() on inverted-U X2.a with foreign X2/y in cavity.
        let (child_iface, _, _) = load_published("nonrect_child", pdk);
        let child_a = site_region_of(&child_iface, "a");
        let child_y = site_region_of(&child_iface, "y");
        let (u_parent_iface, _, _) = load_published("nonrect_parent_inverted_u_access", pdk);
        assert!(
            !site_region_of(&u_parent_iface, "a").is_rectangle(),
            "{pdk}: passed-through `a` must remain nonrectangular"
        );
        let top_u = load_top_geometry("nonrect_parent_inverted_u_access", pdk);
        let x1_y = placed_region(&top_u, "X1", &child_y);
        let x2_a = placed_region(&top_u, "X2", &child_a);
        let x1_y_bounds = x1_y.bounds().expect("x1.y bounds");
        let x2_a_bounds = x2_a.bounds().expect("x2.a bounds");
        let mut x1_m3_touches = 0usize;
        let mut x2_m3_touches = 0usize;
        let mut mid_via3_cuts = 0usize;
        for shape in &top_u.shapes {
            if shape.net != "mid" {
                continue;
            }
            let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
            if shape.layer == "via3" {
                mid_via3_cuts += 1;
            }
            if shape.layer == "m3" {
                if r.overlaps(&x1_y_bounds) {
                    x1_m3_touches += 1;
                }
                if r.overlaps(&x2_a_bounds) {
                    x2_m3_touches += 1;
                }
            }
        }
        assert!(
            x1_m3_touches > 0 && x2_m3_touches > 0 && mid_via3_cuts >= 2,
            "{pdk}: expected downward m3 escapes from both X1.y and X2.a with via3 landings \
             (x1_m3={x1_m3_touches}, x2_m3={x2_m3_touches}, via3={mid_via3_cuts})"
        );

        // 2. Shared-terminal orthogonal `two_x` + `two_y` + downward access() on L-shaped X1.y.
        let (wide_child_iface, _, _) = load_published("nonrect_wide_l_child", pdk);
        let wide_y = site_region_of(&wide_child_iface, "y");
        let wide_a = site_region_of(&wide_child_iface, "a");
        let (_shared_iface, _, _) = load_published("nonrect_parent_shared_terminal_access", pdk);
        let top_shared = load_top_geometry("nonrect_parent_shared_terminal_access", pdk);
        let shared_x1_y = placed_region(&top_shared, "X1", &wide_y);
        let shared_x2_a = placed_region(&top_shared, "X2", &wide_a);
        let shared_x1_y_bounds = shared_x1_y.bounds().expect("shared x1.y bounds");
        let shared_x2_a_bounds = shared_x2_a.bounds().expect("shared x2.a bounds");
        let mut via2_on_x1_y = 0usize;
        let mut via3_on_x1_y = 0usize;
        let mut x2_shared_m3_touches = 0usize;
        for shape in &top_shared.shapes {
            if shape.net != "mid" {
                continue;
            }
            let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
            if shape.layer == "via2" && r.overlaps(&shared_x1_y_bounds) {
                assert!(
                    shared_x1_y.contains_rect(&r),
                    "{pdk}: shared-terminal via2 cut {r:?} exited exact L-shape X1.y"
                );
                via2_on_x1_y += 1;
            }
            if shape.layer == "via3" && r.overlaps(&shared_x1_y_bounds) {
                assert!(
                    shared_x1_y.contains_rect(&r),
                    "{pdk}: shared-terminal via3 cut {r:?} exited exact L-shape X1.y"
                );
                via3_on_x1_y += 1;
            }
            if shape.layer == "m3" && r.overlaps(&shared_x2_a_bounds) {
                x2_shared_m3_touches += 1;
            }
        }
        assert_eq!(
            via2_on_x1_y, 2,
            "{pdk}: expected 2 via2 cuts (`two_y`) inside L-shaped X1.y"
        );
        assert_eq!(
            via3_on_x1_y, 2,
            "{pdk}: expected 2 via3 cuts (`two_x`) inside L-shaped X1.y"
        );
        assert!(
            x2_shared_m3_touches > 0,
            "{pdk}: expected downward m3 escape from inverted-U X2.a"
        );
    }
}

#[test]
fn nonrectangular_access_rotated_pad_and_cut_clipping_pass_external_wiring_both_pdks() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let expected_h = match pdk {
            "gf180mcuD" => 280,
            "sky130A" => 320,
            other => panic!("unexpected pdk {other}"),
        };
        let (child_iface, _, _) = load_published("nonrect_extended_l_child", pdk);
        let child_y = site_region_of(&child_iface, "y");
        let child_a = site_region_of(&child_iface, "a");
        assert!(
            !child_y.is_rectangle(),
            "{pdk}: extended-backing child `y` must publish a nonrectangular L-shaped site"
        );

        for block in [
            "nonrect_parent_access_rotated_clip",
            "nonrect_parent_access_junction_clip",
        ] {
            let (_parent_iface, _, report) = load_published(block, pdk);
            assert!(
                report.passed,
                "{block}/{pdk}: parent with rotated access landing and clipped cut filling must pass external wiring"
            );

            let top = load_top_geometry(block, pdk);
            let x1_y = placed_region(&top, "X1", &child_y);
            let x2_a = placed_region(&top, "X2", &child_a);
            let x1_y_bounds = x1_y.bounds().expect("x1.y bounds");
            let x2_a_bounds = x2_a.bounds().expect("x2.a bounds");

            let mut cuts_on_x1_y = Vec::new();
            let mut rotated_pad_found = false;
            for shape in &top.shapes {
                if shape.net != "mid" {
                    continue;
                }
                let r = proto_to_rect(shape.rect.as_option().expect("shape rect"));
                if shape.layer == "via3" && !r.overlaps(&x2_a_bounds) {
                    assert!(
                        x1_y.contains_rect(&r),
                        "{block}/{pdk}: access landing via3 cut {r:?} escaped exported X1.y site onto unexported backing stub"
                    );
                    cuts_on_x1_y.push(r);
                }
                if shape.layer == "m3" && r.overlaps(&x1_y_bounds) {
                    assert!(
                        x1_y.contains_rect(&r),
                        "{block}/{pdk}: parent m3 shape {r:?} overhung exported X1.y site"
                    );
                    if r.x1 - r.x0 >= 380 && r.y1 - r.y0 == expected_h {
                        rotated_pad_found = true;
                    }
                }
            }
            assert!(
                cuts_on_x1_y.len() >= 2,
                "{block}/{pdk}: expected wide 400 nm collector to fill >= 2 clipped via3 cuts inside X1.y, got {cuts_on_x1_y:?}"
            );
            assert!(
                rotated_pad_found,
                "{block}/{pdk}: expected rotated >= 380 x {expected_h} nm m3 access pad inside X1.y's 320 nm arm"
            );
        }
    }
}

fn read_view_scene_json(env_var: &str) -> serde_json::Value {
    let html = String::from_utf8(read_bytes(env_var)).expect("UTF-8 HTML");
    let marker = r#"type="application/json">"#;
    let start = html
        .find(marker)
        .unwrap_or_else(|| panic!("{env_var}: missing embedded scene JSON script"))
        + marker.len();
    let end = html[start..]
        .find("</script>")
        .unwrap_or_else(|| panic!("{env_var}: unterminated scene JSON script"))
        + start;
    serde_json::from_str(&html[start..end])
        .unwrap_or_else(|e| panic!("{env_var}: invalid scene JSON: {e}"))
}

#[test]
fn sky130a_views_populate_child_boundaries_logical_attachments_alignment_and_shared_sources() {
    // 1. Leaf inverter view: real DrawingBindings + AuthoredInterface resolve
    //    `y_col` -> port `y` via `y_pin` in `sharedSources`.
    let inv = read_view_scene_json("INV_STICK_SKY130A_VIEW");
    let inv_landmarks = inv["interface"]["landmarks"]
        .as_array()
        .expect("inv landmarks array");
    let y_col = inv_landmarks
        .iter()
        .find(|l| l["name"] == "y_col")
        .expect("y_col landmark");
    let y_shared = y_col["sharedSources"]
        .as_array()
        .expect("y_col sharedSources");
    assert_eq!(y_shared.len(), 1, "y_col must resolve its shared source");
    assert_eq!(y_shared[0]["port"], "y");
    assert_eq!(y_shared[0]["siteKey"], "");
    assert_eq!(y_shared[0]["handle"], "y_pin");

    // 2. Buffer view built directly by Bazel: populated `childBoundaries` for
    //    `X1` and `X2`, logical site spans/outlines/attachments agree with
    //    parent vias, cuts are deduplicated, and forwarded copies are not
    //    classified as parent wire attachments.
    let buf = read_view_scene_json("BUF_STICK_SKY130A_VIEW");
    let buf_children = buf["childBoundaries"]
        .as_array()
        .expect("buf childBoundaries array");
    assert_eq!(buf_children.len(), 2, "buf view must populate X1 and X2");
    let x1 = buf_children
        .iter()
        .find(|c| c["instance"] == "X1")
        .expect("X1 child boundary");
    let x2 = buf_children
        .iter()
        .find(|c| c["instance"] == "X2")
        .expect("X2 child boundary");

    let x1_outline = x1["lOutline"].as_array().expect("X1 lOutline");
    let ox0 = x1_outline[0].as_f64().unwrap();
    let oy0 = x1_outline[1].as_f64().unwrap();
    let ox1 = x1_outline[2].as_f64().unwrap();
    let oy1 = x1_outline[3].as_f64().unwrap();

    fn find_site<'a>(cb: &'a serde_json::Value, port: &str, key: &str) -> &'a serde_json::Value {
        cb["ports"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["childPort"] == port)
            .unwrap_or_else(|| panic!("missing port {port}"))["sites"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"] == key)
            .unwrap_or_else(|| panic!("missing site {port}:{key}"))
    }

    // Every site of X1 stays inside X1's logical outline (specifically X1.y).
    for port in x1["ports"].as_array().unwrap() {
        for site in port["sites"].as_array().unwrap() {
            let b = site["lBox"].as_array().unwrap();
            assert!(
                b[0].as_f64().unwrap() >= ox0 - 1e-6
                    && b[1].as_f64().unwrap() >= oy0 - 1e-6
                    && b[2].as_f64().unwrap() <= ox1 + 1e-6
                    && b[3].as_f64().unwrap() <= oy1 + 1e-6,
                "X1.{} lBox {:?} must remain inside X1 lOutline {:?}",
                site["displayName"],
                b,
                x1_outline
            );
        }
    }

    // X1.vdd logical site span, parent `vdd` via, and attachment marker agree,
    // and its via cut count is deduplicated to 2.
    let x1_vdd = find_site(x1, "vdd", "");
    let x1_vdd_atts = x1_vdd["attachments"].as_array().unwrap();
    assert_eq!(x1_vdd_atts.len(), 1);
    assert_eq!(x1_vdd_atts[0]["kind"], "via");
    assert_eq!(x1_vdd_atts[0]["cutCount"], 2);
    assert_eq!(x1_vdd_atts[0]["cutRects"].as_array().unwrap().len(), 2);
    let att_x = x1_vdd_atts[0]["lPoint"][0].as_f64().unwrap();
    let att_y = x1_vdd_atts[0]["lPoint"][1].as_f64().unwrap();
    let x1_vdd_box = x1_vdd["lBox"].as_array().unwrap();
    assert!(
        att_x >= x1_vdd_box[0].as_f64().unwrap() - 1e-6
            && att_x <= x1_vdd_box[2].as_f64().unwrap() + 1e-6
            && att_y >= x1_vdd_box[1].as_f64().unwrap() - 1e-6
            && att_y <= x1_vdd_box[3].as_f64().unwrap() + 1e-6,
        "X1.vdd attachment marker ({att_x}, {att_y}) must lie inside X1.vdd lBox {x1_vdd_box:?}"
    );
    let buf_nets = buf["nets"].as_array().unwrap();
    let buf_vias = buf["vias"].as_array().unwrap();
    let has_matching_vdd_via = buf_vias.iter().any(|v| {
        let is_vdd = v["net"]
            .as_u64()
            .and_then(|i| buf_nets.get(i as usize))
            .is_some_and(|n| n["name"] == "vdd");
        let vx = v["lx"].as_f64().unwrap();
        let vy = v["ly"].as_f64().unwrap();
        is_vdd && (vx - att_x).abs() < 1e-6 && (vy - att_y).abs() < 1e-6
    });
    assert!(
        has_matching_vdd_via,
        "X1.vdd attachment marker ({att_x}, {att_y}) must coincide with parent vdd via"
    );

    // Forwarded child pins without parent routing report zero attachments.
    assert!(
        find_site(x1, "a", "")["attachments"]
            .as_array()
            .unwrap()
            .is_empty(),
        "forwarded X1.a must not invent a parent wire attachment"
    );
    assert!(
        find_site(x2, "y", "")["attachments"]
            .as_array()
            .unwrap()
            .is_empty(),
        "forwarded X2.y must not invent a parent wire attachment"
    );

    // 3. Aligned comparator view: both `XL` and `XR` `rails_mid` landmarks
    //    report `promisedCoincident = true` with matching logical Y.
    let cmp = read_view_scene_json("CMP_STICK_SKY130A_VIEW");
    let cmp_children = cmp["childBoundaries"].as_array().unwrap();
    assert_eq!(cmp_children.len(), 2);
    let mut rails_mid_ys = Vec::new();
    for inst in ["XL", "XR"] {
        let cb = cmp_children
            .iter()
            .find(|c| c["instance"] == inst)
            .unwrap_or_else(|| panic!("missing child {inst}"));
        let lm = cb["landmarks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["name"] == "rails_mid")
            .unwrap_or_else(|| panic!("missing {inst}.rails_mid"));
        assert_eq!(
            lm["promisedCoincident"], true,
            "{inst}.rails_mid must report promisedCoincident = true"
        );
        rails_mid_ys.push(lm["lLine"][1].as_f64().unwrap());
    }
    assert!(
        (rails_mid_ys[0] - rails_mid_ys[1]).abs() < 1e-6,
        "aligned rails_mid landmarks must share logical Y: {rails_mid_ys:?}"
    );

    // Each site of `XL` and `XR` is drawn once, as its child's metal at the
    // site's solved Logical box: its row contact adds no second rectangle at
    // the row's own mapping of it. A scene rectangle is `[layer, Logical box,
    // physical box, net, device, entity, group]`.
    let numbers = |v: &[serde_json::Value]| -> Vec<f64> {
        v.iter().map(|n| n.as_f64().expect("a number")).collect()
    };
    let cmp_rects: Vec<&Vec<serde_json::Value>> = cmp["morph"]
        .as_array()
        .expect("cmp morph array")
        .iter()
        .map(|m| m.as_array().expect("a scene rectangle"))
        .collect();
    let mut sites_checked = 0;
    for cb in cmp_children {
        let inst = cb["instance"].as_str().unwrap();
        for port in cb["ports"].as_array().unwrap() {
            for site in port["sites"].as_array().unwrap() {
                // A site of several slabs is several rectangles.
                if site["pHitRects"].as_array().is_none_or(|r| r.len() != 1) {
                    continue;
                }
                let name = site["displayName"].as_str().unwrap();
                let bounds = numbers(site["pBounds"].as_array().unwrap());
                let drawn: Vec<&Vec<serde_json::Value>> = cmp_rects
                    .iter()
                    .copied()
                    .filter(|m| numbers(&m[5..9]) == bounds)
                    .collect();
                assert_eq!(
                    drawn.len(),
                    1,
                    "{inst}.{name} must be drawn once: {drawn:?}"
                );
                assert!(
                    drawn[0][10].is_number(),
                    "{inst}.{name} must be its child's: {:?}",
                    drawn[0]
                );
                assert_eq!(
                    numbers(&drawn[0][1..5]),
                    numbers(site["lBox"].as_array().unwrap()),
                    "{inst}.{name} must be drawn at its solved Logical box"
                );
                sites_checked += 1;
            }
        }
    }
    assert!(
        sites_checked >= 8,
        "the comparator's children hold sites: {sites_checked}"
    );

    // 4. Unfed checked comparator view: ONLY `XL.vdd:right` and `XR.vdd:left`
    //    are marked violated, and parent `vdd` policy row carries the merged
    //    counterexample cleanly.
    let unfed = read_view_scene_json("CMP_STICK_UNFED_CHECKED_SKY130A_VIEW");
    let mut violated_child_sites: Vec<String> = Vec::new();
    for cb in unfed["childBoundaries"].as_array().unwrap() {
        let inst = cb["instance"].as_str().unwrap();
        for port in cb["ports"].as_array().unwrap() {
            let pname = port["childPort"].as_str().unwrap();
            for site in port["sites"].as_array().unwrap() {
                if site["status"] == "violated" {
                    let sk = site["key"].as_str().unwrap();
                    violated_child_sites.push(if sk.is_empty() {
                        format!("{inst}.{pname}")
                    } else {
                        format!("{inst}.{pname}:{sk}")
                    });
                }
            }
        }
    }
    violated_child_sites.sort();
    assert_eq!(
        violated_child_sites,
        vec!["XL.vdd:right".to_owned(), "XR.vdd:left".to_owned()],
        "only the exact checker-violated child sites may be marked violated"
    );

    let parent_vdd = unfed["interface"]["ports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "vdd")
        .expect("parent vdd port");
    let vdd_rows = parent_vdd["policyRows"].as_array().unwrap();
    assert_eq!(vdd_rows.len(), 1);
    assert_eq!(vdd_rows[0]["status"], "violated");
    let unfed_branches: Vec<&str> = vdd_rows[0]["counterexample"]["unfedBranches"]
        .as_array()
        .expect("parent vdd counterexample unfedBranches")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(
        unfed_branches.contains(&"XL.vdd:right") && unfed_branches.contains(&"XR.vdd:left"),
        "parent vdd policy row must carry both unfed branches: {unfed_branches:?}"
    );
}
