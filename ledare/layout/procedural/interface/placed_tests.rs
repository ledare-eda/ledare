// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of `placed.cell(...).port(...).site(...)` / `.sites`, the pin
//! filters that name a site, `only_sites` / `without_sites`, and routing to
//! nonrectangular sites.

use expansion_rust_proto::ledare::stick::{authored_access_leaf, authored_line};

use super::super::testing::{
    checked_dac_inputs, checked_dac_inputs_full, checked_dac_inputs_with_key, err_text,
};
use crate::run;
use crate::testing::{dac_inputs, program};

#[test]
fn placed_instance_selectors_union_run_filters_and_nonrectangular_routing() {
    // 1. Valid: `placed.cell(part("XC")).port("vdd").site("left")`, `.sites` order
    //    (including optional), `union(...)`, `run(seg)`, `only_sites`/`without_sites`.
    let script = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         vdd_port = xc.port(\"vdd\")\n\
         if len(vdd_port.sites) != 3:\n\
         \x20\x20\x20\x20fail(\"expected 3 sites including optional\")\n\
         left_site = vdd_port.site(\"left\")\n\
         right_site = vdd_port.site(\"right\")\n\
         probe_site = vdd_port.site(\"probe\")\n\
         if not probe_site.optional:\n\
         \x20\x20\x20\x20fail(\"expected probe to be optional\")\n\
         # Route to `right` via `only_sites` and `terminal(source = site)`:\n\
         [r_term] = contacts(comp, net(\"vdd\"), only_sites = [\"right\"])\n\
         r_via = land(\"v_r\", r_term, top = \"m3\")\n\
         t_left = terminal(\"vdd_l\", source = left_site)\n\
         l_via = land(\"v_l\", t_left, top = \"m3\")\n\
         seg = segment(\"s_vdd\", l_via, r_via, layer = \"m3\", direction = \"right\")\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vdd\"), sites = {\"main\": union(run(seg), right_site), \"probe\": probe_site}, optional_sites = [\"probe\"]),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         \x20\x20\x20\x20landmarks = {\"xc_sig\": landmark_of(part(\"XC\"), \"sig_mid\")},\n\
         \x20\x20\x20\x20requires_from_parent = [connect(port(\"vdd\"), all_of = [\"main\"])],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs(&script, false)).unwrap_or_else(|e| panic!("failed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert!(authored.explicit_interface);
    let vdd = authored
        .ports
        .iter()
        .find(|p| p.name == "vdd")
        .expect("vdd");
    assert_eq!(vdd.sites.len(), 2);
    assert_eq!(vdd.sites[0].key, "main");
    assert_eq!(vdd.sites[0].leaves.len(), 2);
    assert!(matches!(
        vdd.sites[0].leaves[0].kind,
        Some(authored_access_leaf::Kind::Segments(_))
    ));
    assert!(matches!(
        vdd.sites[0].leaves[1].kind,
        Some(authored_access_leaf::Kind::ChildSite(_))
    ));
    assert_eq!(vdd.sites[1].key, "probe");
    assert!(vdd.sites[1].optional_site);
    assert_eq!(authored.landmarks.len(), 1);
    assert!(matches!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.kind.as_ref()),
        Some(authored_line::Kind::Single(_))
    ));

    // 2. Nonrectangular child site (`left` is L-shaped):
    //    - Copying into `interface(ports = [...])` SUCCEEDS,
    //    - Routing to it via `terminal(..., source = left_site)` SUCCEEDS,
    //    - Routing to it via `contacts(..., only_sites = ["left"])` SUCCEEDS.
    let copy_nonrect = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vdd\"), xc.port(\"vdd\").site(\"left\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         )\n",
    );
    run(&checked_dac_inputs(&copy_nonrect, true))
        .expect("copying nonrectangular site into interface must succeed");

    let route_nonrect_term = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         left_site = placed.cell(part(\"XC\")).port(\"vdd\").site(\"left\")\n\
         t = terminal(\"vdd_l\", source = left_site)\n\
         via(\"v_vdd_l\", bottom = \"m3\", top = \"m4\", at = t)\n",
    );
    run(&checked_dac_inputs(&route_nonrect_term, true))
        .expect("routing to nonrectangular site via terminal() must succeed");

    let route_nonrect_contacts = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         cs = contacts(comp, net(\"vdd\"), only_sites = [\"left\"])\n\
         via(\"v_vdd_c\", bottom = \"m3\", top = \"m4\", at = cs[0])\n",
    );
    run(&checked_dac_inputs(&route_nonrect_contacts, true))
        .expect("routing to nonrectangular site via contacts() must succeed");
}

#[test]
fn only_and_without_reject_unkeyed_site_ref_and_accept_bare_pin_and_keyed_site() {
    // 1. Unkeyed `site(pin("XC.vdd"))` inside `only` or `without` on `contacts(...)`
    //    or `contact_set(...)` must be rejected with a clear diagnostic explaining
    //    to write the pin itself or its site by its key.
    for (label, call_expr) in [
        (
            "contacts only",
            "contacts(comp, net(\"vdd\"), only = [site(pin(\"XC.vdd\"))])",
        ),
        (
            "contacts without",
            "contacts(comp, net(\"vdd\"), without = [site(pin(\"XC.vdd\"))])",
        ),
        (
            "contact_set only",
            "contact_set(comp, net(\"vdd\"), only = [site(pin(\"XC.vdd\"))])",
        ),
        (
            "contact_set without",
            "contact_set(comp, net(\"vdd\"), without = [site(pin(\"XC.vdd\"))])",
        ),
    ] {
        let src = program(&format!(
            "comp = cell(\"comparator\", part(\"XC\"))\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
             place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
             {call_expr}\n"
        ));
        let err = err_text(&src, &checked_dac_inputs(&src, false));
        assert!(
            err.contains("holds `site(pin(\"XC.vdd\"))` without a `key`")
                && err.contains("write `pin(\"XC.vdd\")`")
                && err.contains("`site(pin(\"XC.vdd\"), key = ...)`"),
            "{label}: unexpected diagnostic: {err}"
        );
    }

    // 2. Bare pin string `"XC.vdd"` selects default non-optional sites (`left`, `right`),
    //    and keyed `site(pin("XC.vdd"), key = "left")` selects only `left`.
    let valid_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         defaults = contacts(comp, net(\"vdd\"), only = [pin(\"XC.vdd\")])\n\
         if len(defaults) != 2:\n\
         \x20\x20\x20\x20fail(\"expected 2 default sites, got \" + str(len(defaults)))\n\
         v0 = land(\"v0\", defaults[0], top = \"m4\")\n\
         v1 = land(\"v1\", defaults[1], top = \"m4\")\n\
         s = segment(\"s\", v0, v1, layer = \"m4\", direction = \"right\")\n\
         return interface(ports = [expose(port(\"vdd\"), s)])\n",
    );
    run(&checked_dac_inputs(&valid_src, false))
        .unwrap_or_else(|e| panic!("valid bare pin filter must succeed: {e:?}"));

    let valid_keyed_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         left_only = contacts(comp, net(\"vdd\"), only = [site(pin(\"XC.vdd\"), key = \"left\")])\n\
         if len(left_only) != 1:\n\
         \x20\x20\x20\x20fail(\"expected 1 keyed site, got \" + str(len(left_only)))\n\
         return interface(ports = [expose(port(\"vdd\"), left_only[0])])\n",
    );
    run(&checked_dac_inputs(&valid_keyed_src, false))
        .unwrap_or_else(|e| panic!("valid keyed site filter must succeed: {e:?}"));
}

#[test]
fn placed_port_site_rejects_empty_key_on_ambiguous_and_single_unnamed_ports() {
    // 1. Checked single-unnamed port (`XC.outn` or similar) rejects `.site("")`.
    let checked_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         placed.cell(part(\"XC\")).port(\"vdd\").site(\"\")\n",
    );
    let err = err_text(&checked_src, &checked_dac_inputs(&checked_src, false));
    assert!(
        err.contains("non-empty identifier"),
        "checked port `.site(\"\")` must be rejected:\n{err}"
    );

    // 2. Legacy (unchecked) multi-pin port rejects `.site("")` instead of returning the first pin.
    let legacy_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         placed.cell(part(\"XC\")).port(\"vss\").site(\"\")\n",
    );
    let err = err_text(&legacy_src, &dac_inputs(&legacy_src));
    assert!(
        err.contains("non-empty identifier"),
        "legacy port `.site(\"\")` must be rejected:\n{err}"
    );
}

#[test]
fn placed_port_site_without_key_rejects_sole_named_site() {
    let make_inputs = |src: &str| checked_dac_inputs_full(src, false, false, true);
    let omitted = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         placed.cell(part(\"XC\")).port(\"vdd\").site()\n",
    );
    let err = err_text(&omitted, &make_inputs(&omitted));
    assert!(
        err.contains("expects an unnamed site") && err.contains("\"bus\""),
        "omitted key on sole named site must be rejected:\n{err}"
    );
    let explicit = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         s = placed.cell(part(\"XC\")).port(\"vdd\").site(\"bus\")\n\
         if s.site_key != \"bus\": fail(\"expected bus\")\n",
    );
    run(&make_inputs(&explicit))
        .unwrap_or_else(|e| panic!("explicit `.site(\"bus\")` must succeed: {e:?}"));
}

#[test]
fn keyword_identifier_keys_accepted_across_procedural_interface_and_filters() {
    // Keyword identifiers such as `"in"` are valid identifier keys in Stick and
    // must likewise be accepted across Procedural `sites`, `landmarks`,
    // `landmark(...)`, `.site(...)`, `landmark_of(...)`, `site(...)`, and
    // `only_sites`/`without_sites`.
    let src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         in_site = xc.port(\"vdd\").site(\"in\")\n\
         if in_site.site_key != \"in\": fail(\"expected site key `in`\")\n\
         [c1] = contacts(comp, net(\"vdd\"), only_sites = [\"in\"])\n\
         [c2] = contacts(comp, net(\"vdd\"), only = [site(pin(\"XC.vdd\"), key = \"in\")])\n\
         if c1 != c2: fail(\"expected identical `in` terminal\")\n\
         v_in = via(\"v_in\", bottom = \"m2\", top = \"m3\", at = c1)\n\
         seg_in = segment(\"seg_in\", v_in, boundary(\"b_in\", layer = \"m3\", side = \"top\"), layer = \"m3\", direction = \"up\")\n\
         contact_set(comp, net(\"vdd\"), only_sites = [\"in\"])\n\
         contact_set(comp, net(\"vdd\"), only = [site(pin(\"XC.vdd\"), key = \"in\")])\n\
         return interface(\n\
             ports = [\n\
                 expose(port(\"vdd\"), sites = {\"in\": run(seg_in)}),\n\
                 expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
             ],\n\
             landmarks = {\"in\": landmark_of(part(\"XC\"), \"in\")},\n\
             guarantees = [line_at(landmark(\"in\"), y = 0)],\n\
         )\n",
    );
    let inp = checked_dac_inputs_with_key(&src, false, false, Some("in"), "in");
    let out = run(&inp).unwrap_or_else(|e| {
        panic!("keyword identifier key \"in\" must be accepted in procedural layouts: {e:?}")
    });
    let iface = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(iface.ports[0].sites[0].key, "in");
    assert_eq!(iface.landmarks[0].name, "in");
    assert_eq!(iface.line_positions[0].guaranteed_landmark, "in");
}
