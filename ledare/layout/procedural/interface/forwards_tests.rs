// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of the whole-pin forwards of a direct child's pins: `forward(...)`,
//! and `forward_group(...)` with and without `without`.

use super::super::testing::{err_text, grouped_checked_inputs};
use crate::run;
use crate::testing::program;

#[test]
fn forward_group_forwards_each_member_whole() {
    // Valid `forward_group("XC", "supply")` + local wire tapping forwarded site.
    let fwd_ok = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         # Local wire tapping XC.vdd does not break forward_group.\n\
         t_vdd = contacts(comp, net(\"vdd\"), only_sites = [\"left\"])[0]\n\
         v_vdd = land(\"v_vdd\", t_vdd, top = \"m4\")\n\
         segment(\"s_vdd\", v_vdd, boundary(\"b_vdd\", layer = \"m4\", side = \"left\"), layer = \"m4\", direction = \"left\")\n\
         return interface(ports = [forward_group(part(\"XC\"), \"supply\")])\n",
    );
    let out = run(&grouped_checked_inputs(&fwd_ok))
        .unwrap_or_else(|e| panic!("forward_group must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let names: Vec<(&str, &str, &str)> = authored
        .ports
        .iter()
        .map(|p| {
            let wf = p.whole_forward.as_option().expect("whole_forward");
            (
                p.name.as_str(),
                wf.instance.as_str(),
                wf.child_port.as_str(),
            )
        })
        .collect();
    assert_eq!(names, vec![("vdd", "XC", "vdd"), ("vss", "XC", "vss")]);
    assert_eq!(authored.ports[0].sites.len(), 2);
    assert_eq!(authored.ports[0].sites[0].key, "left");
    assert_eq!(authored.ports[0].sites[1].key, "right");
}

#[test]
fn forward_group_without_leaves_a_member_to_a_port_of_its_own() {
    // `forward_group(..., without = ["vdd"])` + explicit `expose(port("vdd"), ...)` succeeds.
    let fwd_without = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         return interface(ports = [\n\
         \x20\x20\x20\x20forward_group(part(\"XC\"), \"supply\", without = [\"vdd\"]),\n\
         \x20\x20\x20\x20expose(port(\"vdd\"), contact_set(comp, net(\"vdd\"), only_sites = [\"left\"])),\n\
         ])\n",
    );
    let out_wo = run(&grouped_checked_inputs(&fwd_without))
        .unwrap_or_else(|e| panic!("forward_group with without + contact_set must succeed: {e:?}"));
    let authored_wo = out_wo
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert_eq!(authored_wo.ports.len(), 2);
    assert_eq!(authored_wo.ports[0].name, "vss");
    assert!(authored_wo.ports[0].whole_forward.is_set());
    assert_eq!(authored_wo.ports[1].name, "vdd");
    assert!(!authored_wo.ports[1].whole_forward.is_set());
}

#[test]
fn port_that_a_forward_group_and_a_port_give_is_rejected_naming_both() {
    // Duplicate destination between `forward_group` and `expose(...)` names both sources in either order.
    for (label, list_str) in [
        (
            "group then port",
            "forward_group(part(\"XC\"), \"supply\"), expose(port(\"vdd\"), placed.cell(part(\"XC\")).port(\"vdd\").site(\"left\"))",
        ),
        (
            "port then group",
            "expose(port(\"vdd\"), placed.cell(part(\"XC\")).port(\"vdd\").site(\"left\")), forward_group(part(\"XC\"), \"supply\")",
        ),
    ] {
        let src = program(&format!(
            "comp = cell(\"comparator\", part(\"XC\"))\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
             return interface(ports = [{list_str}])\n"
        ));
        let err = err_text(&src, &grouped_checked_inputs(&src));
        assert!(
            err.contains("\"vdd\"")
                && err.contains("forward_group(part(\"XC\"), \"supply\")")
                && err.contains("expose(port(\"vdd\"), ...)"),
            "{label}: expected both sources:\n{err}"
        );
    }
}

#[test]
fn connect_on_a_forwarded_port_is_rejected() {
    // Attaching `connect(...)` to a forwarded port is rejected.
    let bad_conn = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [forward(pin(\"XC.vdd\"))],\n\
         \x20\x20\x20\x20requires_from_parent = [connect(port(\"vdd\"), all_sites = True)],\n\
         )\n",
    );
    let err = err_text(&bad_conn, &grouped_checked_inputs(&bad_conn));
    assert!(
        err.contains("forwarded port") && err.contains("XC.vdd"),
        "{err}"
    );
}
