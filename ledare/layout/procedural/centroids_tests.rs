// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::EnumValue;
use circuit_rust_proto::ledare::{intent, match_group, module};

use crate::testing::{NAME, package, parameters, pdk, program};
use crate::{Inputs, run};

/// The fixtures' circuit whose pair, M1 and M2, asks for a common centroid
/// too.
fn centred() -> circuit_rust_proto::ledare::Package {
    let mut package = package();
    let top = package.top.clone();
    let module = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the top module's netlist");
    };
    for intent in &mut netlist.intents {
        if let Some(intent::Kind::Match(group)) = &mut intent.kind {
            group
                .geometry
                .push(EnumValue::from(match_group::Geometry::COMMON_CENTROID));
        }
    }
    package
}

/// The errors of `text`, on the circuit [`centred`].
fn refusals(text: &str) -> Vec<String> {
    let inputs = Inputs::new(NAME, text.to_string(), parameters(), centred(), pdk())
        .expect("inputs")
        .without_port_pin_check();
    match run(&inputs) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().map(|e| e.render(NAME, text)).collect(),
    }
}

/// The pair in two frames, M1 and M2 in the left one and M2 alone in the
/// right one, each row over its own ground rail, the frames aligned at
/// their tops and apart by `between`.
fn frames(between: &str) -> String {
    program(&format!(
        "a = row(\"a\", \"M1 M2\", sd = \"up\"); g1 = rail(\"g1\", net(\"vss\")); \
         left = frame(\"left\", [a, g1], \
         gaps = [exact_gap(a, g1, 600)])\n\
         b = row(\"b\", \"M2\", sd = \"up\"); g2 = rail(\"g2\", net(\"vss\")); \
         right = frame(\"right\", [b, g2], gaps = \
         [exact_gap(b, g2, 600)])\n\
         place_rows([left, right], gaps = [{between}], align = \"top\")\n"
    ))
}

#[test]
fn a_derived_gap_between_frames_that_part_a_centred_group_is_refused() {
    // As Stick's centroids_frames_derived.stk is refused, at the first
    // member's row.
    let found = refusals(&frames("least_gap(left, right, 0)"));
    let [refused] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(
        refused.starts_with(
            "test.stk.star:2:9: M1+M2 stand on both sides of the gap between frames left and \
             right in unequal shares, and the lowering derives that gap, which could move the \
             members' centroids apart: state as numbers the gaps that move it (frames left to \
             right), or place each member's share of its places on each side of it alike"
        ),
        "{refused}"
    );
}

#[test]
fn a_pinned_gap_between_frames_holds_a_centred_group() {
    // As Stick's centroids_frames_pinned.stk is taken.
    let found = refusals(&frames("exact_gap(left, right, 2000)"));
    assert!(found.is_empty(), "{found:?}");
}

/// The fixtures' circuit with CA and CB, four units each, 5 um square, from
/// top to ba and to bb, a precise group, which a script draws in tiles.
fn tiled_package() -> circuit_rust_proto::ledare::Package {
    use circuit_rust_proto::ledare::{Device, Intent, MatchGroup, PdkCapacitor, device};
    let mut package = package();
    let top = package.top.clone();
    let module = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the top module's netlist");
    };
    let template = netlist
        .devices
        .iter()
        .find_map(|d| match &d.kind {
            Some(device::Kind::PdkCapacitor(c)) if d.name == "C0" => Some(c.as_ref().clone()),
            _ => None,
        })
        .expect("C0");
    for (name, b) in [("CA", "outp"), ("CB", "outn")] {
        netlist.devices.push(Device {
            name: name.to_string(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "vdd".to_string(),
                b: b.to_string(),
                multiplier: 4,
                ..template.clone()
            }))),
            ..Default::default()
        });
    }
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: vec!["CA".to_string(), "CB".to_string()],
            geometry: vec![EnumValue::from(match_group::Geometry::COMMON_CENTROID)],
            ..Default::default()
        }))),
        ..Default::default()
    });
    package
}

