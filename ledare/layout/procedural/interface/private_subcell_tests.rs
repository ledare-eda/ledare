// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of interfaces across private subcells: the whole-port forwards
//! through them, their handles and landmarks, and the pins of their rows.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use expansion_rust_proto::ledare::stick::authored_access_leaf;
use part_rust_proto::ledare::stick::Part;
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, DesignatedConductor, InterfacePin, InterfacePort, Landmark,
    PhysicalInterface, RegionSlab, Requirement, WholeForwardRequirement, YInterval, requirement,
};
use placement_rust_proto::ledare::rows::Subcell;

use super::testing::{
    err_text, grouped_checked_inputs, named_pins_port, pin, pins_by_net, region, top_geometry,
    unnamed_pin_port,
};
use crate::run;
use crate::testing::dac_inputs;

/// A layout that reads a subcell `sub` in every way: its handle, its
/// landmark, a set of its pins by a pin's key and one's midline, and the
/// whole pin `XC.vss` forwarded through it.
const SUB_SCRIPT: &str = "\
def sub():
    comp = cell(\"c\", part(\"XC\"))
    place_rows([comp])

def layout():
    sub_row = cell(\"sub_row\", subcell(sub))
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])
    placed = place_rows([sub_row, arrays])
    s = placed.cell(subcell(sub))
    # Bulk contacts skips optional_pin \"right\", leaving 1 contact.
    bulk = contacts(sub_row, net(\"vdd\"))
    if len(bulk) != 1:
        fail(\"expected 1 default pin, got \" + str(len(bulk)))
    only_r = contacts(sub_row, net(\"vdd\"), key = \"right\")
    if len(only_r) != 1:
        fail(\"expected 1 explicit optional pin, got \" + str(len(only_r)))
    v_l = land(\"v_l\", bulk[0], top = \"m4\")
    v_r = land(\"v_r\", only_r[0], top = \"m4\")
    segment(\"s_lr\", v_l, v_r, layer = \"m4\", direction = \"right\")
    return interface(
        exports = [
            expose(port(\"vdd\"), s.pin(net(\"vdd\"), key = \"left\")),
            forward(port(\"XC.vss\")),
        ],
        landmarks = {
            \"l1\": landmark_of(subcell(sub), \"sub_mid\"),
            \"l2\": landmark_of(sub_row, \"sub_mid\"),
            \"l3\": midline(contact_set(sub_row, net(\"vss\"))),
        },
    )
";

/// The private subcell `name`, which draws the comparator `XC` alone: its
/// `vdd` in the pins `left` and the optional `right`, its `vss` forwarded
/// whole from `XC`, and the landmark `sub_mid`.
fn latch_subcell(name: &str) -> Subcell {
    let base = dac_inputs("def layout():\n    pass\n");
    let latch_lib = &base.cells()[0];
    let pins = pins_by_net(latch_lib);
    let (vdd_layer, vdd_r) = &pins["vdd"][0];
    let (vss_layer, vss_r) = &pins["vss"][0];
    let mid_vdd = (vdd_r.x0 + vdd_r.x1) / 2;
    let rects = || {
        let pins = top_geometry(latch_lib).pins.iter();
        pins.map(|p| p.rect.as_option().unwrap())
    };
    let outline = ProtoRect {
        x0: rects().map(|r| r.x0).min().unwrap(),
        y0: rects().map(|r| r.y0).min().unwrap(),
        x1: rects().map(|r| r.x1).max().unwrap(),
        y1: rects().map(|r| r.y1).max().unwrap(),
        ..Default::default()
    };

    let mut renamed_lib = latch_lib.clone();
    renamed_lib.top = name.to_string();
    for c in &mut renamed_lib.cells {
        if c.name == "latch" {
            c.name = name.to_string();
        }
    }
    let vss_forward = WholeForwardRequirement {
        instance: "XC".into(),
        child_port: "vss".into(),
        pin_keys: vec![String::new()],
        ..Default::default()
    };
    let left = region(&[(vdd_r.x0, vdd_r.y0, mid_vdd - 20, vdd_r.y1)]);
    let right = region(&[(mid_vdd + 20, vdd_r.y0, vdd_r.x1, vdd_r.y1)]);
    let vdd_pins = vec![
        pin("left", vdd_layer, left),
        InterfacePin {
            optional_pin: true,
            ..pin("right", vdd_layer, right)
        },
    ];
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        landmarks: vec![Landmark {
            name: "sub_mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: (outline.y0 + outline.y1) * 2,
            ..Default::default()
        }],
        outline: MessageField::some(outline),
        ports: vec![
            named_pins_port("vdd".into(), vdd_pins),
            unnamed_pin_port("vss".into(), vss_layer, vss_r),
        ],
        requirements: vec![Requirement {
            port: "vss".into(),
            kind: Some(requirement::Kind::WholeForward(Box::new(vss_forward))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Subcell {
        part: MessageField::some(Part {
            name: name.to_string(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed_lib),
        interface: MessageField::some(iface),
        ..Default::default()
    }
}

/// The DAC's inputs of `text`, whose rows place `subs` beside its children.
fn sub_inputs(text: &str, subs: Vec<Subcell>) -> crate::Inputs {
    let base = dac_inputs("def layout():\n    pass\n");
    grouped_checked_inputs(text)
        .with_cells(vec![base.cells()[0].clone(), base.cells()[1].clone()])
        .with_subcells(subs)
}

#[test]
fn private_subcell_is_reached_by_its_handle_and_forwarded_through() {
    let out = run(&sub_inputs(SUB_SCRIPT, vec![latch_subcell("sub")]))
        .unwrap_or_else(|e| panic!("private subcell handle test must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let vss_p = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    let wf = vss_p.whole_forward.as_option().expect("vss whole_forward");
    assert_eq!(
        (wf.instance.as_str(), wf.child_port.as_str()),
        ("XC", "vss")
    );
    let Some(authored_access_leaf::Kind::ChildPin(vss_cs)) = &vss_p.pins[0].leaves[0].kind else {
        panic!("expected ChildPin");
    };
    assert_eq!(vss_cs.instance, "sub");
    assert_eq!(authored.landmarks.len(), 3);
}

#[test]
fn parameterized_subcell_is_reached_by_its_call_alone() {
    // A call that leaves out the function's parameter is refused.
    let param_ok = "\
def slice(k):
    comp = cell(\"c\", part(\"XC\"))
    place_rows([comp])

def layout():
    m = subcell(slice, 1)
    r = cell(\"r\", m)
    placed = place_rows([r])
    inst = placed.cell(m)
    return interface(exports = [expose(port(\"vdd\"), inst.pin(net(\"vdd\"), key = \"left\")), forward(port(\"XC.vss\"))])
";
    let cut_name = crate::calls::Called::new(procedural_host::Calling {
        function: "slice".into(),
        positional: vec![procedural_host::Plain::Int(1)],
        named: Vec::new(),
    })
    .name;
    run(&sub_inputs(param_ok, vec![latch_subcell(&cut_name)]))
        .unwrap_or_else(|e| panic!("parameterized subcell handle must succeed: {e:?}"));

    let param_bare = param_ok.replace("placed.cell(m)", "placed.cell(subcell(slice))");
    let err = err_text(
        &param_bare,
        &sub_inputs(&param_bare, vec![latch_subcell(&cut_name)]),
    );
    assert!(
        err.contains("this call of `slice` doesn't fit its parameters, `slice(k)`"),
        "{err}"
    );
}

#[test]
fn placed_instance_cannot_reach_through_a_private_subcell() {
    // Refused, naming the row and the subcell between.
    let reach_inst = SUB_SCRIPT.replace("placed.cell(subcell(sub))", "placed.cell(part(\"XC\"))");
    let err = err_text(
        &reach_inst,
        &sub_inputs(&reach_inst, vec![latch_subcell("sub")]),
    );
    assert!(
        err.contains("cannot reach through private subcell `sub`") && err.contains("`sub_row`"),
        "{err}"
    );
}

#[test]
fn landmark_of_cannot_reach_through_a_private_subcell() {
    // Refused, naming the row, the subcell and its landmarks.
    let reach_lm = SUB_SCRIPT.replace(
        "landmark_of(subcell(sub), \"sub_mid\")",
        "landmark_of(part(\"XC\"), \"signal\")",
    );
    let err = err_text(
        &reach_lm,
        &sub_inputs(&reach_lm, vec![latch_subcell("sub")]),
    );
    assert!(
        err.contains("cannot reach through private subcell `sub`")
            && err.contains("`sub_row`")
            && err.contains("\"sub_mid\""),
        "{err}"
    );
}

#[test]
fn explicit_private_port_breaks_a_whole_forward_chain() {
    // Refused, naming the port's pin keys.
    let broken_wf = SUB_SCRIPT.replace(
        "expose(port(\"vdd\"), s.pin(net(\"vdd\"), key = \"left\")),",
        "forward(port(\"XC.vdd\")),",
    );
    let err = err_text(
        &broken_wf,
        &sub_inputs(&broken_wf, vec![latch_subcell("sub")]),
    );
    assert!(
        err.contains("breaks the whole-forward chain")
            && err.contains("\"left\"")
            && err.contains("\"right\""),
        "{err}"
    );
}

#[test]
fn contacts_only_is_rejected_on_a_private_subcells_row() {
    // Refused, naming the pin keys that `key` takes.
    let bad_contacts_only = SUB_SCRIPT.replace(
        "only_r = contacts(sub_row, net(\"vdd\"), key = \"right\")",
        "only_r = contacts(sub_row, net(\"vdd\"), only = [port(\"XC.vdd\")])",
    );
    let err = err_text(
        &bad_contacts_only,
        &sub_inputs(&bad_contacts_only, vec![latch_subcell("sub")]),
    );
    assert!(
        err.contains("places private subcell") && err.contains("key") && err.contains("\"left\""),
        "{err}"
    );
}

#[test]
fn a_subcell_names_nets_and_a_block_ports() {
    let refused = |old: &str, new: &str| {
        let src = SUB_SCRIPT.replace(old, new);
        assert_ne!(src, SUB_SCRIPT, "{old}");
        err_text(&src, &sub_inputs(&src, vec![latch_subcell("sub")]))
    };
    // The block's own interface takes its schematic's ports.
    let err = refused("expose(port(\"vdd\"), ", "expose(net(\"vdd\"), ");
    assert!(
        err.contains(
            "`expose`'s `port` is `net(\"vdd\")`: the block's own layout names a port that its \
             schematic declares, `port(\"vdd\")`"
        ),
        "{err}"
    );
    // A placed subcell has no ports to look up, and an instance's pins are
    // its ports'.
    let err = refused(
        "s.pin(net(\"vdd\"), key = \"left\")",
        "s.port(\"vdd\").pin(\"left\")",
    );
    assert!(
        err.contains(
            "`sub` is a subcell, which has no ports: name the net that its pin is on, \
             `placed.cell(...).pin(net(\"vdd\"))`"
        ),
        "{err}"
    );
    let err = refused(
        "s.pin(net(\"vdd\"), key = \"left\")",
        "placed.cell(part(\"XP\")).pin(net(\"vss\"))",
    );
    assert!(
        err.contains("`XP` is an instance, whose pins are its ports'"),
        "{err}"
    );
    // A net that no pin of the subcell is on is refused with those that
    // have one.
    let err = refused(
        "s.pin(net(\"vdd\"), key = \"left\")",
        "s.pin(net(\"topp\"))",
    );
    assert!(
        err.contains("the placed subcell `sub` has no pin on `net(\"topp\")`")
            && err.contains("net(\"vdd\")"),
        "{err}"
    );
    // The word of a connection is what its part has, and a pin is neither.
    for (written, why) in [
        (
            "term(\"XC.vss\")",
            "`term(\"XC.vss\")`: XC is a block, whose connections are ports: write \
             `port(\"XC.vss\")`",
        ),
        (
            "pin(\"XC.vss\")",
            "`pin` takes a port, `pin(port(\"XC.vss\"))`, and is its metal: for the connection \
             itself write `term(\"XC.vss\")` of a device or `port(\"XC.vss\")` of a block",
        ),
        ("pin(port(\"XC.vss\"))", "not a pin: write `port(\"X1.y\")`"),
    ] {
        let err = refused("port(\"XC.vss\")", written);
        assert!(err.contains(why), "{err}");
    }
    // A subcell's interface takes the nets that leave it.
    for entry in [
        "exports = [expose(port(\"tail\"), d)]",
        "exports = [], guarantees = [reaches(port(\"tail\"), to = \"top\")]",
        "exports = [], guarantees = [continuable(port(\"tail\"))]",
    ] {
        let src = format!(
            "def sub():\n    place_rows([rail(\"r\", net(\"vdd\")), row(\"m\", \"M3\", sd = \"up\")])\n    d = None\n    \
             return interface({entry})\n\ndef layout():\n    place_rows([cell(\"s\", \
             subcell(sub))])\n"
        );
        let err = err_text(&src, &single_mos_inputs(&src));
        assert!(
            err.contains(
                "is `port(\"tail\")`: a subcell has no ports: name the net that leaves it, \
                 `net(\"tail\")`"
            ),
            "{entry}: {err}"
        );
    }
}

/// The inputs that draw `src`'s private subcell `sub`, which holds the
/// transistor `M3` alone.
fn single_mos_inputs(src: &str) -> crate::Inputs {
    let part = Part {
        name: "sub".into(),
        devices: vec!["M3".into()],
        ports: vec!["outn".into(), "vdd".into()],
        ..Default::default()
    };
    let mut pkg = crate::testing::package();
    for m in &mut pkg.modules {
        if m.name == pkg.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
        {
            nl.devices.retain(|d| d.name == "M3");
            nl.instances.clear();
            nl.intents.clear();
        }
    }
    crate::Inputs::new(
        crate::testing::NAME,
        src.to_string(),
        crate::testing::cells_parameters(),
        pkg,
        crate::testing::pdk(),
    )
    .expect("single-mos inputs")
    .of_subcell(part)
    .with_depth(1)
}

#[test]
fn private_subcell_rejects_requires_from_parent() {
    let priv_cut_src = "\
def sub():
    vdd_r = rail(\"vdd\", net(\"vdd\"))
    pmos_r = row(\"pmos\", \"M3\", sd = \"up\")
    place_rows([vdd_r, pmos_r])
    b1 = boundary(\"b1\", layer = \"m3\", side = \"top\")
    b2 = boundary(\"b2\", layer = \"m3\", side = \"bottom\")
    s1 = segment(\"s1\", b1, b2, layer = \"m3\", direction = \"down\")
    return interface(
        exports = [expose(net(\"vdd\"), vdd_r), expose(net(\"outn\"), s1)],
        requires_from_parent = [connect(port(\"vdd\"), all_pins = True)],
    )

def layout():
    s = cell(\"s\", subcell(sub))
    place_rows([s])
";
    let priv_inp = single_mos_inputs(priv_cut_src);
    let err = err_text(priv_cut_src, &priv_inp);
    assert!(err.contains("requires_from_parent"), "{err}");
}

#[test]
fn private_subcell_rejects_a_port_whose_every_pin_is_optional() {
    let priv_all_opt_src = "\
def sub():
    vdd_r = rail(\"vdd\", net(\"vdd\"))
    pmos_r = row(\"pmos\", \"M3\", sd = \"up\")
    place_rows([vdd_r, pmos_r])
    b1 = boundary(\"b1\", layer = \"m3\", side = \"top\")
    b2 = boundary(\"b2\", layer = \"m3\", side = \"bottom\")
    s1 = segment(\"s1\", b1, b2, layer = \"m3\", direction = \"down\")
    return interface(
        exports = [
            expose(net(\"vdd\"), pins = {\"a\": vdd_r, \"b\": s1}, optional_pins = [\"a\", \"b\"]),
            expose(net(\"outn\"), s1),
        ],
    )

def layout():
    s = cell(\"s\", subcell(sub))
    place_rows([s])
";
    let priv_opt_inp = single_mos_inputs(priv_all_opt_src);
    let err = err_text(priv_all_opt_src, &priv_opt_inp);
    assert!(err.contains("every pin as optional"), "{err}");
}

#[test]
fn mixed_row_preserves_direct_schematic_instance_lookup_alongside_private_subcells() {
    // Build unchecked direct children (`XP`, `XN`) alongside a checked private subcell
    // `sub` owning `XC` (matching `sliced_row.stk.star`'s mixed row of subcells +
    // an unchecked direct schematic instance).
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut renamed_lib = latch_lib.clone();
    renamed_lib.top = "sub".into();
    for c in &mut renamed_lib.cells {
        if c.name == "latch" {
            c.name = "sub".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        landmarks: vec![Landmark {
            name: "sub_mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: (sy0 + sy1) * 2,
            ..Default::default()
        }],
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: vdd_layer,
                    region: MessageField::some(rect_reg(vdd_r.x0, vdd_r.y0, vdd_r.x1, vdd_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: vss_layer,
                    region: MessageField::some(rect_reg(vss_r.x0, vss_r.y0, vss_r.x1, vss_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "sub".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed_lib),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let make_inputs = |src: &str| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top
                && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
            {
                nl.intents.clear();
            }
        }
        crate::testing::dac_inputs_of(src, pkg).with_subcells(vec![subcell.clone()])
    };

    // 1. The unchecked instance `XP` in a mixed row, of `subcell(sub)` and
    //    `part("XP")`, is found beside the subcell.
    let ok_src = "\
def sub():
    comp = cell(\"c\", part(\"XC\"))
    place_rows([comp])

def layout():
    mixed = cells(\"mixed\", [subcell(sub), part(\"XP\")])
    other = cell(\"other\", part(\"XN\"))
    placed = place_rows([mixed, other])
    xp = placed.cell(part(\"XP\"))
    if xp.port(\"vss\").net != net(\"vss\"):
        fail(\"expected XP.vss on vss\")
    s = placed.cell(subcell(sub))
    if s.pin(net(\"vdd\")).net != net(\"vdd\"):
        fail(\"expected sub.vdd on vdd\")
";
    run(&make_inputs(ok_src))
        .unwrap_or_else(|e| panic!("mixed-row direct instance lookup must succeed: {e:?}"));

    // 2. The inner instance `XC`, which `sub` places, is refused.
    let bad_inner = ok_src.replace("placed.cell(part(\"XP\"))", "placed.cell(part(\"XC\"))");
    let err = err_text(&bad_inner, &make_inputs(&bad_inner));
    assert!(
        err.contains("cannot reach through private subcell"),
        "{err}"
    );

    // 3. `landmark_of(mixed, "sub_mid")` refuses a mixed row containing 2 cells.
    let bad_row_lm = "\
def sub():
    comp = cell(\"c\", part(\"XC\"))
    place_rows([comp])

def layout():
    mixed = cells(\"mixed\", [subcell(sub), part(\"XP\")])
    other = cell(\"other\", part(\"XN\"))
    place_rows([mixed, other])
    landmark_of(mixed, \"sub_mid\")
";
    let err = err_text(bad_row_lm, &make_inputs(bad_row_lm));
    assert!(err.contains("holds 2 cells"), "{err}");
}

#[test]
fn procedural_align_private_contact_set_honors_optional_pins_and_key() {
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let w_vdd = (vdd_r.x1 - vdd_r.x0) / 3;
    let w_vss = (vss_r.x1 - vss_r.x0) / 3;
    let mut renamed_lib = latch_lib.clone();
    renamed_lib.top = "inner".into();
    for c in &mut renamed_lib.cells {
        if c.name == "latch" {
            c.name = "inner".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "bus".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0 + w_vdd,
                            vdd_r.y0,
                            vdd_r.x0 + 2 * w_vdd,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: false,
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "left".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0,
                            vdd_r.y0,
                            vdd_r.x0 + w_vdd - 10,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        optional_pin: true,
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "right".into(),
                        layer: vdd_layer,
                        region: MessageField::some(rect_reg(
                            vdd_r.x0 + 2 * w_vdd + 10,
                            vdd_r.y0,
                            vdd_r.x1,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        optional_pin: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "main".into(),
                        layer: vss_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vss_r.x0,
                            vss_r.y0,
                            vss_r.x0 + w_vss - 10,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: false,
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "aux".into(),
                        layer: vss_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vss_r.x0 + w_vss,
                            vss_r.y0,
                            vss_r.x0 + 2 * w_vss - 10,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: false,
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "probe".into(),
                        layer: vss_layer,
                        region: MessageField::some(rect_reg(
                            vss_r.x0 + 2 * w_vss,
                            vss_r.y0,
                            vss_r.x1,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "inner".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed_lib),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let make_inputs = |src: &str| dac_inputs(src).with_subcells(vec![subcell.clone()]);

    let make_src = |cs_expr: &str| {
        format!(
            "\
def inner():
    c = cell(\"c\", part(\"XC\"))
    place_rows([c])

def layout():
    r_sub = cell(\"r_sub\", subcell(inner))
    r_arr = cells(\"r_arr\", \"XP | XN\", mirrored = [part(\"XP\")])
    vss_r = rail(\"vss_r\", net(\"vss\"))
    f0 = frame(\"f0\", [r_sub])
    f1 = frame(\"f1\", [r_arr, vss_r])
    place_rows([f0, f1], align = [midline({cs_expr}), midline(vss_r)])
"
        )
    };

    // 1. Unfiltered default `contact_set(r_sub, "vdd")` skips optional `left`/`right`.
    let default_src = make_src("contact_set(r_sub, net(\"vdd\"))");
    run(&make_inputs(&default_src)).unwrap_or_else(|e| {
        panic!("unfiltered private contact_set align with optional siblings must succeed: {e:?}")
    });

    // 2. `key = "main"` chooses the single pin `main` and succeeds.
    let key_src = make_src("contact_set(r_sub, net(\"vss\"), key = \"main\")");
    run(&make_inputs(&key_src))
        .unwrap_or_else(|e| panic!("key choosing one private pin must align cleanly: {e:?}"));

    // 3. Unfiltered `contact_set(r_sub, "vss")` with 2 required pins fails cleanly.
    let multi_src = make_src("contact_set(r_sub, net(\"vss\"))");
    let err = err_text(&multi_src, &make_inputs(&multi_src));
    assert!(
        err.contains("matched 2 pins") && err.contains("main") && err.contains("aux"),
        "{err}"
    );
}

#[test]
fn procedural_disjoint_private_pin_meets_succeed_and_overlapping_pin_meets_fail() {
    use cell_rust_proto::ledare::{Cell, Geometry, Pin, Shape};
    use circuit_rust_proto::ledare::port;
    let pdk_name = "sky130A".to_string();
    let rect_msg = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pos_r = (200, 0, 500, 1200);
    let mid_r = (1350, 0, 1650, 1200);
    let neg_r = (2500, 0, 2800, 1200);
    let make_sub = |name: &str, inst: &str, with_mid: bool| -> Subcell {
        let mut pin_rects = vec![("pos", pos_r), ("neg", neg_r)];
        if with_mid {
            pin_rects.insert(1, ("mid", mid_r));
        }
        let mut shapes = Vec::new();
        let mut drawn_pins = Vec::new();
        let mut pins = Vec::new();
        for (key, (x0, y0, x1, y1)) in pin_rects {
            shapes.push(Shape {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(x0, y0, x1, y1)),
                ..Default::default()
            });
            drawn_pins.push(Pin {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(x0, y0, x1, y1)),
                ..Default::default()
            });
            pins.push(InterfacePin {
                key: key.into(),
                layer: "m3".into(),
                region: MessageField::some(rect_reg(x0, y0, x1, y1)),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    x0,
                    y0,
                    x1,
                    y1,
                    mating_ends: vec![
                        physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: false,
                            ..Default::default()
                        },
                        physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: false,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        let lib = Library {
            pdk: pdk_name.clone(),
            top: name.into(),
            cells: vec![Cell {
                name: name.into(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes,
                    pins: drawn_pins,
                    abutting: vec![
                        EnumValue::from(port::Edge::TOP),
                        EnumValue::from(port::Edge::BOTTOM),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            outline: MessageField::some(rect_msg(200, 0, 2800, 1200)),
            ports: vec![InterfacePort {
                name: "vss".into(),
                single_unnamed_pin: false,
                pins,
                ..Default::default()
            }],
            ..Default::default()
        };
        Subcell {
            part: MessageField::some(Part {
                name: name.into(),
                instances: vec![inst.into()],
                ports: vec!["vss".into()],
                ..Default::default()
            }),
            cells: MessageField::some(lib),
            interface: MessageField::some(iface),
            ..Default::default()
        }
    };

    let make_src = |meets_block: &str| {
        format!(
            "\
def sub_a():
    r = cell(\"ra\", part(\"XP\"))
    place_rows([r])

def sub_b():
    r = cell(\"rb\", part(\"XN\"))
    place_rows([r])

def layout():
    comp = cell(\"comp\", part(\"XC\"))
    r_a = cell(\"r_a\", subcell(sub_a))
    r_b = cell(\"r_b\", subcell(sub_b))
{meets_block}    place_rows([comp, r_a, r_b], gaps = [exact_gap(r_a, r_b, 0)])
"
        )
    };
    let make_inputs = |src: &str, with_mid: bool| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top
                && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
            {
                nl.intents.clear();
            }
        }
        crate::testing::dac_inputs_of(src, pkg).with_subcells(vec![
            make_sub("sub_a", "XP", with_mid),
            make_sub("sub_b", "XN", with_mid),
        ])
    };

    // 1. Disjoint `key = "pos"` and `key = "neg"` succeed.
    let disjoint_only = make_src(
        "    meet(contact_set(r_a, net(\"vss\"), key = \"pos\"), contact_set(r_b, net(\"vss\"), key = \"pos\"))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, net(\"vss\"), key = \"neg\"), contact_set(r_b, net(\"vss\"), key = \"neg\"))\n",
    );
    run(&make_inputs(&disjoint_only, false))
        .unwrap_or_else(|e| panic!("disjoint private-pin meets must succeed: {e:?}"));

    // 2. Overlapping unfiltered default and `key = "pos"` fail on `pos`.
    let overlap_default = make_src(
        "    meet(contact_set(r_a, net(\"vss\")), contact_set(r_b, net(\"vss\")))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, net(\"vss\"), key = \"pos\"), contact_set(r_b, net(\"vss\"), key = \"pos\"))\n",
    );
    let err = err_text(&overlap_default, &make_inputs(&overlap_default, false));
    assert!(
        err.contains("already participates in") && err.contains("pos"),
        "{err}"
    );
}

#[test]
fn procedural_private_subcell_accepts_keyword_identifier_pin_key() {
    // A Stick-authored pin key such as `"in"` (a Python keyword, valid identifier)
    // forwarded through a private subcell must be accessible via
    // `placed.cell(subcell(inner)).pin(net("vdd"), key = "in")`, `key = "in"`,
    // `key = "aux"`, and `forward(port("XC.vdd"))`.
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let mid_x = (vdd_r.x0 + vdd_r.x1) / 2;
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut renamed = latch_lib.clone();
    renamed.top = "inner".into();
    for c in &mut renamed.cells {
        if c.name == "latch" {
            c.name = "inner".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "in".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0,
                            vdd_r.y0,
                            mid_x - 20,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: false,
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "aux".into(),
                        layer: vdd_layer,
                        region: MessageField::some(rect_reg(
                            mid_x + 20,
                            vdd_r.y0,
                            vdd_r.x1,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_pin: false,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: vss_layer,
                    region: MessageField::some(rect_reg(vss_r.x0, vss_r.y0, vss_r.x1, vss_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![Requirement {
            port: "vdd".into(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "XC".into(),
                    child_port: "vdd".into(),
                    pin_keys: vec!["in".into(), "aux".into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "inner".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let src = "\
def inner():
    c = cell(\"c\", part(\"XC\"))
    place_rows([c])

def layout():
    sub_row = cell(\"sub_row\", subcell(inner))
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])
    placed = place_rows([sub_row, arrays])
    s_in = placed.cell(subcell(inner)).pin(net(\"vdd\"), key = \"in\")
    if s_in.key != \"in\":
        fail(\"expected keyword pin key `in`\")
    [c_in] = contacts(sub_row, net(\"vdd\"), key = \"in\")
    [c_aux] = contacts(sub_row, net(\"vdd\"), key = \"aux\")
    if c_in == c_aux:
        fail(\"expected distinct `in` and `aux` contacts\")
    v_in = land(\"v_in\", c_in, top = \"m4\")
    v_aux = land(\"v_aux\", c_aux, top = \"m4\")
    segment(\"s_vdd\", v_in, v_aux, layer = \"m4\", direction = \"right\")
    return interface(
        exports = [
            expose(port(\"vdd\"), pins = {\"in\": s_in, \"aux\": contact_set(sub_row, net(\"vdd\"), key = \"aux\")}, optional_pins = [\"aux\"]),
            expose(port(\"vss\"), placed.cell(subcell(inner)).pin(net(\"vss\"))),
        ],
        requires_from_parent = [
            connect(port(\"vdd\"), all_of = [\"in\"]),
        ],
    )
";
    let inp = dac_inputs(src).with_subcells(vec![subcell]);
    let out = run(&inp).unwrap_or_else(|e| {
        panic!("keyword pin key `in` through procedural private subcell must succeed: {e:?}")
    });
    let iface = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(iface.ports[0].pins[0].key, "in");
    assert_eq!(iface.ports[0].pins[1].key, "aux");
}