/// A script whose subcell `tile` draws two units of CA over two of CB, its
/// gaps `gaps`, and whose own layout draws the fixtures' devices and the
/// rest of CA and CB.
fn tiled(gaps: &str) -> String {
    format!(
        r#"def tile():
    """Two units of CA over two of CB."""
    r0 = capacitor_units("r0", "CA CA", legs = "down")
    r1 = capacitor_units("r1", "CB CB", legs = "down")
    place_rows([r0, r1]{gaps})

def layout():
    """The fixtures' devices, the rest of CA and CB, and the tile."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        capacitor_units("own", "CA CB CA CB", legs = "down"),
        cell("tiles", subcell(tile)),
    ])
"#
    )
}

/// The errors of the run of `text`'s subcell `tile`, given its planned
/// part, of the circuit [`tiled_package`].
fn tile_errors(text: &str) -> Vec<String> {
    subcell_errors(text, tiled_package, "tile")
}

/// The errors of the run of `text`'s subcell `name`, given its planned
/// part, of the circuit that `circuit` makes.
fn subcell_errors(
    text: &str,
    circuit: fn() -> circuit_rust_proto::ledare::Package,
    name: &str,
) -> Vec<String> {
    let inputs =
        || Inputs::new(NAME, text.to_string(), parameters(), circuit(), pdk()).expect("inputs");
    let plan = crate::plan(&inputs()).expect("the plan");
    let (_, part) = (plan.subcells.iter())
        .find(|(_, p)| p.name == name)
        .expect("the subcell's part");
    match run(&inputs().of_subcell(part.clone())) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().map(|e| e.render(NAME, text)).collect(),
    }
}

#[test]
fn a_subcell_that_holds_some_of_a_groups_units_pins_every_gap_between_its_rows() {
    // Its gap free: refused at its `place_rows`, naming the group and the
    // gap.
    let found = tile_errors(&tiled(""));
    assert!(
        found.iter().any(|e| e.starts_with(
            "test.stk.star:5:5: the subcell `tile` draws 4 of the 8 units of the group CA+CB, \
             some and not all, and the lowering derives the gap r0 to r1, which would move its \
             units against the group's others outside it, where its placer's guard sees it as \
             one count: a subcell that holds some of a group's units and not all states every \
             gap between its rows (`exact_gap`) and places one frame"
        )),
        "{found:?}"
    );
    // Pinned: its guard holds nothing against it.
    let found = tile_errors(&tiled(", gaps = [exact_gap(r0, r1, 3600)]"));
    assert!(
        !found.iter().any(|e| e.contains("some and not all")),
        "{found:?}"
    );
}

/// The circuit [`centred`] with no symmetric pair, so that M1 and M2 may
/// stand in two layouts, as a precise group of MOSFETs that no pair holds.
fn unpaired() -> circuit_rust_proto::ledare::Package {
    let mut package = centred();
    let top = package.top.clone();
    let module = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the top module's netlist");
    };
    netlist
        .intents
        .retain(|i| !matches!(i.kind, Some(intent::Kind::Symmetry(_))));
    package
}

/// A script whose subcell `half` draws M1, of the pair, over a ground rail,
/// its gaps `gaps`, and whose own layout draws M2 and the fixtures' other
/// devices.
fn halved(gaps: &str) -> String {
    format!(
        r#"def half():
    """M1 over a ground rail."""
    a = row("a", "M1", sd = "up")
    ground = rail("ground", net("vss"))
    place_rows([a, ground]{gaps})

def layout():
    """The fixtures' devices but M1, and the half."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("halves", subcell(half)),
    ])
"#
    )
}

#[test]
fn a_subcell_that_holds_one_of_a_pair_of_mosfets_pins_every_gap_between_its_rows() {
    // Its gap free: refused at its `place_rows`, naming the group, its
    // fingers and the gap, as a subcell that holds some of a group of
    // capacitors' units is.
    let found = subcell_errors(&halved(""), unpaired, "half");
    assert!(
        found.iter().any(|e| e.starts_with(
            "test.stk.star:5:5: the subcell `half` draws 2 of the 4 fingers of the group M1+M2, \
             some and not all, and the lowering derives the gap a to ground, which would move \
             its fingers against the group's others outside it, where its placer's guard sees \
             it as one count: a subcell that holds some of a group's units and not all states \
             every gap between its rows (`exact_gap`) and places one frame"
        )),
        "{found:?}"
    );
    // Pinned: its guard holds nothing against it.
    let found = subcell_errors(
        &halved(", gaps = [exact_gap(a, ground, 600)]"),
        unpaired,
        "half",
    );
    assert!(
        !found.iter().any(|e| e.contains("some and not all")),
        "{found:?}"
    );
}
