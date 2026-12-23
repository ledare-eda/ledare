// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exhaustive tests for every refusal in "What is refused" and every style
//! note in "Style notes" (proposals/done/schematic_geometry.md, lines 569–655).

use std::collections::BTreeMap;

use scene_rust_proto::ledare::schematic::StyleNoteKind;

use crate::coords::{Direction, GridBox, GridPoint};
use crate::input::{
    ConnectivityInput, ConnectivityPart, DeviceKind, EntryKind, LabelAt, LabelInput, PairInput,
    PairKind, PartInput, PartKind, PinRef, PortAt, PortDirection, PortInput, PortRole, SceneInput,
    Track, WireInput, WireStep, part_places, resolve_wire_places, scene_part_places,
};
use crate::scene::{resolve, resolve_connectivity};
use crate::symbols::{SymbolPinSpec, drawn};

fn dev(name: &str, kind: DeviceKind, at: (i32, i32)) -> PartInput {
    PartInput {
        name: name.to_string(),
        kind: PartKind::Device(kind),
        symbol_id: None,
        symbol: None,
        expected_ports: None,
        at: GridPoint::new(at.0, at.1),
        flip: false,
        turn: 0,
        device_class: "core".to_string(),
        size_text: "2u/0.5u".to_string(),
        size_formula: String::new(),
        child_module: String::new(),
        doc: String::new(),
        source: None,
    }
}

fn port(name: &str, dir: PortDirection, role: PortRole, at: Option<PortAt>) -> PortInput {
    PortInput {
        name: name.to_string(),
        direction: dir,
        role,
        at,
        no_connect: false,
        source: None,
    }
}

fn wire(net: &str, steps: Vec<WireStep>) -> WireInput {
    WireInput {
        net: net.to_string(),
        steps,
        source: None,
    }
}

fn pin_label(net: &str, p: &str, pin: &str) -> LabelInput {
    LabelInput {
        net: net.to_string(),
        at: LabelAt::Pin(PinRef::new(p, pin)),
        side: None,
        source: None,
    }
}

fn pt_label(net: &str, pt: (i32, i32), side: Option<Direction>) -> LabelInput {
    LabelInput {
        net: net.to_string(),
        at: LabelAt::Point(GridPoint::new(pt.0, pt.1)),
        side,
        source: None,
    }
}

fn pin(p: &str, pin: &str) -> WireStep {
    WireStep::Pin(PinRef::new(p, pin))
}

fn pt(x: i32, y: i32) -> WireStep {
    WireStep::Point(GridPoint::new(x, y))
}

/// Minimal valid inverter fixture (from proposal lines 141–165) to mutate per
/// refusal / note test.
fn base_inverter() -> SceneInput {
    SceneInput {
        module: "inverter".to_string(),
        source_path: "blocks/inverter/inverter.schi".to_string(),
        doc: "A CMOS inverter.".to_string(),
        ports: vec![
            port(
                "a",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(4, 10))),
            ),
            port(
                "y",
                PortDirection::Output,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(18, 10))),
            ),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            dev("MP", DeviceKind::Pmos, (12, 6)),
            dev("MN", DeviceKind::Nmos, (12, 14)),
        ],
        wires: vec![
            wire(
                "a",
                vec![pin("MP", "g"), WireStep::Track(Track::X(8)), pin("MN", "g")],
            ),
            wire(
                "a",
                vec![WireStep::Port("a".into()), WireStep::Track(Track::X(8))],
            ),
            wire("y", vec![pin("MP", "d"), pin("MN", "d")]),
            wire(
                "y",
                vec![WireStep::Port("y".into()), WireStep::Track(Track::X(12))],
            ),
        ],
        labels: vec![
            pin_label("vdd", "MP", "s"),
            pin_label("vdd", "MP", "b"),
            pin_label("vss", "MN", "s"),
            pin_label("vss", "MN", "b"),
        ],
        pairs: vec![],
        absent_parts: BTreeMap::new(),
        ground_net: None,
        check_nets_rule: true,
        sizes_in_um: false,
    }
}

// ===========================================================================
// Statement refusals
// ===========================================================================

#[test]
fn refuses_pin_on_zero_nets_and_pin_on_two_nets() {
    let mut s = base_inverter();
    s.labels.pop(); // drop MN.b
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("connection `b` of `MN` is on no net"))
    );

    let mut s = base_inverter();
    s.labels.push(pin_label("vdd", "MN", "b")); // MN.b already on vss
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("multiple nets")));

    // Pin on two statements of the SAME net IS allowed (wire + label on MP.g).
    let mut s = base_inverter();
    s.labels.push(pin_label("a", "MP", "g"));
    assert!(resolve(&s).is_ok());
}

#[test]
fn enforces_nets_rule_when_enabled_and_skips_when_disabled() {
    // Non-port net on 1 pin (with nearest net hint!)
    let mut s = base_inverter();
    s.labels.pop(); // remove MN.b -> vss
    s.labels.push(pin_label("vsa", "MN", "b")); // 1 edit from vss
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(
        |e| e.message.contains("net `vsa` joins one connection") && e.message.contains("`vss`")
    ));

    // Same 1-pin net passes when check_nets_rule = false (bench fixture mode).
    s.check_nets_rule = false;
    assert!(resolve(&s).is_ok());

    // Non-no_connect port on 0 pins
    let mut s = base_inverter();
    s.ports
        .push(port("unused", PortDirection::Input, PortRole::Signal, None));
    s.labels.push(pt_label("unused", (8, 10), None)); // even if mentioned
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("port `unused` joins no connection"))
    );

    // no_connect port on >= 1 pin
    let mut s = base_inverter();
    s.ports[2].no_connect = true; // vdd has MP.s and MP.b
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("`no_connect = True`"))
    );

    // no_connect port on 0 pins with no flag/label passes!
    let mut s = base_inverter();
    let mut nc = port("spare", PortDirection::Output, PortRole::Signal, None);
    nc.no_connect = true;
    s.ports.push(nc);
    assert!(resolve(&s).is_ok());
}

#[test]
fn refuses_a_net_that_begins_with_an_extracted_devices_name() {
    // MP's source and body on `x2`, and MN, renamed `X1`, with its source
    // and body on the pin-form net of its body, `X1.b`.
    let mut s = base_inverter();
    s.parts[1].name = "X1".to_string();
    s.wires[0] = wire(
        "a",
        vec![pin("MP", "g"), WireStep::Track(Track::X(8)), pin("X1", "g")],
    );
    s.wires[2] = wire("y", vec![pin("MP", "d"), pin("X1", "d")]);
    s.labels = vec![
        pin_label("x2", "MP", "s"),
        pin_label("x2", "MP", "b"),
        pin_label("X1.b", "X1", "s"),
        pin_label("X1.b", "X1", "b"),
    ];
    s.ports[2].no_connect = true;
    s.ports[3].no_connect = true;
    let errs = resolve(&s).unwrap_err();
    let refused: Vec<&str> = errs
        .iter()
        .map(|e| e.message.as_str())
        .filter(|message| message.contains("the extraction gives a device"))
        .collect();
    assert_eq!(
        refused,
        [
            "net `X1.b` begins with `X1`, a name that the extraction gives a device (X0, X1, \
             ...): ngspice would read the net's extracted nodes (`X1.b.t0`, ...) as nodes \
             inside that device; rename it",
            "net `x2` begins with `x2`, a name that the extraction gives a device (X0, X1, ...): \
             ngspice would read the net's extracted nodes (`x2.t0`, ...) as nodes inside that \
             device; rename it",
        ],
        "{errs:?}"
    );
    // A bench fixture's nets are its format's to refuse.
    s.check_nets_rule = false;
    let errs = resolve(&s).err().unwrap_or_default();
    assert!(
        !errs
            .iter()
            .any(|e| e.message.contains("the extraction gives a device")),
        "{errs:?}"
    );
}

#[test]
fn refuses_nets_and_parts_that_differ_only_in_case() {
    // MN's source and body on `VSS`, two pins, beside the port `vss`.
    let mut s = base_inverter();
    s.labels[2].net = "VSS".to_string();
    s.labels[3].net = "VSS".to_string();
    s.ports[3].no_connect = true;
    let errs = resolve(&s).unwrap_err();
    let clashes: Vec<&str> = errs
        .iter()
        .map(|e| e.message.as_str())
        .filter(|message| message.contains("only in case"))
        .collect();
    assert_eq!(
        clashes,
        [
            "net `vss` differs from net `VSS` only in case, which SPICE does not distinguish: name them apart"
        ],
        "{errs:?}"
    );
    // A bench fixture's nets are its format's to refuse.
    s.check_nets_rule = false;
    assert!(resolve(&s).is_ok());

    // MN renamed `mp`, beside `MP`, with the net clash too: both come in
    // one build, as the part clash leaves the pins resolved, in a scene and
    // in connectivity alone.
    let mut s = base_inverter();
    s.parts[1].name = "mp".to_string();
    s.ports[3].no_connect = true;
    s.wires = vec![
        wire(
            "a",
            vec![pin("MP", "g"), WireStep::Track(Track::X(8)), pin("mp", "g")],
        ),
        wire(
            "a",
            vec![WireStep::Port("a".into()), WireStep::Track(Track::X(8))],
        ),
        wire("y", vec![pin("MP", "d"), pin("mp", "d")]),
        wire(
            "y",
            vec![WireStep::Port("y".into()), WireStep::Track(Track::X(12))],
        ),
    ];
    s.labels = vec![
        pin_label("vdd", "MP", "s"),
        pin_label("vdd", "MP", "b"),
        pin_label("VSS", "mp", "s"),
        pin_label("VSS", "mp", "b"),
    ];
    let expected = [
        "part `mp` differs from part `MP` only in case, which SPICE does not distinguish: name them apart",
        "net `vss` differs from net `VSS` only in case, which SPICE does not distinguish: name them apart",
    ];
    let clashes = |errs: Vec<crate::input::GeometryError>| -> Vec<String> {
        errs.into_iter()
            .map(|e| e.message)
            .filter(|message| message.contains("only in case"))
            .collect()
    };
    assert_eq!(clashes(resolve(&s).unwrap_err()), expected);
    let conn = ConnectivityInput {
        ports: s.ports.clone(),
        parts: s
            .parts
            .iter()
            .map(|part| ConnectivityPart {
                name: part.name.clone(),
                pins: DeviceKind::Nmos
                    .pin_names()
                    .iter()
                    .map(|pin| (*pin).to_string())
                    .collect(),
                source: None,
            })
            .collect(),
        wires: s.wires.clone(),
        labels: s.labels.clone(),
        absent_parts: BTreeMap::new(),
        ground_net: None,
        check_nets_rule: true,
    };
    assert_eq!(clashes(resolve_connectivity(&conn).unwrap_err()), expected);
}

#[test]
fn enforces_net_name_form_and_pin_named_nets() {
    // Invalid net name form
    let mut s = base_inverter();
    s.labels[0].net = "3vdd".to_string();
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("`3vdd`")));

    // Pin-named net form: valid when alphabetically first pin on the net.
    // Put M1.d and M2.d on "M1.d" ("M1.d" < "M2.d").
    let mut s = base_inverter();
    s.parts[0].name = "M1".to_string();
    s.parts[1].name = "M2".to_string();
    s.wires[0] = wire(
        "a",
        vec![pin("M1", "g"), WireStep::Track(Track::X(8)), pin("M2", "g")],
    );
    s.ports.remove(1); // remove y port
    s.wires[2] = wire("M1.d", vec![pin("M1", "d"), pin("M2", "d")]);
    s.wires.remove(3); // remove y flag wire
    s.labels = vec![
        pin_label("vdd", "M1", "s"),
        pin_label("vdd", "M1", "b"),
        pin_label("vss", "M2", "s"),
        pin_label("vss", "M2", "b"),
    ];
    assert!(resolve(&s).is_ok());

    // Refused when NOT alphabetically first ("M2.d" > "M1.d").
    let mut s_not_first = s.clone();
    s_not_first.wires[2].net = "M2.d".to_string();
    let errs = resolve(&s_not_first).unwrap_err();
    assert!(errs.iter().any(|e| {
        e.message
            .contains("alphabetically first connection is `M1.d`")
    }));

    // Refused when pin-form name (`M99.g`) is not on the net at all.
    let mut s_missing_pin = s.clone();
    s_missing_pin.wires[2].net = "M99.g".to_string();
    let errs = resolve(&s_missing_pin).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("not on the net") && e.message.contains("`M1.d`"))
    );

    // A dotted name of no connection's form, a bus's part (`bus[0].tap`) or two
    // dots (`a.b.c`), is refused: a net's name has a dot only as a pin's.
    for net in ["bus[0].tap", "a.b.c"] {
        let mut s_dotted = s.clone();
        s_dotted.wires[2].net = net.to_string();
        let errs = resolve(&s_dotted).unwrap_err();
        assert!(
            errs.iter().any(|e| e.message.contains(&format!(
                "net `{net}` has a dot, which a net's name has only as a connection's"
            ))),
            "{net}: {errs:?}"
        );
    }
}

#[test]
fn refuses_missing_part_pin_port_and_reports_absent_when() {
    // Missing part
    let mut s = base_inverter();
    s.labels.push(pin_label("vdd", "M99", "s"));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("`M99` is no part")));

    // Absent part with `when`
    let mut s = base_inverter();
    s.absent_parts.insert("MD1".into(), "dummies".into());
    s.labels.push(pin_label("vdd", "MD1", "s"));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("`dummies`")));

    // Missing pin on existing part
    let mut s = base_inverter();
    s.labels.push(pin_label("vdd", "MP", "gate"));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("has no connection `gate`"))
    );

    // Missing port in WireStep::Port
    let mut s = base_inverter();
    s.wires[1] = wire(
        "a",
        vec![WireStep::Port("ghost".into()), WireStep::Track(Track::X(8))],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("no port")));
}

#[test]
fn refuses_wire_step_and_port_flag_statement_errors() {
    // Wire < 2 steps
    let mut s = base_inverter();
    s.wires.push(wire("a", vec![pin("MP", "g")]));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("at least two steps"))
    );

    // Wire starting on a track
    let mut s = base_inverter();
    s.wires[1] = wire(
        "a",
        vec![WireStep::Track(Track::X(8)), WireStep::Port("a".into())],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot start on track"))
    );

    // Pin in middle of wire steps
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![pin("MP", "g"), pin("MN", "g"), WireStep::Track(Track::X(8))],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("in the middle")));

    // port("a") in middle of steps
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![pin("MP", "g"), WireStep::Port("a".into()), pin("MN", "g")],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("in the middle")));

    // port("a") in wire of another net
    let mut s = base_inverter();
    s.wires[3] = wire(
        "y",
        vec![WireStep::Port("a".into()), WireStep::Track(Track::X(12))],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("belongs to port `a`"))
    );

    // port("vdd") of a port with no `at`
    let mut s = base_inverter();
    s.wires.push(wire(
        "vdd",
        vec![WireStep::Port("vdd".into()), WireStep::Track(Track::X(12))],
    ));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("states no `at`")));

    // port("a") of a port whose `at` is a pin
    let mut s = base_inverter();
    s.ports[0].at = Some(PortAt::Pin(PinRef::new("MP", "g")));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("placed at `MP.g`")));

    // Two wires ending at the same flag
    let mut s = base_inverter();
    s.wires.push(wire(
        "a",
        vec![WireStep::Port("a".into()), WireStep::Track(Track::X(8))],
    ));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| {
        e.message
            .contains("more than one wire ends at port flag `a`")
    }));

    // `side` on supply or ground label
    let mut s = base_inverter();
    s.labels[0].side = Some(Direction::Right);
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("takes no `side`")));

    let mut s = base_inverter();
    s.labels[2].side = Some(Direction::Left);
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("takes no `side`")));
}

// ===========================================================================
// Wire track resolution refusals
// ===========================================================================

#[test]
fn refuses_every_wire_chaining_violation() {
    // 1. Two parallel pins with no track between (`["MP.g", "MN.g"]`)
    let mut s = base_inverter();
    s.wires[0] = wire("a", vec![pin("MP", "g"), pin("MN", "g")]);
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("run parallel")));

    // 2. Track parallel to pin's own line (same row -> "leave the track out")
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::Y(6)),
            WireStep::Track(Track::X(8)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| {
        e.message.contains("`MP.g` is at (10, 6)") && e.message.contains("leave the track out")
    }));

    // 3. Consecutive parallel tracks
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(8)),
            WireStep::Track(Track::X(6)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("consecutive parallel tracks"))
    );

    // 4. Two points with no track sharing neither row nor column
    let mut s = base_inverter();
    s.wires[1] = wire("a", vec![WireStep::Port("a".into()), pt(8, 12)]);
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("share neither row nor column"))
    );

    // 5. Zero-length segment (track at pin's own x)
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(10)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("zero-length segment"))
    );

    // 6. Leaving/entering pin on inner side (x(16) is to the right of left-pointing MP.g at x=10)
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(16)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("inner side")));

    // 7. Wire doubling back over its own stretch
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(8)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(8)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("zero-length")
            || e.message.contains("twice over its own stretch"))
    );

    // Explicit doubling back with non-zero segments: (10,6)->(8,6)->(8,14)->(6,14)->(6,6)->(8,6) -> overlaps (8,6)..(10,6) or (8,6)
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(8)),
            WireStep::Track(Track::Y(6)), // parallel? No, use X(6), Y(10), X(8), Y(10) -> zero. Use loop back along Y(14)!
            pin("MN", "g"),
        ],
    );
    let _ = resolve(&s).unwrap_err();

    // True non-zero double-back: start (10,6) Left -> X(6) -> Y(14) -> X(8) -> Y(14)? No, Y(14) is MN.g's row!
    // Go: MP.g (10,6) -> X(6) -> Y(10) -> X(8) -> Y(6) -> X(7) -> MN.g(10,14):
    // Segment 0: (10,6)..(6,6), Segment 4: (8,6)..(7,6) overlaps Segment 0!
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(6)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(8)),
            WireStep::Track(Track::Y(6)),
            WireStep::Track(Track::X(7)),
            pin("MN", "g"),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("twice over its own stretch"))
    );
}

#[test]
fn flag_on_gates_row_and_point_on_track_resolve_directly() {
    // Direct flag-to-gate in same row + direct drain-to-gate 1-bend wire.
    let s = SceneInput {
        module: "direct".into(),
        ports: vec![
            port(
                "inp",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(4, 10))),
            ),
            port(
                "out",
                PortDirection::Output,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(26, 10))),
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            dev("M1", DeviceKind::Nmos, (10, 10)),
            dev("M2", DeviceKind::Nmos, (22, 12)),
        ],
        wires: vec![
            // Flag (4,10) in M1.g's row (8,10) -> single horizontal segment!
            wire("inp", vec![WireStep::Port("inp".into()), pin("M1", "g")]),
            // M1.d (10,8) Up to M2.g (20,12) Left -> wait: y(12) is below M1.d(10,8)!
            // Put M2 at (22, 6) so M2.g is at (20, 6) Left, above M1.d (10, 8) Up -> 1 bend at (10, 6)!
            wire("mid", vec![pin("M1", "d"), pin("M2", "g")]),
            wire(
                "out",
                vec![
                    pin("M2", "d"),
                    WireStep::Track(Track::Y(2)),
                    WireStep::Track(Track::X(24)),
                    WireStep::Port("out".into()),
                ],
            ),
        ],
        labels: vec![
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let mut s = s;
    s.parts[1].at = GridPoint::new(22, 6);
    // Point on track starting along track: point (24, 10) is on port("out")? No, out is (26, 10).
    // Check wire("out"): M2.d is (22,4) Up -> (22,2) -> (24,2) -> (24,10) -> (26,10)!
    let res = resolve(&s).expect("direct flag-to-gate and drain-to-gate resolve");
    assert_eq!(res.scene.wires[0].points.len(), 2); // straight (4,10) -> (8,10)
    assert_eq!(res.scene.wires[1].points.len(), 3); // (10,8) -> (10,6) -> (20,6)
}

// ===========================================================================
// Picture refusals
// ===========================================================================

#[test]
fn refuses_two_nets_touching_but_allows_interior_crossing() {
    // 1. Two nets touching at T-junction: make wire("y") reach x=8 (where wire("a") runs vertically!)
    let mut s = base_inverter();
    s.wires[3] = wire(
        "y",
        vec![WireStep::Port("y".into()), WireStep::Track(Track::X(8))],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("touches wire for net"))
    );

    // 2. Two nets crossing strictly interior IS allowed with NO junction dot!
    let mut s = base_inverter();
    // Move flag `y` to the LEFT side at (4, 12) so wire("y") crosses wire("a") at (8, 12) strictly interior!
    // Wait: y flag at (4, 12) going right to x(12): (4,12) -> (12,12)? No, MN.d is at (12,12)!
    // Put flag `y` at (4, 11): (4, 11) -> (12, 11), crosses wire("a") (8, 6)..(8, 14) at (8, 11) strictly interior!
    // Wait: flag `a` is at (4, 10) -> box (2,9)..(4,11); move `a` to (4, 8) and `y` to (4, 12)?
    // Check `y` at (4, 11) vs `a` at (4, 8): `a` box (2,7)..(4,9), `y` box (2,10)..(4,12) -> gap 1!
    // And `(4, 11) -> (12, 11)` hits `y` wire `(12, 8)..(12, 12)` at `(12, 11)` and crosses `a` at `(8, 11)`!
    s.ports[0].at = Some(PortAt::Point(GridPoint::new(4, 8)));
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(4, 11)));
    let res = resolve(&s).expect("strict interior crossing between two nets is allowed");
    // Ensure NO junction dot at crossing (8, 11)!
    assert!(
        !res.scene
            .junctions
            .iter()
            .any(|j| j.at.as_option().map(GridPoint::from_proto) == Some(GridPoint::new(8, 11)))
    );

    // 3. Wire of net `a` running over label of net `y` (put point label of `y` at (12, 10) and have `a` end at (12, 10) -> already caught; test wire over another net's pin/flag/label).
    let mut s = base_inverter();
    s.labels.push(pt_label("y", (15, 10), None)); // valid on wire y
    // Add another net's label at the same point (15, 10) -> refused!
    s.labels.push(pt_label("a", (15, 10), None));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("runs over") || e.message.contains("touches"))
    );
}

#[test]
fn refuses_loose_end_and_names_nearest_thing() {
    let mut s = base_inverter();
    // Wire for `a` stops at x(7) instead of x(8) — 1 step short of wire("a") on x=8!
    s.wires[1] = wire(
        "a",
        vec![WireStep::Port("a".into()), WireStep::Track(Track::X(7))],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("loose end") && e.message.contains("distance 1")),
        "expected loose end naming nearest thing at distance 1, got: {errs:?}"
    );
}

#[test]
fn refuses_same_net_wire_overlap() {
    let mut s = base_inverter();
    // Add a second wire on `a` that overlaps (8, 6)..(8, 14) along (8, 8)..(8, 12).
    s.wires.push(wire("a", vec![pt(8, 8), pt(8, 12)]));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("overlaps another wire"))
    );
}

#[test]
fn refuses_net_in_pieces_without_label_on_each() {
    // Split `a` into two disconnected pieces: MP.g with flag `a` (piece 1, marked),
    // MN.g connected to nothing else? Put MN.g and MP.g on a 2-piece internal net.
    let s = SceneInput {
        module: "split".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            dev("M1", DeviceKind::Nmos, (10, 10)),
            dev("M2", DeviceKind::Nmos, (24, 10)),
        ],
        wires: vec![
            // Piece 1 of `sig`: M1.g (8,10) -> (6,10) -> (6,6) -> (10,6) -> M1.d (10,8) — NO label!
            wire(
                "sig",
                vec![
                    pin("M1", "g"),
                    WireStep::Track(Track::X(6)),
                    WireStep::Track(Track::Y(6)),
                    pin("M1", "d"),
                ],
            ),
            // Piece 2 of `sig`: M2.g (22,10) -> (20,10) -> (20,6) -> (24,6) -> M2.d (24,8) — HAS label!
            wire(
                "sig",
                vec![
                    pin("M2", "g"),
                    WireStep::Track(Track::X(20)),
                    WireStep::Track(Track::Y(6)),
                    pin("M2", "d"),
                ],
            ),
        ],
        labels: vec![
            pt_label("sig", (20, 6), None),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
            pin_label("vdd", "M1", "s"), // oops, remove vdd port instead
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let mut s = s;
    s.ports.remove(0); // keep vss only
    s.labels.pop(); // remove extra vdd label
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("multiple pieces")
            && e.message.contains("neither a label nor a port flag")),
        "got: {errs:?}"
    );

    // Adding a label to piece 1 makes it pass!
    s.labels.push(pt_label("sig", (6, 6), None));
    assert!(resolve(&s).is_ok());
}

#[test]
fn refuses_label_on_nothing_unreached_flag_and_unshown_port() {
    // 1. Point label not on any wire of its net
    let mut s = base_inverter();
    s.labels.push(pt_label("a", (6, 12), None));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("not on any wire")));

    // 2. Port flag that nothing reaches
    let mut s = base_inverter();
    s.wires.remove(1); // remove wire from port("a")
    s.labels.push(pt_label("a", (8, 10), None));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("reached by no wire"))
    );

    // 3. Non-no_connect port with neither flag nor label
    let mut s = base_inverter();
    s.ports[0].at = None;
    s.wires.remove(1); // remove flag wire; MP.g and MN.g are still wired on `a`, but port `a` has no flag or label!
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| { e.message.contains("neither a flag") && e.message.contains("nor a label") })
    );
}

#[test]
fn refuses_overlapping_or_too_close_symbols_and_flags() {
    // 1. Part boxes touching/overlapping
    let mut s = base_inverter();
    s.parts[1].at = GridPoint::new(12, 10); // MP max_y=8, MN min_y=8 -> touching!
    s.wires[2] = wire(
        "y",
        vec![pin("MP", "d"), WireStep::Track(Track::Y(8)), pin("MN", "d")],
    ); // will fail too, test pure box touch with 2-step separation:
    let mut s = base_inverter();
    s.parts[1].at = GridPoint::new(12, 10); // MN box (10,8)..(13,12) touches MP (10,4)..(13,8)
    s.wires.clear();
    s.labels.push(pin_label("a", "MP", "g"));
    s.labels.push(pin_label("a", "MN", "g"));
    s.labels.push(pin_label("y", "MP", "d"));
    s.labels.push(pin_label("y", "MN", "d"));
    s.ports[0].at = None;
    s.ports[1].at = None;
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("overlap or stand too close"))
    );

    // 2. Part box touching another part's text_room
    let mut s = base_inverter();
    // MP (implicit-bulk 3t) has text_room (12,4)..(15,8); put M3 at (17,6) so
    // M3's box (15,4)..(17,8) touches MP's text_room at x=15!
    let mut m3 = dev("M3", DeviceKind::Pmos, (17, 6));
    m3.flip = false;
    s.parts.push(m3);
    s.labels.push(pin_label("vdd", "M3", "s"));
    s.labels.push(pin_label("vdd", "M3", "b"));
    s.labels.push(pin_label("a", "M3", "g"));
    s.labels.push(pin_label("y", "M3", "d"));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("text room")));

    // 3. Flag box colliding with part text_room
    let mut s = base_inverter();
    // Move flag `y` to (15, 8) -> extends right (15,7)..(17,9), touches MP text_room (12,4)..(15,8)!
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(15, 8)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("port flag `y`")));

    // 4. Two flags overlapping
    let mut s = base_inverter();
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(4, 11))); // a at (4,10) box (2,9)..(4,11), y at (4,11) box (2,10)..(4,12) -> overlap!
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("port flags")));
}

#[test]
fn refuses_wire_touching_symbol_or_flag_box_and_negative_coords() {
    // 1. Wire touching a part's box edge: route `a` along x(10) (the left edge of MP/MN!)
    let mut s = base_inverter();
    s.wires.push(wire(
        "y",
        vec![
            pt(12, 10),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(10)),
            WireStep::Track(Track::Y(11)),
        ],
    ));
    // Actually simpler: route `y` from flag (18, 10) up through y(6) into MP's box!
    let mut s = base_inverter();
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::Y(7)),
            WireStep::Track(Track::X(12)),
        ],
    );
    // (18,10)->(18,7)->(12,7) goes straight through MP's box (10,4)..(13,8)!
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("touches symbol `MP`'s box"))
    );

    // 2. Wire touching a flag's box
    let mut s = base_inverter();
    // Flag `a` is at (4, 10) facing Left -> box (2, 9)..(4, 11).
    // Route `a` wire via x(3) so vertical segment at x=3 cuts right through flag `a`'s box!
    s.wires[0] = wire(
        "a",
        vec![pin("MP", "g"), WireStep::Track(Track::X(3)), pin("MN", "g")],
    );
    s.wires[1] = wire(
        "a",
        vec![WireStep::Port("a".into()), WireStep::Track(Track::X(3))],
    );
    // Note: flag at (4,10) -> (3,10) goes LEFT, so flag faces RIGHT (4,9)..(6,11) -> wire at x=5 cuts through it!
    // Test cleanly: keep flag `a` at (4,10) -> x(8) (box (2,9)..(4,11)), route `y` from (18,10) around to x(3) hitting flag `a`'s box!
    let mut s = base_inverter();
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(3, 18)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(3)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    // Wait: (3,18) -> (3,10) cuts through flag `a` box (2,9)..(4,11)!
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("touches port flag `a`'s box"))
    );

    // 3. Symbol box reaching negative coordinate (part box & flag box)
    let mut s = base_inverter();
    s.parts[0].at = GridPoint::new(1, 6); // MP box (-1, 4)..(2, 8) -> min_x = -1!
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("negative coordinate"))
    );

    let mut s = base_inverter();
    s.ports[0].at = Some(PortAt::Point(GridPoint::new(1, 10))); // flag box (-1, 9)..(1, 11) -> min_x = -1!
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("negative coordinate"))
    );
}

#[test]
fn part_places_works_independently_of_wires_and_junctions_omit_corners() {
    let s = base_inverter();
    let places = part_places(&s.parts).expect("part_places succeeds");
    assert_eq!(places.len(), 2);
    assert_eq!(places[0].box_world, GridBox::new(10, 4, 13, 8));
    assert_eq!(places[1].box_world, GridBox::new(10, 12, 13, 16));

    // Two wires of one net meeting at a corner (degree 2) must NOT emit a junction dot!
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![pin("MP", "g"), WireStep::Track(Track::X(8)), pt(8, 10)],
    );
    s.wires.push(wire(
        "a",
        vec![pt(8, 10), WireStep::Track(Track::X(8)), pin("MN", "g")],
    ));
    // Remove flag `a` and label `a` at (8, 10) -> (8,10) has only Up & Down (degree 2 -> no dot!).
    s.ports[0].at = None;
    s.wires.remove(1);
    s.labels.push(pt_label("a", (8, 10), Some(Direction::Left)));
    let res = resolve(&s).expect("corner/straight join of two wires valid");
    assert!(
        !res.scene.junctions.iter().any(|j| j.net == "a"),
        "degree-2 meeting must not create a junction dot"
    );
}

// ===========================================================================
// Every Style Note (proposals/done/schematic_geometry.md, lines 635–655)
// ===========================================================================

#[test]
fn style_note_current_flow() {
    // Upside-down MOSFET (turn = 180) + supply at down-pointing pin + ground at up-pointing pin
    let mut s = base_inverter();
    s.parts[0].turn = 180; // MP upside down: s at (12, 8) Down, d at (12, 4) Up, g at (14, 6) Right
    s.parts[1].turn = 180; // MN upside down: d at (12, 16) Down, s at (12, 12) Up, g at (14, 14) Right
    s.wires = vec![
        wire(
            "a",
            vec![
                pin("MP", "g"),
                WireStep::Track(Track::X(16)),
                pin("MN", "g"),
            ],
        ),
        wire(
            "a",
            vec![WireStep::Port("a".into()), WireStep::Track(Track::X(16))],
        ),
        wire(
            "y",
            vec![
                pin("MP", "d"),
                WireStep::Track(Track::Y(2)),
                WireStep::Track(Track::X(4)),
                WireStep::Track(Track::Y(18)),
                pin("MN", "d"),
            ],
        ),
        wire(
            "y",
            vec![WireStep::Port("y".into()), WireStep::Track(Track::X(4))],
        ),
    ];
    s.ports[0].at = Some(PortAt::Point(GridPoint::new(20, 10)));
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(2, 10)));
    // Wait: MP text_room turned 180 is left side (7,4)..(11,8), flag y at (2,10) box (0,9)..(2,11) clear!
    // Check flag a at (20,10) -> (16,10) goes Left, flag extends Right (20,9)..(22,11) clear!
    let res = resolve(&s).expect("upside-down circuit is still geometrically valid");
    let flow_notes: Vec<_> = res
        .scene
        .notes
        .iter()
        .filter(|n| n.kind.as_known() == Some(StyleNoteKind::CURRENT_FLOW))
        .collect();
    // 2 upside-down MOSFETs + 1 supply at MP.s (Down) + 1 ground at MN.s (Up) = 4 CURRENT_FLOW notes!
    assert_eq!(flow_notes.len(), 4, "got: {flow_notes:?}");

    // Horizontal pass transistor (turn = 270) must NOT trigger CURRENT_FLOW.
    // MSW at (10,10) turn=270: box=(8,8)..(12,11), text_room=(8,11)..(12,15),
    // d=(12,10) Right, s=(8,10) Left, g=(10,8) Up, b=(10,12) Down.
    let mut pass = dev("MSW", DeviceKind::Nmos, (10, 10));
    pass.turn = 270;
    let s_horiz = SceneInput {
        module: "pass".into(),
        ports: vec![
            port(
                "a",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(16, 10))),
            ),
            port(
                "y",
                PortDirection::Output,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(4, 10))),
            ),
            port("en", PortDirection::Input, PortRole::Clock, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![pass],
        wires: vec![
            wire("a", vec![pin("MSW", "d"), WireStep::Port("a".into())]),
            wire("y", vec![WireStep::Port("y".into()), pin("MSW", "s")]),
        ],
        labels: vec![pin_label("en", "MSW", "g"), pin_label("vss", "MSW", "b")],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s_horiz).expect("horizontal switch resolves");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::CURRENT_FLOW)),
        "horizontal switch should not emit CURRENT_FLOW: {:?}",
        res.scene.notes
    );

    // Upside-down BJTs (turn = 180) also emit CURRENT_FLOW notes, while upright
    // BJTs (turn = 0) do not.
    let mut qn = dev("QN", DeviceKind::Npn, (10, 10));
    qn.turn = 180;
    let mut qp = dev("QP", DeviceKind::Pnp, (20, 10));
    qp.turn = 180;
    let s_bjt = SceneInput {
        module: "bjt_flip".into(),
        ports: vec![
            port("vb", PortDirection::Input, PortRole::Bias, None),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![qn, qp],
        labels: vec![
            pin_label("vss", "QN", "e"),
            pin_label("vb", "QN", "b"),
            pin_label("vdd", "QN", "c"),
            pin_label("vdd", "QP", "e"),
            pin_label("vb", "QP", "b"),
            pin_label("vss", "QP", "c"),
        ],
        check_nets_rule: false,
        ..Default::default()
    };
    let bjt_res = resolve(&s_bjt).expect("upside-down BJTs resolve");
    let bjt_flow: Vec<_> = bjt_res
        .scene
        .notes
        .iter()
        .filter(|n| n.kind.as_known() == Some(StyleNoteKind::CURRENT_FLOW))
        .collect();
    // 2 upside-down BJTs + 2 wrong-direction supply/ground pins (QN.c/QP.e Down + QN.e/QP.c Up)
    assert!(
        bjt_flow.iter().any(|n| n.message.contains("BJT `QN`"))
            && bjt_flow.iter().any(|n| n.message.contains("BJT `QP`")),
        "expected BJT CURRENT_FLOW notes, got: {bjt_flow:?}"
    );
}

#[test]
fn style_note_pair_alignment_and_side_by_side_stages() {
    // 1. Misaligned pair (different rows, same flip)
    let mut m1 = dev("M1", DeviceKind::Nmos, (10, 10));
    let mut m2 = dev("M2", DeviceKind::Nmos, (24, 12)); // different row AND same flip!
    m1.flip = false;
    m2.flip = false;
    let s = SceneInput {
        module: "bad_pair".into(),
        ports: vec![
            port("a", PortDirection::Input, PortRole::Signal, None),
            port("y", PortDirection::Output, PortRole::Signal, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1, m2],
        labels: vec![
            pin_label("a", "M1", "g"),
            pin_label("a", "M2", "g"),
            pin_label("y", "M1", "d"),
            pin_label("y", "M2", "d"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
        ],
        pairs: vec![PairInput {
            a: "M1".into(),
            b: "M2".into(),
            kind: PairKind::Mirrored,
            source: None,
        }],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("valid picture");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::PAIR_ALIGNMENT))
    );

    // 2. Vertically stacked pairs with DIFFERENT vertical axes -> flagged!
    let mut s_stack = s.clone();
    s_stack.parts[1].at = GridPoint::new(24, 10);
    s_stack.parts[1].flip = true; // axis x = 17
    let m3 = dev("M3", DeviceKind::Pmos, (12, 20)); // axis x = 19 (shifted by 2!)
    let mut m4 = dev("M4", DeviceKind::Pmos, (26, 20));
    m4.flip = true;
    s_stack.parts.push(m3);
    s_stack.parts.push(m4);
    s_stack
        .ports
        .push(port("vdd", PortDirection::Inout, PortRole::Supply, None));
    s_stack.labels.extend([
        pin_label("a", "M3", "g"),
        pin_label("a", "M4", "g"),
        pin_label("y", "M3", "d"),
        pin_label("y", "M4", "d"),
        pin_label("vdd", "M3", "s"),
        pin_label("vdd", "M3", "b"),
        pin_label("vdd", "M4", "s"),
        pin_label("vdd", "M4", "b"),
    ]);
    s_stack.pairs.push(PairInput {
        a: "M3".into(),
        b: "M4".into(),
        kind: PairKind::Symmetric,
        source: None,
    });
    let res = resolve(&s_stack).expect("valid stacked picture");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::PAIR_ALIGNMENT)
                && n.message.contains("do not share one vertical axis"))
    );

    // 3. Side-by-side stages (disjoint horizontal spans) -> each keeps its own axis, NO note!
    let mut s_side = s_stack;
    s_side.parts[2].at = GridPoint::new(40, 10);
    s_side.parts[3].at = GridPoint::new(54, 10);
    let res = resolve(&s_side).expect("valid side-by-side stages");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::PAIR_ALIGNMENT)),
        "side-by-side stages must not trigger PAIR_ALIGNMENT: {:?}",
        res.scene.notes
    );
}

#[test]
fn style_note_signal_label() {
    // Labelled signal pins only 8 steps apart -> SIGNAL_LABEL note!
    let s = SceneInput {
        module: "sig_lbl".into(),
        ports: vec![
            port("a", PortDirection::Input, PortRole::Signal, None),
            port("y", PortDirection::Output, PortRole::Signal, None),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            dev("MP", DeviceKind::Pmos, (12, 6)),
            dev("MN", DeviceKind::Nmos, (12, 14)),
        ],
        wires: vec![wire("y", vec![pin("MP", "d"), pin("MN", "d")])],
        labels: vec![
            pin_label("a", "MP", "g"),
            pin_label("a", "MN", "g"),
            pt_label("y", (12, 10), None),
            pin_label("vdd", "MP", "s"),
            pin_label("vdd", "MP", "b"),
            pin_label("vss", "MN", "s"),
            pin_label("vss", "MN", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("valid");
    let sig_notes: Vec<_> = res
        .scene
        .notes
        .iter()
        .filter(|n| n.kind.as_known() == Some(StyleNoteKind::SIGNAL_LABEL))
        .collect();
    assert_eq!(sig_notes.len(), 2); // MP.g and MN.g (not vdd/vss!)
}

#[test]
fn style_note_redundant_track_flags_detour_but_not_diode() {
    // 1. Unnecessary detour on inverter gate wire: x(8), y(12), x(6) when x(8) alone passes!
    let mut s = base_inverter();
    s.wires[0] = wire(
        "a",
        vec![
            pin("MP", "g"),
            WireStep::Track(Track::X(8)),
            WireStep::Track(Track::Y(12)),
            WireStep::Track(Track::X(6)),
            pin("MN", "g"),
        ],
    );
    let res = resolve(&s).expect("detour is geometrically valid");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "expected REDUNDANT_TRACK note"
    );

    // 2. Diode connection around its own symbol (M1.d -> y(16) -> x(6) -> M1.g): NOT redundant!
    let s_diode = SceneInput {
        module: "diode_conn".into(),
        ports: vec![
            port(
                "ibias",
                PortDirection::Input,
                PortRole::Bias,
                Some(PortAt::Point(GridPoint::new(4, 16))),
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![dev("M1", DeviceKind::Nmos, (12, 10))],
        wires: vec![
            // M1.d (12, 8) Up -> y(6) -> x(6) -> M1.g (10, 10) Left!
            wire(
                "ibias",
                vec![
                    pin("M1", "d"),
                    WireStep::Track(Track::Y(6)),
                    WireStep::Track(Track::X(6)),
                    pin("M1", "g"),
                ],
            ),
            wire(
                "ibias",
                vec![
                    WireStep::Port("ibias".into()),
                    WireStep::Track(Track::X(6)),
                    WireStep::Track(Track::Y(10)),
                ],
            ),
        ],
        labels: vec![pin_label("vss", "M1", "s"), pin_label("vss", "M1", "b")],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s_diode).expect("diode connection valid");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "diode connection tracks must NOT be flagged redundant: {:?}",
        res.scene.notes
    );
}

#[test]
fn style_note_four_way_junction() {
    // Two wires of the SAME net `a` crossing at (8, 10) -> degree 4 junction!
    let mut s = base_inverter();
    s.wires[1] = wire("a", vec![WireStep::Port("a".into()), pt(10, 10)]);
    s.labels
        .push(pt_label("a", (10, 10), Some(Direction::Right)));
    let res = resolve(&s).expect("same-net crossing valid");
    assert!(res.scene.junctions.iter().any(|j| j.degree == 4));
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::FOUR_WAY_JUNCTION))
    );
}

#[test]
fn style_note_text_over_wire_and_text_overflow() {
    // 1. Wire passing through part's text bounds: MP (implicit-bulk 3t) has
    //    text_room (12,4)..(15,8); with size "2/0.5" (5 chars), text spans
    //    x = 12.28..13.63, so a wire along x=13 hits MP's text.
    let mut s = base_inverter();
    s.parts[0].size_text = "2/0.5".to_string();
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(13, 2)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(13)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    let res = resolve(&s).expect("wire through text bounds is valid (note only)");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("`MP`'s text"))
    );

    // 1b. Wire passing through the UNUSED right part of `MP`'s text_room (x=14,
    // inside text_room (12..15) while `MP`'s text ends at 12.28 + 5*0.27 = 13.63)
    // must NOT trigger TEXT_OVER_WIRE!
    let mut s_clear_room = base_inverter();
    s_clear_room.parts[0].size_text = "2/0.5".to_string();
    s_clear_room.ports[1].at = Some(PortAt::Point(GridPoint::new(14, 2)));
    s_clear_room.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(14)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    let res_clear = resolve(&s_clear_room).expect("wire clear of actual text resolves");
    assert!(
        !res_clear
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("`MP`")),
        "wire in unused portion of text_room should not trigger TEXT_OVER_WIRE: {:?}",
        res_clear.scene.notes
    );

    // 2. Label text lying over a wire: put label("y") at (14, 10) with side=Right (extends over wire (12,10)..(18,10)!).
    let mut s = base_inverter();
    s.labels
        .push(pt_label("y", (14, 10), Some(Direction::Right)));
    let res = resolve(&s).expect("label over wire is valid (note only)");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("label `y`"))
    );

    // 3. Text overflow: size_text longer than 4 grid steps (> 13 chars at 0.3 steps/char).
    let mut s = base_inverter();
    s.parts[0].size_text = "w=12.5u l=0.5u f=4 m=2".to_string(); // 22 chars * 0.3 = 6.6 > 4.0!
    let res = resolve(&s).expect("long text is valid (note only)");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)
                && n.message.contains("`MP`"))
    );

    // 4. Text overflow on `device_class`: long class name (> 13 chars) triggers TEXT_OVERFLOW!
    let mut s = base_inverter();
    s.parts[0].device_class = "high_voltage_thick_oxide".to_string(); // 24 chars * 0.3 = 7.2 > 4.0!
    let res = resolve(&s).expect("long device_class is valid (note only)");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)
                && n.message.contains("device_class")
                && n.message.contains("`MP`")),
        "expected device_class TEXT_OVERFLOW note, got: {:?}",
        res.scene.notes
    );
}

#[test]
fn error_entries_identify_the_offending_input_item() {
    let mut s = base_inverter();
    s.wires[1] = wire(
        "a",
        vec![WireStep::Port("a".into()), WireStep::Track(Track::X(7))],
    );
    let errs = resolve(&s).unwrap_err();
    assert_eq!(errs[0].entry, EntryKind::Wire(1));
}

// ===========================================================================
// Targeted regression tests for review findings
// ===========================================================================

#[test]
fn resolve_connectivity_works_without_symbols_and_on_hooks_spec_fixture() {
    // 1. Circuit-only resolution for an inverter with NO symbols, transforms,
    //    or picture checks (as used by ScriptGenerator).
    let inv_conn = ConnectivityInput {
        ports: vec![
            port(
                "a",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(0, 0))),
            ),
            port("y", PortDirection::Output, PortRole::Signal, None),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            ConnectivityPart {
                name: "MP".into(),
                pins: DeviceKind::Pmos
                    .pin_names()
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect(),
                source: None,
            },
            ConnectivityPart {
                name: "MN".into(),
                pins: DeviceKind::Nmos
                    .pin_names()
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect(),
                source: None,
            },
        ],
        wires: vec![
            wire(
                "a",
                vec![pin("MP", "g"), WireStep::Track(Track::X(0)), pin("MN", "g")],
            ),
            wire("y", vec![pin("MP", "d"), pin("MN", "d")]),
        ],
        labels: vec![
            pin_label("vdd", "MP", "s"),
            pin_label("vdd", "MP", "b"),
            pin_label("vss", "MN", "s"),
            pin_label("vss", "MN", "b"),
        ],
        absent_parts: BTreeMap::new(),
        ground_net: None,
        check_nets_rule: true,
    };

    let conn = resolve_connectivity(&inv_conn).expect("symbol-less connectivity resolves");
    assert_eq!(
        conn.pin_nets,
        vec![
            (
                "MP".to_string(),
                vec![
                    ("s".into(), "vdd".into()),
                    ("g".into(), "a".into()),
                    ("d".into(), "y".into()),
                    ("b".into(), "vdd".into()),
                ]
            ),
            (
                "MN".to_string(),
                vec![
                    ("d".into(), "y".into()),
                    ("g".into(), "a".into()),
                    ("s".into(), "vss".into()),
                    ("b".into(), "vss".into()),
                ]
            ),
        ]
    );
    assert_eq!(conn.ports.len(), 4);
    assert_eq!(
        conn.nets["y"],
        vec![PinRef::new("MP", "d"), PinRef::new("MN", "d")]
    );

    // 2. hooks_spec-style fixture: all elements at one place, no wires, labels
    //    on every pin, arbitrary child DUT pins with no symbols, single-pin
    //    probe net allowed (`check_nets_rule = false`).
    let hooks = ConnectivityInput {
        ports: vec![],
        parts: vec![
            ConnectivityPart {
                name: "DUT".into(),
                pins: vec![
                    "inp".into(),
                    "inn".into(),
                    "out".into(),
                    "vdd".into(),
                    "vss".into(),
                ],
                source: None,
            },
            ConnectivityPart {
                name: "VDD".into(),
                pins: vec!["p".into(), "n".into()],
                source: None,
            },
            ConnectivityPart {
                name: "VIN".into(),
                pins: vec!["p".into(), "n".into()],
                source: None,
            },
        ],
        wires: vec![],
        labels: vec![
            pin_label("in_sig", "DUT", "inp"),
            pin_label("out_probe", "DUT", "inn"),
            pin_label("out_probe", "DUT", "out"),
            pin_label("vdd", "DUT", "vdd"),
            pin_label("gnd", "DUT", "vss"),
            pin_label("vdd", "VDD", "p"),
            pin_label("gnd", "VDD", "n"),
            pin_label("in_sig", "VIN", "p"),
            pin_label("gnd", "VIN", "n"),
        ],
        absent_parts: BTreeMap::new(),
        ground_net: Some("gnd".into()),
        check_nets_rule: false,
    };
    let hooks_conn = resolve_connectivity(&hooks).expect("hooks_spec connectivity resolves");
    assert_eq!(hooks_conn.pin_nets[0].0, "DUT");
    assert_eq!(
        hooks_conn.pin_nets[0].1[2],
        ("out".into(), "out_probe".into())
    );
    assert!(hooks_conn.nets.contains_key("gnd"));

    // 3. Statement refusals (pin on 0 nets) still apply in resolve_connectivity.
    let mut bad = hooks;
    bad.labels.pop();
    let errs = resolve_connectivity(&bad).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("on no net")));
}

#[test]
fn refuses_i32_overflow_placements_cleanly() {
    // Part at i32::MAX overflows its symbol box cleanly into GeometryError.
    let mut s = base_inverter();
    s.parts[0].at = GridPoint::new(i32::MAX, 6);
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("overflows i32")),
        "expected i32 overflow error, got: {errs:?}"
    );

    // Port flag at (i32::MAX, 10) facing Right overflows flag box cleanly into GeometryError.
    let mut s = base_inverter();
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(i32::MAX, 10)));
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("overflows i32")),
        "expected flag i32 overflow error, got: {errs:?}"
    );
}

#[test]
fn refuses_self_loop_wire_satisfying_its_own_loose_ends() {
    // Closed floating wire loop `[(10,10), x(15), y(15), x(10), (10,10)]` with
    // `check_nets_rule = false` must NOT satisfy its own loose-end checks!
    let s = SceneInput {
        module: "self_loop".into(),
        ports: vec![],
        parts: vec![],
        wires: vec![wire(
            "loop_net",
            vec![
                pt(10, 10),
                WireStep::Track(Track::X(15)),
                WireStep::Track(Track::Y(15)),
                WireStep::Track(Track::X(10)),
                pt(10, 10),
            ],
        )],
        labels: vec![],
        check_nets_rule: false,
        ..Default::default()
    };
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("loose end")),
        "expected self-loop wire to be refused as loose end, got: {errs:?}"
    );
}

#[test]
fn refuses_reserved_symbol_id_prefixes_and_collisions() {
    let inv_sym = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
        ],
        r#"<polygon points="-2,-2 -2,2 2,0"/>"#,
        Some(&["a", "y"]),
    )
    .unwrap();

    // Instance setting `symbol_id = "flag:input"` MUST be refused!
    let s = SceneInput {
        module: "bad_sym_id".into(),
        ports: vec![
            port(
                "a",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(4, 10))),
            ),
            port(
                "y",
                PortDirection::Output,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(20, 10))),
            ),
        ],
        parts: vec![PartInput {
            name: "U1".into(),
            kind: PartKind::Instance,
            symbol_id: Some("flag:input".into()),
            symbol: Some(inv_sym.clone()),
            expected_ports: Some(vec!["a".into(), "y".into()]),
            at: GridPoint::new(12, 10),
            flip: false,
            turn: 0,
            device_class: String::new(),
            size_text: String::new(),
            size_formula: String::new(),
            child_module: "inv".into(),
            doc: String::new(),
            source: None,
        }],
        wires: vec![
            wire("a", vec![WireStep::Port("a".into()), pin("U1", "a")]),
            wire("y", vec![pin("U1", "y"), WireStep::Port("y".into())]),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("reserved symbol id `flag:input`")),
        "expected reserved flag: symbol_id refusal, got: {errs:?}"
    );

    // Instance setting `symbol_id = "device:nmos"` MUST also be refused!
    let mut s_dev = s;
    s_dev.parts[0].symbol_id = Some("device:nmos".into());
    let errs = resolve(&s_dev).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("reserved symbol id `device:nmos`")),
        "expected reserved device: symbol_id refusal, got: {errs:?}"
    );
}

#[test]
fn style_note_redundant_track_flags_three_track_detour() {
    // Facing pins `(10, 10)` Right (M1 flipped gate) and `(30, 10)` Left (M2 gate)
    // with a 3-track detour `[x(14), y(14), x(26)]` that can be dropped altogether!
    let mut m1 = dev("M1", DeviceKind::Nmos, (8, 10));
    m1.flip = true; // box (7,8)..(10,12), text (3,8)..(7,12), g=(10,10) Right
    let m2 = dev("M2", DeviceKind::Nmos, (32, 10)); // box (30,8)..(33,12), text (33,8)..(37,12), g=(30,10) Left
    let s = SceneInput {
        module: "detour3".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1, m2],
        wires: vec![wire(
            "sig",
            vec![
                pin("M1", "g"),
                WireStep::Track(Track::X(14)),
                WireStep::Track(Track::Y(14)),
                WireStep::Track(Track::X(26)),
                pin("M2", "g"),
            ],
        )],
        labels: vec![
            pin_label("vdd", "M1", "d"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vdd", "M2", "d"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("3-track detour is geometrically valid");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "expected 3-track detour to trigger REDUNDANT_TRACK, got: {:?}",
        res.scene.notes
    );
}

#[test]
fn style_note_pair_alignment_ignores_same_row_interleaved_pairs() {
    // Two interleaved pairs on the SAME row (`y = 10`):
    // Pair 1: (M1 at x=10, M2 at x=34) -> axis x = 22
    // Pair 2: (M3 at x=20, M4 at x=44) -> axis x = 32
    // Horizontal spans overlap ([8..36] and [18..46]), but `row_a == row_b` so
    // they are NOT vertically stacked -> NO PAIR_ALIGNMENT note!
    let m1 = dev("M1", DeviceKind::Nmos, (10, 10));
    let mut m2 = dev("M2", DeviceKind::Nmos, (34, 10));
    m2.flip = true;
    let m3 = dev("M3", DeviceKind::Nmos, (20, 10));
    let mut m4 = dev("M4", DeviceKind::Nmos, (44, 10));
    m4.flip = true;

    let s = SceneInput {
        module: "interleaved".into(),
        ports: vec![
            port("a", PortDirection::Input, PortRole::Signal, None),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1, m2, m3, m4],
        labels: vec![
            pin_label("a", "M1", "g"),
            pin_label("a", "M2", "g"),
            pin_label("a", "M3", "g"),
            pin_label("a", "M4", "g"),
            pin_label("vdd", "M1", "d"),
            pin_label("vdd", "M2", "d"),
            pin_label("vdd", "M3", "d"),
            pin_label("vdd", "M4", "d"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
            pin_label("vss", "M3", "s"),
            pin_label("vss", "M3", "b"),
            pin_label("vss", "M4", "s"),
            pin_label("vss", "M4", "b"),
        ],
        pairs: vec![
            PairInput {
                a: "M1".into(),
                b: "M2".into(),
                kind: PairKind::Mirrored,
                source: None,
            },
            PairInput {
                a: "M3".into(),
                b: "M4".into(),
                kind: PairKind::Mirrored,
                source: None,
            },
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("same-row interleaved pairs resolve");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::PAIR_ALIGNMENT)),
        "interleaved pairs on the same row must not trigger PAIR_ALIGNMENT: {:?}",
        res.scene.notes
    );
}

#[test]
fn style_note_signal_label_respects_intervening_obstacle_box() {
    // Two signal pins on net `sig` whose raw Manhattan distance is 10 (<= 12),
    // but a wide intervening obstacle box forces any clear orthogonal route to
    // detour > 12 steps -> NO false-positive SIGNAL_LABEL note!
    let blocker_sym = drawn(
        GridPoint::new(-8, -1),
        GridPoint::new(8, 1),
        &[SymbolPinSpec::new("p", GridPoint::new(-8, 0), "left")],
        r#"<rect x="-8" y="-1" width="16" height="2"/>"#,
        None,
    )
    .unwrap();

    // M1 at (14, 6): box (12,4)..(15,8), M1.d=(14,4) Up, M1.s=(14,8) Down.
    // Blocker U1 at (14, 12): box (6,11)..(22,13), text_room (6,9)..(22,11).
    // M2 at (14, 18): box (12,16)..(15,20), M2.d=(14,16) Up.
    // M1.s (14,8) to M2.d (14,16): raw Manhattan = 8 <= 12!
    // Clear route around U1 (x=5 or x=23): 1(down to 9) + 9(left to 5) + 6(down to 15) + 9(right to 14) + 1(down to 16) = 26 > 12!
    let s = SceneInput {
        module: "blocked_sig".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![
            dev("M1", DeviceKind::Nmos, (14, 6)),
            PartInput {
                name: "U1".into(),
                kind: PartKind::Instance,
                symbol_id: Some("module:wall".into()),
                symbol: Some(blocker_sym),
                expected_ports: None,
                at: GridPoint::new(14, 12),
                flip: false,
                turn: 0,
                device_class: String::new(),
                size_text: String::new(),
                size_formula: String::new(),
                child_module: "wall".into(),
                doc: String::new(),
                source: None,
            },
            dev("M2", DeviceKind::Nmos, (14, 18)),
        ],
        labels: vec![
            pin_label("sig", "M1", "s"),
            pin_label("sig", "M2", "d"),
            pin_label("vdd", "M1", "d"),
            pin_label("vdd", "M1", "g"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "U1", "p"),
            pin_label("vdd", "M2", "g"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("blocked signal label fixture resolves");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::SIGNAL_LABEL)),
        "intervening obstacle box making clear route > 12 steps must suppress SIGNAL_LABEL: {:?}",
        res.scene.notes
    );
}

#[test]
fn instance_expected_ports_validated_and_resolve_wire_places_independent() {
    // 1. Instance with `expected_ports` mismatch is refused in `resolve`.
    let inv_sym = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
        ],
        r#"<polygon points="-2,-2 -2,2 2,0"/>"#,
        None,
    )
    .unwrap();

    let s = SceneInput {
        module: "port_mismatch".into(),
        ports: vec![
            port("a", PortDirection::Input, PortRole::Signal, None),
            port("y", PortDirection::Output, PortRole::Signal, None),
        ],
        parts: vec![PartInput {
            name: "U1".into(),
            kind: PartKind::Instance,
            symbol_id: Some("module:inv".into()),
            symbol: Some(inv_sym),
            expected_ports: Some(vec!["a".into(), "y".into(), "en".into()]), // symbol lacks `en`!
            at: GridPoint::new(10, 10),
            flip: false,
            turn: 0,
            device_class: String::new(),
            size_text: String::new(),
            size_formula: String::new(),
            child_module: "inv".into(),
            doc: String::new(),
            source: None,
        }],
        labels: vec![pin_label("a", "U1", "a"), pin_label("y", "U1", "y")],
        check_nets_rule: true,
        ..Default::default()
    };
    let errs = resolve(&s).unwrap_err();
    assert!(
        errs.iter().any(|e| e.message.contains("missing port `en`")),
        "expected missing expected_port error, got: {errs:?}"
    );

    // 2. `resolve_wire_places` resolves each wire independently even when
    //    another wire fails chaining or a wire violates a picture check!
    let mut inv = base_inverter();
    // Wire 0: valid MP.g -> x(8) -> MN.g
    // Wire 1: broken chaining (parallel consecutive tracks!)
    inv.wires[1] = wire(
        "a",
        vec![
            WireStep::Port("a".into()),
            WireStep::Track(Track::X(6)),
            WireStep::Track(Track::X(8)),
        ],
    );
    // Wire 3: valid chaining, but cuts through MP's symbol box (fails picture check in `resolve`!)
    inv.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::Y(7)),
            WireStep::Track(Track::X(12)),
        ],
    );
    assert!(resolve(&inv).is_err());

    let places = part_places(&inv.parts).expect("part_places succeeds");
    let wire_places = resolve_wire_places(&places, &inv.ports, &inv.wires);
    assert_eq!(wire_places.len(), 4);
    assert_eq!(
        wire_places[0].result.as_ref().unwrap(),
        &vec![
            GridPoint::new(10, 6),
            GridPoint::new(8, 6),
            GridPoint::new(8, 14),
            GridPoint::new(10, 14),
        ]
    );
    assert!(wire_places[1].result.is_err());
    assert!(wire_places[2].result.is_ok());
    assert_eq!(
        wire_places[3].result.as_ref().unwrap(),
        &vec![
            GridPoint::new(18, 10),
            GridPoint::new(18, 7),
            GridPoint::new(12, 7),
        ]
    );
}

#[test]
fn perpendicular_endpoint_to_endpoint_corner_emits_no_junction_dot() {
    // Two wires of net `a` meeting perpendicularly endpoint-to-endpoint at
    // `(8, 10)`: horizontal `(4, 10)..(8, 10)` and vertical `(8, 10)..(8, 14)`
    // (degree 2 corner) MUST NOT emit a junction dot!
    let mut s = base_inverter();
    // Connect MP.g directly to (8, 6)..(8, 10)? Better: route MP.g -> x(6) -> y(10) -> (8, 10)
    // and wire 2 from (8, 10) -> MN.g (10, 14) via x(8):
    // Actually simplest: M1 at (12, 14) with M1.g=(10,14) Left, flag `a` at (4, 10).
    // Wire 1: flag `a` (4, 10) -> (8, 10) (horizontal, ends at (8, 10)).
    // Wire 2: (8, 10) -> x(8) -> MN.g (10, 14) (vertical downward from (8, 10), then right to (10, 14)).
    // At (8, 10): only Left (wire 1) and Down (wire 2) -> perpendicular degree-2 corner!
    s.parts.remove(0); // keep MN only
    s.ports.remove(2); // remove vdd
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(18, 10)));
    s.wires = vec![
        wire("a", vec![WireStep::Port("a".into()), pt(8, 10)]),
        wire(
            "a",
            vec![pt(8, 10), WireStep::Track(Track::X(8)), pin("MN", "g")],
        ),
        wire("y", vec![pin("MN", "d"), WireStep::Port("y".into())]),
    ];
    s.labels = vec![pin_label("vss", "MN", "s"), pin_label("vss", "MN", "b")];
    let res = resolve(&s).expect("perpendicular degree-2 corner resolves");
    assert!(
        res.scene.junctions.is_empty(),
        "perpendicular endpoint-to-endpoint corner at (8, 10) must not emit a junction dot: {:?}",
        res.scene.junctions
    );
}

#[test]
fn resolve_connectivity_refuses_wire_starting_on_track() {
    let conn = ConnectivityInput {
        ports: vec![port("sig", PortDirection::Input, PortRole::Signal, None)],
        parts: vec![ConnectivityPart {
            name: "DUT".into(),
            pins: vec!["p".into()],
            source: None,
        }],
        wires: vec![wire(
            "sig",
            vec![WireStep::Track(Track::X(1)), pin("DUT", "p")],
        )],
        labels: vec![],
        check_nets_rule: false,
        ..Default::default()
    };
    let errs = resolve_connectivity(&conn).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot start on track")),
        "expected start-on-track refusal, got: {errs:?}"
    );
    // And DUT.p must NOT have been silently bound by the malformed wire.
    assert!(
        errs.iter()
            .any(|e| e.message.contains("connection `p` of `DUT` is on no net")),
        "malformed start-on-track wire must not bind DUT.p: {errs:?}"
    );
}

#[test]
fn style_note_signal_label_respects_foreign_wire_obstacle() {
    // Facing signal pins at `(10, 10)` Right (M1 flipped gate) and `(22, 10)`
    // Left (M2 gate) are 12 steps apart, with a foreign-net horizontal wire
    // running from `(14, 10)` to `(18, 10)` directly between them. Any legal
    // wire avoiding the foreign wire is at least 14 > 12 steps long, so
    // `SIGNAL_LABEL` must stay silent.
    let mut m1 = dev("M1", DeviceKind::Nmos, (8, 10));
    m1.flip = true; // box (7,8)..(10,12), g=(10,10) Right
    let m2 = dev("M2", DeviceKind::Nmos, (24, 10)); // box (22,8)..(25,12), g=(22,10) Left
    // Foreign wire runs between M3.d (14, 18) -> y(10) -> M4.d (18, 18) -> actually
    // place M3 at (14, 22) and M4 at (18, 22) with drains at (14, 20) and (18, 20)?
    // Check text rooms: M3 text (15,20)..(19,24) would overlap M4! Space M3 at (14, 22)
    // flipped (box (13,20)..(16,24), text (9,20)..(13,24), d=(14,20) Up) and M4 at (18, 22)
    // (box (16,20)..(19,24) touches x=16 -> put M4 at (19, 22), box (17,20)..(20,24), d=(19,20) Up).
    // Wire for `other` goes M3.d (14,20) -> y(10) -> M4.d (19,20): horizontal stretch
    // `(14, 10)..(19, 10)` blocks y=10 cleanly!
    let mut m3 = dev("M3", DeviceKind::Nmos, (14, 22));
    m3.flip = true;
    let m4 = dev("M4", DeviceKind::Nmos, (19, 22));
    let s = SceneInput {
        module: "foreign_block".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1, m2, m3, m4],
        wires: vec![wire(
            "other",
            vec![
                pin("M3", "d"),
                WireStep::Track(Track::Y(10)),
                pin("M4", "d"),
            ],
        )],
        labels: vec![
            pin_label("sig", "M1", "g"),
            pin_label("sig", "M2", "g"),
            pin_label("vdd", "M1", "d"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vdd", "M2", "d"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
            pin_label("vdd", "M3", "g"),
            pin_label("vss", "M3", "s"),
            pin_label("vss", "M3", "b"),
            pin_label("vdd", "M4", "g"),
            pin_label("vss", "M4", "s"),
            pin_label("vss", "M4", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("scene with foreign wire between labelled pins resolves");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::SIGNAL_LABEL)),
        "SIGNAL_LABEL must not recommend a route blocked by a foreign wire: {:?}",
        res.scene.notes
    );
}

#[test]
fn style_note_text_per_line_bounds_and_padded_overflow_agree() {
    // 1. A wire crossing empty space beside a short line (not hitting the
    //    wider line below it) must NOT trigger TEXT_OVER_WIRE.
    //    MP (implicit-bulk 3t) at (12, 6): box (10,4)..(12,8), text_room (12,4)..(15,8).
    //    3 visible lines (non-core class "lvt"):
    //      name="MP"          (y = 5.145..5.695, x = 12.28..12.82)
    //      class="lvt"        (y = 5.725..6.275, x = 12.28..13.09)
    //      size="1234567890"  (y = 6.305..6.855, x = 12.28..14.98)
    //    A wire entering horizontally at y=6 to x=14 and turning up to y=2 passes
    //    inside the combined envelope (x=12.28..14.98, y=5.145..6.855) beside "MP"
    //    and "lvt" while staying above "1234567890", so per-line bounds must NOT flag it!
    let mut s = base_inverter();
    s.parts[0].device_class = "lvt".to_string();
    s.parts[0].size_text = "1234567890".to_string(); // 10 chars: 0.28 + 2.70 = 2.98 <= 3.0
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(22, 6)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(14)),
            WireStep::Track(Track::Y(2)),
            WireStep::Track(Track::X(6)),
            WireStep::Track(Track::Y(9)),
            WireStep::Track(Track::X(12)),
        ],
    );
    let res = resolve(&s).expect("wire beside short text line resolves");
    assert!(
        !res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("`MP`")),
        "wire crossing empty space beside short line `MP` must not trigger TEXT_OVER_WIRE: {:?}",
        res.scene.notes
    );

    // 2. Padded overflow boundaries:
    //    - In a 3-step implicit-bulk room: 10 chars (`0.28 + 2.70 = 2.98 <= 3.0`) fits,
    //      11 chars (`0.28 + 2.97 = 3.25 > 3.0`) triggers TEXT_OVERFLOW.
    //    - In a 4-step 4-terminal room: 13 chars (`0.28 + 3.51 = 3.79 <= 4.0`) fits,
    //      14 chars (`0.28 + 3.78 = 4.06 > 4.0`) triggers TEXT_OVERFLOW.
    let mut s2_3t_ok = base_inverter();
    s2_3t_ok.parts[0].size_text = "6.25/5 ×16".to_string();
    assert_eq!(s2_3t_ok.parts[0].size_text.chars().count(), 10);
    let res2_3t_ok = resolve(&s2_3t_ok).expect("10-char size fits 3-step room");
    assert!(
        !res2_3t_ok
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)),
        "10-char size (2.98 <= 3.0) must fit 3-step room: {:?}",
        res2_3t_ok.scene.notes
    );

    let mut s2_3t_over = base_inverter();
    s2_3t_over.parts[0].device_class = "elevenchars".to_string();
    assert_eq!(s2_3t_over.parts[0].device_class.len(), 11);
    let res2_3t_over = resolve(&s2_3t_over).expect("11-char class is valid (note only)");
    assert!(
        res2_3t_over
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)
                && n.message.contains("device_class")
                && n.message.contains("`MP`")),
        "11-char class in 3-step room (3.25 > 3.0) must trigger TEXT_OVERFLOW: {:?}",
        res2_3t_over.scene.notes
    );

    let mut s2_4t = base_inverter();
    s2_4t.ports.push(PortInput {
        name: "vdd2".into(),
        direction: PortDirection::Inout,
        role: PortRole::Supply,
        at: None,
        no_connect: true,
        source: None,
    });
    s2_4t.parts[0].device_class = "thirteenchars".to_string();
    let res2_4t_ok = resolve(&s2_4t).expect("13-char class fits 4-step room");
    assert!(
        !res2_4t_ok
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)),
        "13-char class in 4-step room (3.79 <= 4.0) must fit: {:?}",
        res2_4t_ok.scene.notes
    );
    s2_4t.parts[0].device_class = "fourteen_chars".to_string();
    assert_eq!(s2_4t.parts[0].device_class.len(), 14);
    let res2_4t_over = resolve(&s2_4t).expect("14-char class is valid (note only)");
    assert!(
        res2_4t_over
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)
                && n.message.contains("device_class")
                && n.message.contains("`MP`")),
        "14-char class in 4-step room (4.06 > 4.0) must trigger TEXT_OVERFLOW: {:?}",
        res2_4t_over.scene.notes
    );

    // 3. When a 4-terminal MOSFET has a bulk `vdd` elbow at (13, 6) (e.g.
    //    multi-supply circuit), `layout_part_text` shifts `MP`'s text into the
    //    lower half of its text room (y=6.35..7.95). A wire crossing y=7
    //    through that shifted text MUST trigger TEXT_OVER_WIRE!
    let mut s3 = base_inverter();
    s3.ports.push(PortInput {
        name: "vdd2".into(),
        direction: PortDirection::Inout,
        role: PortRole::Supply,
        at: None,
        no_connect: true,
        source: None,
    });
    s3.parts[0].size_text = "1234567890".to_string();
    s3.ports[1].at = Some(PortAt::Point(GridPoint::new(22, 7)));
    s3.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(15)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    let res3 = resolve(&s3).expect("wire through shifted text resolves");
    assert!(
        res3.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("`MP`'s text")),
        "wire crossing shifted bulk-avoidance text at y=7 must trigger TEXT_OVER_WIRE: {:?}",
        res3.scene.notes
    );

    // 4. An upward net label is drawn centered at `ay - 0.44` (y = ay - 0.715..ay - 0.165),
    //    so a horizontal wire one full grid step above (`ay - 1`) clears it and
    //    must NOT trigger TEXT_OVER_WIRE.
    let mut s4 = base_inverter();
    s4.labels.push(pt_label("y", (15, 10), Some(Direction::Up)));
    s4.ports[1].at = Some(PortAt::Point(GridPoint::new(18, 9)));
    s4.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(13)),
            WireStep::Track(Track::Y(10)),
            WireStep::Track(Track::X(12)),
        ],
    );
    // Stub along y=10 from (13, 10) to the Up label at (15, 10), directly under
    // the horizontal y=9 wire `(13, 9)..(18, 9)`.
    s4.wires.push(wire(
        "y",
        vec![
            WireStep::Point(GridPoint::new(13, 10)),
            WireStep::Point(GridPoint::new(15, 10)),
        ],
    ));
    let res4 = resolve(&s4).expect("wire one grid step above Up net label resolves");
    assert!(
        !res4
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("label `y`")),
        "wire one grid step above Up net label clears drawn text and must not trigger TEXT_OVER_WIRE: {:?}",
        res4.scene.notes
    );

    // 5. An upward crossing bridge arch on horizontal wire `ggggggg` `(2,5)..(8,5)`
    //    over vertical wire `v` `(5,2)..(5,8)` rises into `y = 4.76..5.0`,
    //    overlapping an upward `ggggggg` label at `(6,5)` (`x = 5.055..6.945`,
    //    `y = 4.285..4.835`) and MUST trigger TEXT_OVER_WIRE; placing the same
    //    label Down clears the upward arch and must NOT trigger TEXT_OVER_WIRE.
    let make_bridge_scene = |side: Direction| SceneInput {
        module: "bridge_label".into(),
        ports: vec![],
        parts: vec![],
        wires: vec![
            wire(
                "ggggggg",
                vec![
                    WireStep::Point(GridPoint::new(2, 5)),
                    WireStep::Point(GridPoint::new(8, 5)),
                ],
            ),
            wire(
                "v",
                vec![
                    WireStep::Point(GridPoint::new(5, 2)),
                    WireStep::Point(GridPoint::new(5, 8)),
                ],
            ),
        ],
        labels: vec![
            pt_label("ggggggg", (2, 5), Some(Direction::Left)),
            pt_label("ggggggg", (8, 5), Some(Direction::Right)),
            pt_label("v", (5, 2), Some(Direction::Up)),
            pt_label("v", (5, 8), Some(Direction::Down)),
            pt_label("ggggggg", (6, 5), Some(side)),
        ],
        check_nets_rule: false,
        ..Default::default()
    };
    let res_up = resolve(&make_bridge_scene(Direction::Up)).expect("upward bridge scene resolves");
    assert!(
        res_up
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("label `ggggggg` at (6, 5)")),
        "upward label clipped by crossing bridge must trigger TEXT_OVER_WIRE: {:?}",
        res_up.scene.notes
    );
    let res_down =
        resolve(&make_bridge_scene(Direction::Down)).expect("downward bridge scene resolves");
    assert!(
        !res_down
            .scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)
                && n.message.contains("label `ggggggg` at (6, 5)")),
        "downward label below upward crossing bridge must NOT trigger TEXT_OVER_WIRE: {:?}",
        res_down.scene.notes
    );
}

#[test]
fn style_note_redundant_track_detects_pair_and_boundary_single_in_256_track_wire() {
    // 1. A 256-track staircase where full-track removal and both boundary
    //    single-track removals are blocked (by a label on y=266 and a blocker
    //    MOSFET at y=10), so ONLY an interior adjacent-pair removal (`len = 2`)
    //    succeeds!
    let mut m1 = dev("M1", DeviceKind::Nmos, (8, 10));
    m1.flip = true; // g=(10, 10) Right
    let m2 = dev("M2", DeviceKind::Nmos, (598, 272)); // d=(598, 270) Up
    // Blocker right on y=10 past x=14 so full-track removal `(10,10)->(598,10)->(598,270)`
    // AND dropping the first track `x(14)` both hit `MB`'s box!
    let mb = dev("MB", DeviceKind::Nmos, (20, 10)); // box (18,8)..(21,12) blocks y=10 at x=18..21!
    let mut steps = vec![pin("M1", "g")];
    for i in 0..128 {
        steps.push(WireStep::Track(Track::X(14 + 2 * i)));
        steps.push(WireStep::Track(Track::Y(12 + 2 * i)));
    }
    assert_eq!(steps.len() - 1, 256);
    steps.push(pin("M2", "d"));

    // Label on the last horizontal run (x=300, y=266) so dropping the last
    // track `y(266)` fails label-on-wire! Leaving ONLY interior pair drops valid!
    let s = SceneInput {
        module: "staircase256_pair".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1.clone(), m2.clone(), mb],
        wires: vec![wire("sig", steps.clone())],
        labels: vec![
            pt_label("sig", (300, 266), None),
            pin_label("vdd", "M1", "d"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("vdd", "M2", "g"),
            pin_label("vss", "M2", "s"),
            pin_label("vss", "M2", "b"),
            pin_label("vdd", "MB", "d"),
            pin_label("vdd", "MB", "g"),
            pin_label("vss", "MB", "s"),
            pin_label("vss", "MB", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&s).expect("256-track pair-only staircase resolves");
    assert!(
        res.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "256-track staircase requiring interior pair removal must flag REDUNDANT_TRACK: {:?}",
        res.scene.notes
    );

    // 2. A 256-track staircase with a label on EVERY horizontal run (y = 12,
    //    14, ..., 266) so NO interior pair removal and NO full removal can keep
    //    all labels on the wire — ONLY dropping the first boundary track `x(14)`
    //    (starting from a free point on y=12, or a vertical pin `M1.s` at
    //    `(14, 6)` -> wait: `M1.s` at `(12, 10)` Down -> `y(12)` -> `x(14)` -> ...
    //    Wait: `port("sig")` at `(14, 10)` -> `x(14)` -> `y(12)` -> `x(16)` -> ...
    //    where `(14, 10)` is ON `x(14)`! If `port("sig")` is at `(14, 10)`:
    //    with `x(14)` it runs (14,10)->(14,12)->(16,12)->...;
    //    dropping `x(14)` gives `[port("sig"), y(12), x(16), ...]`: `(14,10)` is
    //    NOT on `y(12)` so it takes crossing vertical `x=14` to `(14,12)` ->
    //    IDENTICAL wire with one fewer track!). Every interior pair drop moves a
    //    horizontal run off its label, so ONLY boundary single drop `x(14)` works!
    let mut b_steps = vec![WireStep::Port("sig".into())];
    let mut b_labels = vec![
        pin_label("vdd", "M2", "g"),
        pin_label("vss", "M2", "s"),
        pin_label("vss", "M2", "b"),
    ];
    for i in 0..128 {
        let x = 14 + 2 * i;
        let y = 12 + 2 * i;
        b_steps.push(WireStep::Track(Track::X(x)));
        b_steps.push(WireStep::Track(Track::Y(y)));
        // Place a label at the midpoint `(x + 1, y)` of every horizontal run!
        b_labels.push(pt_label("sig", (x + 1, y), None));
    }
    assert_eq!(b_steps.len() - 1, 256);
    b_steps.push(pin("M2", "d"));

    let s2 = SceneInput {
        module: "staircase256_boundary".into(),
        ports: vec![
            port(
                "sig",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(14, 10))),
            ),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m2],
        wires: vec![wire("sig", b_steps)],
        labels: b_labels,
        check_nets_rule: true,
        ..Default::default()
    };
    let res2 = resolve(&s2).expect("256-track boundary-single staircase resolves");
    assert!(
        res2.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "256-track staircase with only boundary first-track removal legal must flag REDUNDANT_TRACK: {:?}",
        res2.scene.notes
    );

    // 3. A 256-track staircase labeled on every horizontal run EXCEPT the last
    //    (y = 12, 14, ..., 264, leaving y = 266 unlabelled), with blocker `MB`
    //    blocking full-track and first-track drops: ONLY dropping the final
    //    adjacent pair `(x(268), y(266))` (the 255th pair) passes every check.
    let mut last_pair_labels = vec![
        pin_label("vdd", "M1", "d"),
        pin_label("vss", "M1", "s"),
        pin_label("vss", "M1", "b"),
        pin_label("vdd", "M2", "g"),
        pin_label("vss", "M2", "s"),
        pin_label("vss", "M2", "b"),
        pin_label("vdd", "MB", "d"),
        pin_label("vdd", "MB", "g"),
        pin_label("vss", "MB", "s"),
        pin_label("vss", "MB", "b"),
    ];
    for i in 0..127 {
        let x = 14 + 2 * i;
        let y = 12 + 2 * i;
        last_pair_labels.push(pt_label("sig", (x + 1, y), None));
    }
    let mb3 = dev("MB", DeviceKind::Nmos, (20, 10));
    let s3 = SceneInput {
        module: "staircase256_final_pair".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![m1, s.parts[1].clone(), mb3],
        wires: vec![wire("sig", steps)],
        labels: last_pair_labels,
        check_nets_rule: true,
        ..Default::default()
    };
    let res3 = resolve(&s3).expect("256-track final-pair-only staircase resolves");
    assert!(
        res3.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::REDUNDANT_TRACK)),
        "256-track staircase where only the final pair (x(268), y(266)) is droppable must flag REDUNDANT_TRACK: {:?}",
        res3.scene.notes
    );
}

#[test]
fn implicit_default_rail_bulk_rules_legend_and_exceptions() {
    // 1. Single supply + single ground: both MOSFETs hide their default-rail
    //    bulk into compact 3-terminal symbols, omit bulk labels from Scene,
    //    keep `b` pins & nets intact, and match `scene_part_places`.
    let mut s = base_inverter();
    s.sizes_in_um = true;
    let res = resolve(&s).expect("implicit-bulk inverter resolves");
    assert!(
        res.scene.notes.is_empty(),
        "got notes: {:?}",
        res.scene.notes
    );
    assert_eq!(res.scene.parts[0].symbol_id, "device:pmos_3t");
    assert_eq!(res.scene.parts[1].symbol_id, "device:nmos_3t");
    assert_eq!(
        GridBox::from_proto(res.scene.parts[0].r#box.as_option().unwrap()),
        GridBox::new(10, 4, 12, 8)
    );
    assert_eq!(
        GridBox::from_proto(res.scene.parts[0].text_room.as_option().unwrap()),
        GridBox::new(12, 4, 15, 8)
    );
    assert_eq!(res.scene.labels.len(), 2);
    assert_eq!(
        res.scene.legend,
        vec!["Bulk: PMOS = vdd, NMOS = vss", "W/L in µm",]
    );

    let places = scene_part_places(
        &s.ports,
        &s.parts,
        &s.wires,
        &s.labels,
        s.ground_net.as_deref(),
    )
    .expect("scene_part_places succeeds");
    assert_eq!(places[0].symbol_id, "device:pmos_3t");
    assert_eq!(places[0].box_world, GridBox::new(10, 4, 12, 8));
    assert_eq!(places[0].text_room_world, GridBox::new(12, 4, 15, 8));

    // 2. Facing-back 3-terminal pair packs tightly at Δx = 8 with zero
    //    clearance errors (M1 text_room 10..13, M2 text_room 15..18 -> gap 2).
    let mut m1 = dev("M1", DeviceKind::Nmos, (10, 10));
    m1.size_text = "2/0.5".into();
    let mut m2 = dev("M2", DeviceKind::Nmos, (18, 10));
    m2.flip = true;
    m2.size_text = "2/0.5".into();
    let pair_scene = SceneInput {
        module: "tight_pair".into(),
        ports: vec![
            port("vss", PortDirection::Inout, PortRole::Ground, None),
            port("d1", PortDirection::Output, PortRole::Signal, None),
            port("d2", PortDirection::Output, PortRole::Signal, None),
            port("g1", PortDirection::Input, PortRole::Signal, None),
            port("g2", PortDirection::Input, PortRole::Signal, None),
        ],
        parts: vec![m1, m2],
        wires: vec![wire(
            "vss",
            vec![
                pin("M1", "s"),
                WireStep::Track(Track::Y(14)),
                pin("M2", "s"),
            ],
        )],
        labels: vec![
            pt_label("vss", (14, 14), None),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "b"),
            pin_label("d1", "M1", "d"),
            pin_label("d2", "M2", "d"),
            pin_label("g1", "M1", "g"),
            pin_label("g2", "M2", "g"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let pair_res = resolve(&pair_scene).expect("facing-back 3t pair at Δx=8 resolves cleanly");
    assert_eq!(pair_res.scene.legend, vec!["Bulk: NMOS = vss"]);

    // 3. Portless bench fixture with `ground_net: Some("gnd")` hides NMOS bulk
    //    and reports NMOS-only legend.
    let mut bench_nmos = dev("M1", DeviceKind::Nmos, (10, 10));
    bench_nmos.size_text = "2/0.5".into();
    let bench_scene = SceneInput {
        module: "bench".into(),
        parts: vec![bench_nmos],
        labels: vec![
            pin_label("d_net", "M1", "d"),
            pin_label("g_net", "M1", "g"),
            pin_label("gnd", "M1", "s"),
            pin_label("gnd", "M1", "b"),
        ],
        ground_net: Some("gnd".into()),
        check_nets_rule: false,
        ..Default::default()
    };
    let bench_res = resolve(&bench_scene).expect("bench ground_net implicit bulk resolves");
    assert_eq!(bench_res.scene.parts[0].symbol_id, "device:nmos_3t");
    assert_eq!(bench_res.scene.legend, vec!["Bulk: NMOS = gnd"]);

    // 4. Two supply ports -> PMOS stays 4-terminal (bulk elbow kept), while
    //    single-ground NMOS stays 3-terminal. No NMOS draws an explicit bulk,
    //    so `(unless drawn)` is omitted.
    let mut two_sup = base_inverter();
    two_sup.ports.push(PortInput {
        name: "vdd_io".into(),
        direction: PortDirection::Inout,
        role: PortRole::Supply,
        at: None,
        no_connect: true,
        source: None,
    });
    let res_two_sup = resolve(&two_sup).expect("two-supply inverter resolves");
    assert_eq!(res_two_sup.scene.parts[0].symbol_id, "device:pmos");
    assert_eq!(res_two_sup.scene.parts[1].symbol_id, "device:nmos_3t");
    assert_eq!(res_two_sup.scene.labels.len(), 3);
    assert_eq!(res_two_sup.scene.legend, vec!["Bulk: NMOS = vss"]);

    // 5. Two ground ports -> NMOS stays 4-terminal, single-supply PMOS stays 3t.
    let mut two_gnd = base_inverter();
    two_gnd.ports.push(PortInput {
        name: "vss_sub".into(),
        direction: PortDirection::Inout,
        role: PortRole::Ground,
        at: None,
        no_connect: true,
        source: None,
    });
    let res_two_gnd = resolve(&two_gnd).expect("two-ground inverter resolves");
    assert_eq!(res_two_gnd.scene.parts[0].symbol_id, "device:pmos_3t");
    assert_eq!(res_two_gnd.scene.parts[1].symbol_id, "device:nmos");
    assert_eq!(res_two_gnd.scene.legend, vec!["Bulk: PMOS = vdd"]);

    // 6. Non-default bulk net (`vbn`) stays 4-terminal even with single ground.
    let mut non_def_bulk = base_inverter();
    non_def_bulk
        .ports
        .push(port("vbn", PortDirection::Input, PortRole::Bias, None));
    non_def_bulk.labels[3].net = "vbn".into();
    let res_non_def = resolve(&non_def_bulk).expect("non-default bulk stays 4t");
    assert_eq!(res_non_def.scene.parts[0].symbol_id, "device:pmos_3t");
    assert_eq!(res_non_def.scene.parts[1].symbol_id, "device:nmos");
    assert_eq!(res_non_def.scene.legend, vec!["Bulk: PMOS = vdd"]);

    // 7. Wired bulk stays 4-terminal.
    let mut wired_bulk = base_inverter();
    wired_bulk
        .labels
        .retain(|l| !matches!(&l.at, LabelAt::Pin(pr) if pr.part == "MP" && pr.pin == "b"));
    wired_bulk
        .wires
        .push(wire("vdd", vec![pin("MP", "b"), pin("MP", "s")]));
    let res_wired = resolve(&wired_bulk).expect("wired bulk hook stays 4t");
    assert_eq!(res_wired.scene.parts[0].symbol_id, "device:pmos");
    assert_eq!(res_wired.scene.parts[1].symbol_id, "device:nmos_3t");

    // 8. Port flag attached directly to `MP.b` stays 4-terminal.
    let mut flagged_bulk = base_inverter();
    flagged_bulk.ports.push(port(
        "pwell_tap",
        PortDirection::Inout,
        PortRole::Signal,
        Some(PortAt::Pin(PinRef::new("MP", "b"))),
    ));
    flagged_bulk
        .labels
        .retain(|l| !matches!(&l.at, LabelAt::Pin(pr) if pr.part == "MP" && pr.pin == "b"));
    // Place `y` flag further right so MP's 4t text_room is clear.
    flagged_bulk.ports[1].at = Some(PortAt::Point(GridPoint::new(22, 10)));
    // Wait: a flag on MP.b collides with MP's right text_room, so check with
    // `MP` only on a non-overlapping bulk flag by verifying `scene_part_places`
    // keeps `device:pmos` when `PortAt::Pin(MP.b)` is present.
    let flagged_places = scene_part_places(
        &flagged_bulk.ports,
        &flagged_bulk.parts,
        &flagged_bulk.wires,
        &flagged_bulk.labels,
        None,
    )
    .expect("scene_part_places with flagged bulk");
    assert_eq!(flagged_places[0].symbol_id, "device:pmos");

    // 9. Explicit callers cannot bypass implicit-bulk rules by passing a
    // reserved `device:nmos_3t` / `device:pmos_3t` symbol_id directly.
    let mut forced_3t = non_def_bulk.clone();
    forced_3t.parts[1].symbol = Some(crate::nmos_implicit_bulk_symbol());
    forced_3t.parts[1].symbol_id = Some("device:nmos_3t".into());
    let forced_errs = resolve(&forced_3t).expect_err("explicit device:nmos_3t must be rejected");
    assert!(
        forced_errs
            .iter()
            .any(|e| e.message.contains("reserved implicit-bulk symbol id")),
        "expected reserved implicit-bulk error, got: {forced_errs:?}"
    );

    let mut forced_id_only = base_inverter();
    forced_id_only.parts[0].symbol_id = Some("device:pmos_3t".into());
    let forced_id_errs =
        resolve(&forced_id_only).expect_err("explicit device:pmos_3t id alone must be rejected");
    assert!(
        forced_id_errs
            .iter()
            .any(|e| e.message.contains("reserved implicit-bulk symbol id")),
        "expected reserved implicit-bulk error, got: {forced_id_errs:?}"
    );
}

#[test]
fn same_part_mosfet_bulk_hook_all_orientations_and_pin_junctions() {
    let orientations = [
        (false, 0),
        (true, 0),
        (false, 90),
        (true, 90),
        (false, 180),
        (true, 180),
        (false, 270),
        (true, 270),
    ];

    for kind in [DeviceKind::Nmos, DeviceKind::Pmos] {
        for (other_pin, reversed) in [("s", false), ("s", true), ("d", false)] {
            for (flip, turn) in orientations {
                let mut m1 = dev("M1", DeviceKind::Nmos, (14, 14));
                m1.kind = PartKind::Device(kind);
                m1.flip = flip;
                m1.turn = turn;
                m1.size_text = "2/0.5".into();

                let third_pin = if other_pin == "s" { "d" } else { "s" };
                let steps = if reversed {
                    vec![pin("M1", other_pin), pin("M1", "b")]
                } else {
                    vec![pin("M1", "b"), pin("M1", other_pin)]
                };

                // Case A: ONLY the bulk-hook wire touches `M1.<other_pin>` -> NO junction dot!
                let scene_solo = SceneInput {
                    module: "bulk_hook".into(),
                    ports: vec![
                        port("v_tie", PortDirection::Inout, PortRole::Signal, None),
                        port("v_g", PortDirection::Input, PortRole::Signal, None),
                        port("v_other", PortDirection::Output, PortRole::Signal, None),
                    ],
                    parts: vec![m1.clone()],
                    wires: vec![wire("v_tie", steps.clone())],
                    labels: vec![
                        pin_label("v_tie", "M1", other_pin),
                        pin_label("v_g", "M1", "g"),
                        pin_label("v_other", "M1", third_pin),
                    ],
                    check_nets_rule: true,
                    ..Default::default()
                };
                let res_solo = resolve(&scene_solo).unwrap_or_else(|e| {
                    panic!(
                        "bulk hook {kind:?} {other_pin} rev={reversed} flip={flip} turn={turn} failed: {e:?}"
                    )
                });
                assert_eq!(
                    res_solo.scene.parts[0].symbol_id,
                    match kind {
                        DeviceKind::Nmos => "device:nmos",
                        DeviceKind::Pmos => "device:pmos",
                        _ => unreachable!(),
                    }
                );
                let pts: Vec<GridPoint> = res_solo.scene.wires[0]
                    .points
                    .iter()
                    .map(GridPoint::from_proto)
                    .collect();
                assert_eq!(
                    pts.len(),
                    3,
                    "bulk hook must be a tight 3-point perimeter L-hook, got {pts:?}"
                );
                let box_w = GridBox::from_proto(res_solo.scene.parts[0].r#box.as_option().unwrap());
                assert!(
                    box_w.contains(pts[1]) && !box_w.strictly_contains(pts[1]),
                    "bulk hook corner {} must lie on box boundary {box_w}",
                    pts[1]
                );
                assert!(
                    res_solo.scene.junctions.is_empty(),
                    "solo bulk hook with 1 wire at pin must emit no junction dot, got: {:?}",
                    res_solo.scene.junctions
                );
                assert!(
                    !res_solo
                        .scene
                        .notes
                        .iter()
                        .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVER_WIRE)),
                    "bulk hook must not trigger TEXT_OVER_WIRE ({kind:?} flip={flip} turn={turn}): {:?}",
                    res_solo.scene.notes
                );

                // Case B: A second wire of `v_tie` also leaves `M1.<other_pin>`
                // along its outward pin direction -> MUST emit a degree-3
                // junction dot right at `M1.<other_pin>`!
                let target_pin = res_solo.scene.parts[0]
                    .pins
                    .iter()
                    .find(|p| p.name == other_pin)
                    .unwrap();
                let pin_at = GridPoint::from_proto(target_pin.at.as_option().unwrap());
                let pin_dir =
                    Direction::from_proto(target_pin.direction.as_known().unwrap()).unwrap();
                let far_pt = match pin_dir {
                    Direction::Left => GridPoint::new(pin_at.x - 4, pin_at.y),
                    Direction::Right => GridPoint::new(pin_at.x + 4, pin_at.y),
                    Direction::Up => GridPoint::new(pin_at.x, pin_at.y - 4),
                    Direction::Down => GridPoint::new(pin_at.x, pin_at.y + 4),
                };
                let mut scene_junc = scene_solo;
                scene_junc.labels.retain(|l| l.net != "v_tie");
                scene_junc.wires.push(wire(
                    "v_tie",
                    vec![pin("M1", other_pin), WireStep::Point(far_pt)],
                ));
                scene_junc
                    .labels
                    .push(pt_label("v_tie", (far_pt.x, far_pt.y), None));
                let res_junc = resolve(&scene_junc).unwrap_or_else(|e| {
                    panic!(
                        "bulk hook + second wire {kind:?} {other_pin} flip={flip} turn={turn} failed: {e:?}"
                    )
                });
                assert!(
                    res_junc.scene.junctions.iter().any(|j| {
                        j.net == "v_tie"
                            && GridPoint::from_proto(j.at.as_option().unwrap()) == pin_at
                            && j.degree == 3
                    }),
                    "expected degree-3 pin junction dot at {pin_at} for {kind:?} {other_pin} flip={flip} turn={turn}, got: {:?}",
                    res_junc.scene.junctions
                );
            }
        }
    }

    // Refusals: non-MOSFET same-part 2-step hook (`R1.body` -> `R1.b`) and
    // MOSFET gate-to-drain (`M1.g` -> `M1.d`) without tracks must STILL fail!
    let r_scene = SceneInput {
        module: "bad_r_hook".into(),
        ports: vec![
            port("a", PortDirection::Input, PortRole::Signal, None),
            port("b", PortDirection::Output, PortRole::Signal, None),
        ],
        parts: vec![dev("R1", DeviceKind::Resistor, (10, 10))],
        wires: vec![wire("b", vec![pin("R1", "body"), pin("R1", "b")])],
        labels: vec![pin_label("a", "R1", "a")],
        check_nets_rule: true,
        ..Default::default()
    };
    assert!(
        resolve(&r_scene).is_err(),
        "non-MOSFET same-part 2-step hook must still be refused"
    );

    let gd_scene = SceneInput {
        module: "bad_gd_hook".into(),
        ports: vec![
            port("x", PortDirection::Inout, PortRole::Signal, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![dev("M1", DeviceKind::Nmos, (10, 10))],
        wires: vec![wire("x", vec![pin("M1", "g"), pin("M1", "d")])],
        labels: vec![pin_label("vss", "M1", "s"), pin_label("vss", "M1", "b")],
        check_nets_rule: true,
        ..Default::default()
    };
    assert!(
        resolve(&gd_scene).is_err(),
        "MOSFET gate-to-drain 2-step hook without tracks must still be refused"
    );
}

#[test]
fn instance_text_avoids_wired_top_supply_rail() {
    let inv_sym = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
            SymbolPinSpec::new("vdd", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("vss", GridPoint::new(0, 2), "down"),
        ],
        r#"<polygon points="-2,-2 -2,2 2,0" class="outline"/>"#,
        None,
    )
    .expect("inv symbol");

    let inst = |name: &str, x: i32| PartInput {
        name: name.into(),
        kind: PartKind::Instance,
        symbol_id: Some("block:inverter".into()),
        symbol: Some(inv_sym.clone()),
        expected_ports: None,
        at: GridPoint::new(x, 9),
        flip: false,
        turn: 0,
        device_class: String::new(),
        size_text: String::new(),
        size_formula: String::new(),
        child_module: "inverter".into(),
        doc: String::new(),
        source: None,
    };

    let scene = SceneInput {
        module: "buffer".into(),
        ports: vec![
            port(
                "a",
                PortDirection::Input,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(4, 9))),
            ),
            port(
                "y",
                PortDirection::Output,
                PortRole::Signal,
                Some(PortAt::Point(GridPoint::new(26, 9))),
            ),
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![inst("X1", 10), inst("X2", 20)],
        wires: vec![
            wire(
                "vdd",
                vec![
                    pin("X1", "vdd"),
                    WireStep::Track(Track::Y(4)),
                    pin("X2", "vdd"),
                ],
            ),
            wire("a", vec![WireStep::Port("a".into()), pin("X1", "a")]),
            wire("mid", vec![pin("X1", "y"), pin("X2", "a")]),
            wire("y", vec![pin("X2", "y"), WireStep::Port("y".into())]),
            wire(
                "vss",
                vec![
                    pin("X1", "vss"),
                    WireStep::Track(Track::Y(13)),
                    pin("X2", "vss"),
                ],
            ),
        ],
        labels: vec![
            pt_label("vdd", (15, 4), None),
            pt_label("vss", (15, 13), None),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let resolved = resolve(&scene).expect("shared-rail buffer resolves cleanly");
    assert!(
        resolved.scene.notes.is_empty(),
        "wired top supply rail must shift instance text clear of wire with zero notes, got: {:?}",
        resolved.scene.notes
    );

    // 1. Off-center wire at x=9 in room x=8..12:
    //    - 6-char text ("ABCDEF", 1.62 wide) clears x=9 when centered and must
    //      NOT shift left across the wire.
    //    - 8-char text ("ABCDEFGH", 2.16 wide) collides when centered or left,
    //      so it shifts right (`TextAnchor::End`) clear of x=9.
    let part_box = GridBox::new(8, 7, 12, 11);
    let room = GridBox::new(8, 5, 12, 7);
    let wire_at_9 = vec![crate::PartPinLabel {
        at: GridPoint::new(9, 7),
        pin_dir: Some(Direction::Up),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 0,
        elbow: false,
        own_pin: false,
        wire_end: Some(GridPoint::new(9, 4)),
    }];
    let placed_6 = crate::layout_part_text(part_box, room, &["ABCDEF"], &wire_at_9);
    assert_eq!(placed_6[0].anchor, crate::TextAnchor::Middle);
    assert!(
        placed_6[0].bounds.min_x > 9.0,
        "centered 6-char line must stay strictly right of wire x=9: {:?}",
        placed_6[0]
    );
    let placed_8 = crate::layout_part_text(part_box, room, &["ABCDEFGH"], &wire_at_9);
    assert_eq!(placed_8[0].anchor, crate::TextAnchor::End);
    assert!(
        placed_8[0].bounds.min_x > 9.0,
        "8-char line must shift right clear of wire x=9: {:?}",
        placed_8[0]
    );

    // 2. Interior upward pin at (10, 8) whose wire crosses text_room boundary
    //    y=7 up to y=4 must still be detected and keep TEXT_OVER_WIRE clear.
    let interior_sym = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
            SymbolPinSpec::new("vdd", GridPoint::new(0, -1), "up"),
            SymbolPinSpec::new("vss", GridPoint::new(0, 2), "down"),
        ],
        r#"<polygon points="-2,-1 -2,2 2,0" class="outline"/>"#,
        None,
    )
    .expect("interior pin symbol");
    let mut interior_scene = scene.clone();
    interior_scene.parts[0].symbol = Some(interior_sym.clone());
    interior_scene.parts[0].symbol_id = Some("block:inv_interior".into());
    interior_scene.parts[1].symbol = Some(interior_sym);
    interior_scene.parts[1].symbol_id = Some("block:inv_interior".into());
    let interior_res = resolve(&interior_scene).expect("interior-pin buffer resolves");
    assert!(
        interior_res.scene.notes.is_empty(),
        "wire from interior upward pin crossing text_room must avoid TEXT_OVER_WIRE, got: {:?}",
        interior_res.scene.notes
    );

    // 3. Right-facing pin at upper-right corner (11, 7) with net label `side = Up`
    //    draws into the top room (9..11) and must shift 4-char text left.
    let narrow_box = GridBox::new(9, 7, 11, 11);
    let narrow_room = GridBox::new(9, 5, 11, 7);
    let top_side_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(11, 7),
        pin_dir: Some(Direction::Right),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 4,
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let placed_corner = crate::layout_part_text(narrow_box, narrow_room, &["X100"], &top_side_lbl);
    assert_eq!(
        placed_corner[0].anchor,
        crate::TextAnchor::Start,
        "upward net label on upper-right pin must shift text left: {:?}",
        placed_corner[0]
    );

    // 4. A disconnected collinear segment crossing the room boundary without
    //    spanning the pin coordinate must NOT count as that pin's wire.
    let gapped_box = GridBox::new(7, 8, 13, 12);
    let gapped_room = GridBox::new(7, 5, 13, 7);
    assert_eq!(
        crate::vertical_wire_room_entry(
            GridPoint::new(9, 7),
            GridPoint::new(9, 6),
            GridPoint::new(9, 9),
            Direction::Up,
            gapped_box,
            gapped_room,
        ),
        None,
        "disconnected collinear segment (9,7)..(9,6) must not match pin at (9,9)"
    );
    assert_eq!(
        crate::vertical_wire_room_entry(
            GridPoint::new(9, 9),
            GridPoint::new(9, 6),
            GridPoint::new(9, 9),
            Direction::Up,
            gapped_box,
            gapped_room,
        ),
        Some(GridPoint::new(9, 7)),
        "segment (9,9)..(9,6) spanning pin (9,9) across room boundary must return (9,7)"
    );
}

#[test]
fn legend_appends_unless_drawn_only_when_covered_polarity_draws_bulk() {
    // Mixed NMOS: M1 uses implicit default `vss` bulk (3t), M2 draws an
    // explicit bulk tied to `vbn` (4t) -> legend must include `(unless drawn)`.
    let mut m1 = dev("M1", DeviceKind::Nmos, (10, 10));
    m1.size_text = "2/0.5".into();
    let mut m2 = dev("M2", DeviceKind::Nmos, (22, 10));
    m2.size_text = "2/0.5".into();
    let mixed = SceneInput {
        module: "mixed_nmos".into(),
        ports: vec![
            port("vss", PortDirection::Inout, PortRole::Ground, None),
            port("vbn", PortDirection::Input, PortRole::Bias, None),
            port("d1", PortDirection::Output, PortRole::Signal, None),
            port("d2", PortDirection::Output, PortRole::Signal, None),
            port("g1", PortDirection::Input, PortRole::Signal, None),
            port("g2", PortDirection::Input, PortRole::Signal, None),
        ],
        parts: vec![m1, m2],
        labels: vec![
            pin_label("d1", "M1", "d"),
            pin_label("g1", "M1", "g"),
            pin_label("vss", "M1", "s"),
            pin_label("vss", "M1", "b"),
            pin_label("d2", "M2", "d"),
            pin_label("g2", "M2", "g"),
            pin_label("vss", "M2", "s"),
            pin_label("vbn", "M2", "b"),
        ],
        sizes_in_um: true,
        check_nets_rule: true,
        ..Default::default()
    };
    let res = resolve(&mixed).expect("mixed implicit/explicit NMOS resolves");
    assert_eq!(res.scene.parts[0].symbol_id, "device:nmos_3t");
    assert_eq!(res.scene.parts[1].symbol_id, "device:nmos");
    assert_eq!(
        res.scene.legend,
        vec!["Bulk: NMOS = vss (unless drawn)", "W/L in µm"]
    );

    // Mixed PMOS (one implicit `vdd`, one source-tied body hook) + all-implicit
    // NMOS -> legend lists both and includes `(unless drawn)`.
    let mut mp1 = dev("MP1", DeviceKind::Pmos, (10, 6));
    mp1.size_text = "2/0.5".into();
    let mut mp2 = dev("MP2", DeviceKind::Pmos, (22, 6));
    mp2.size_text = "2/0.5".into();
    let mut mn1 = dev("MN1", DeviceKind::Nmos, (10, 14));
    mn1.size_text = "2/0.5".into();
    let mixed_cmos = SceneInput {
        module: "mixed_cmos".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
            port("in1", PortDirection::Input, PortRole::Signal, None),
            port("out1", PortDirection::Output, PortRole::Signal, None),
            port("out2", PortDirection::Output, PortRole::Signal, None),
        ],
        parts: vec![mp1, mp2, mn1],
        wires: vec![wire("vdd", vec![pin("MP2", "b"), pin("MP2", "s")])],
        labels: vec![
            pin_label("vdd", "MP1", "s"),
            pin_label("vdd", "MP1", "b"),
            pin_label("in1", "MP1", "g"),
            pin_label("out1", "MP1", "d"),
            pin_label("vdd", "MP2", "s"),
            pin_label("in1", "MP2", "g"),
            pin_label("out2", "MP2", "d"),
            pin_label("out1", "MN1", "d"),
            pin_label("in1", "MN1", "g"),
            pin_label("vss", "MN1", "s"),
            pin_label("vss", "MN1", "b"),
        ],
        sizes_in_um: true,
        check_nets_rule: true,
        ..Default::default()
    };
    let cmos_res = resolve(&mixed_cmos).expect("mixed CMOS resolves");
    assert_eq!(cmos_res.scene.parts[0].symbol_id, "device:pmos_3t");
    assert_eq!(cmos_res.scene.parts[1].symbol_id, "device:pmos");
    assert_eq!(cmos_res.scene.parts[2].symbol_id, "device:nmos_3t");
    assert_eq!(
        cmos_res.scene.legend,
        vec!["Bulk: PMOS = vdd, NMOS = vss (unless drawn)", "W/L in µm"]
    );
}

#[test]
fn below_and_above_text_rooms_shift_vertically_past_boundary_labels() {
    // Horizontal resistor (`turn = 90, flip = true`): box (6,5)..(10,7),
    // text_room (6,7)..(10,11), `body` at (8,7) with downward `vss` ground fork.
    let res_box = GridBox::new(6, 5, 10, 7);
    let res_room = GridBox::new(6, 7, 10, 11);
    let gnd_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(8, 7),
        pin_dir: Some(Direction::Down),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::GROUND,
        text_len: 3,
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let gnd_bounds = crate::layout_label(
        GridPoint::new(8, 7),
        "vss",
        crate::scene_proto::LabelKind::GROUND,
        Direction::Down,
        None,
        false,
    )
    .bounds;
    let lines = crate::layout_part_text(res_box, res_room, &["R", "poly_high", "L=20µ"], &gnd_lbl);
    assert_eq!(lines.len(), 3);
    assert_eq!(
        lines[0].anchor,
        crate::TextAnchor::Middle,
        "vertically cleared text should re-center horizontally: {:?}",
        lines
    );
    assert!(
        lines[0].bounds.min_y > gnd_bounds.max_y + 0.1,
        "first line {:?} must clear downward ground fork bottom {}",
        lines[0].bounds,
        gnd_bounds.max_y
    );
    assert!(
        lines[2].bounds.max_y <= 11.0,
        "last line {:?} must stay inside text_room max_y=11",
        lines[2].bounds
    );

    // Mirror case: `is_above` room (6,1)..(10,5) with upward `vdd` supply bar
    // attached at (8,5).
    let sup_box = GridBox::new(6, 5, 10, 7);
    let sup_room = GridBox::new(6, 1, 10, 5);
    let sup_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(8, 5),
        pin_dir: Some(Direction::Up),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::SUPPLY,
        text_len: 3,
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let sup_bounds = crate::layout_label(
        GridPoint::new(8, 5),
        "vdd",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    let sup_lines =
        crate::layout_part_text(sup_box, sup_room, &["R", "poly_high", "L=20µ"], &sup_lbl);
    assert_eq!(sup_lines.len(), 3);
    assert_eq!(sup_lines[0].anchor, crate::TextAnchor::Middle);
    assert!(
        sup_lines[2].bounds.max_y < sup_bounds.min_y - 0.1,
        "last line {:?} must clear upward supply label top {}",
        sup_lines[2].bounds,
        sup_bounds.min_y
    );
    assert!(
        sup_lines[0].bounds.min_y >= 1.0,
        "first line {:?} must stay inside text_room min_y=1",
        sup_lines[0].bounds
    );

    // Tight 2-step `is_above` room (8,5)..(12,7): a 2-line instance annotation
    // cannot shift above an upward `NET` label without overflowing `min_y = 5`,
    // so it must fall back to the default vertical position and stay inside the
    // room (no introduced `TEXT_OVERFLOW`).
    let tight_box = GridBox::new(8, 7, 12, 11);
    let tight_room = GridBox::new(8, 5, 12, 7);
    let tight_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(10, 7),
        pin_dir: Some(Direction::Up),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 9, // "body_bias" overlaps all 3 alignments of "X100"/"inverter"
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let tight_lines =
        crate::layout_part_text(tight_box, tight_room, &["X100", "inverter"], &tight_lbl);
    assert_eq!(tight_lines.len(), 2);
    assert!(
        tight_lines[0].bounds.min_y >= 5.0 - 1e-9 && tight_lines[1].bounds.max_y <= 7.0 + 1e-9,
        "2-line text in 2-step above room must not shift outside room bounds: {:?}",
        tight_lines
    );

    // Wide centered `NET` label (`"body_bias"`, 9 chars) in a 4x4 `is_below`
    // room overlaps all three horizontal alignments of a 4-char part name
    // (`"R100"`), so horizontal scoring must use its real text width and trigger
    // vertical avoidance instead of leaving `"R100"` overlapping `"body_bias"`.
    let wide_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(8, 7),
        pin_dir: Some(Direction::Down),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: "body_bias".len(),
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let wide_bounds = crate::layout_label(
        GridPoint::new(8, 7),
        "body_bias",
        crate::scene_proto::LabelKind::NET,
        Direction::Down,
        None,
        false,
    )
    .bounds;
    let wide_lines = crate::layout_part_text(res_box, res_room, &["R100"], &wide_lbl);
    assert_eq!(wide_lines.len(), 1);
    assert_eq!(wide_lines[0].anchor, crate::TextAnchor::Middle);
    assert!(
        wide_lines[0].bounds.min_y > wide_bounds.max_y + 0.1,
        "4-char part text {:?} must shift vertically below wide NET label {:?}",
        wide_lines[0].bounds,
        wide_bounds
    );
    assert!(
        wide_lines[0].bounds.max_y <= 11.0 + 1e-9,
        "shifted text {:?} must stay inside text_room max_y=11",
        wide_lines[0].bounds
    );

    // Sideways `GROUND` elbow on a right-facing pin at x=7 in room x=6..11
    // renders shifted right to [7.26, 8.14]; a 7-char annotation must avoid the
    // rendered elbow (`TextAnchor::End`) rather than centering into it under
    // straight-label bounds.
    let elbow_box = GridBox::new(6, 5, 11, 7);
    let elbow_room = GridBox::new(6, 7, 11, 11);
    let elbow_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(7, 7),
        pin_dir: Some(Direction::Right),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::GROUND,
        text_len: 3,
        elbow: true,
        own_pin: true,
        wire_end: None,
    }];
    let elbow_bounds = crate::layout_label(
        GridPoint::new(7, 7),
        "vss",
        crate::scene_proto::LabelKind::GROUND,
        Direction::Down,
        Some(Direction::Right),
        true,
    )
    .bounds;
    let elbow_lines = crate::layout_part_text(elbow_box, elbow_room, &["ABCDEFG"], &elbow_lbl);
    assert_eq!(elbow_lines[0].anchor, crate::TextAnchor::End);
    assert!(
        elbow_lines[0].bounds.min_x > elbow_bounds.max_x,
        "7-char text {:?} must stay strictly right of rendered elbow {:?}",
        elbow_lines[0].bounds,
        elbow_bounds
    );

    // Per-candidate vertical clearance: in a 2-step `is_above` room (8,5)..(12,7),
    // a tall `SUPPLY` bar at the far edge (12,7) cannot be cleared vertically,
    // while a centered `NET` label `"body_bias"` at (10,7) CAN be cleared by a
    // 1-line annotation `"X100"` centered at x=10 (horizontally clear of x=12).
    let per_cand_lbls = vec![
        crate::PartPinLabel {
            at: GridPoint::new(10, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::NET,
            text_len: "body_bias".len(),
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
        crate::PartPinLabel {
            at: GridPoint::new(12, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::SUPPLY,
            text_len: 3,
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
    ];
    let net_top = crate::layout_label(
        GridPoint::new(10, 7),
        "body_bias",
        crate::scene_proto::LabelKind::NET,
        Direction::Up,
        None,
        false,
    )
    .bounds
    .min_y;
    let sup_left = crate::layout_label(
        GridPoint::new(12, 7),
        "vdd",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds
    .min_x;
    let per_cand_lines = crate::layout_part_text(tight_box, tight_room, &["X100"], &per_cand_lbls);
    assert_eq!(per_cand_lines[0].anchor, crate::TextAnchor::Middle);
    assert!(
        per_cand_lines[0].bounds.max_y < net_top - 0.1,
        "1-line text {:?} must shift vertically above centered NET label top {net_top}",
        per_cand_lines[0].bounds
    );
    assert!(
        per_cand_lines[0].bounds.min_y >= 5.0 - 1e-9,
        "shifted text {:?} must stay inside 2-step room min_y=5",
        per_cand_lines[0].bounds
    );
    assert!(
        per_cand_lines[0].bounds.max_x < sup_left,
        "shifted text {:?} must remain horizontally clear of far-edge SUPPLY bar left {sup_left}",
        per_cand_lines[0].bounds
    );

    // Per-line 2D label hit scoring: in a 2-step `is_above` room (8,5)..(12,7),
    // `["ABCDEFG", "cell"]` with an upward `"bias"` label at (10,7) has line 0
    // (`"ABCDEFG"`) already above `"bias"`, while line 1 (`"cell"`) clears
    // `"bias"` horizontally under `Start`/`End` but collides under `Middle`.
    let bias_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(10, 7),
        pin_dir: Some(Direction::Up),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: "bias".len(),
        elbow: false,
        own_pin: true,
        wire_end: None,
    }];
    let bias_bounds = crate::layout_label(
        GridPoint::new(10, 7),
        "bias",
        crate::scene_proto::LabelKind::NET,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    let mixed_w_lines =
        crate::layout_part_text(tight_box, tight_room, &["ABCDEFG", "cell"], &bias_lbl);
    assert_eq!(mixed_w_lines.len(), 2);
    assert_ne!(
        mixed_w_lines[0].anchor,
        crate::TextAnchor::Middle,
        "mixed-width lines must pick a side alignment that clears `bias` on both axes: {:?}",
        mixed_w_lines
    );
    for line in &mixed_w_lines {
        let overlaps_x =
            line.bounds.max_x.min(bias_bounds.max_x) - line.bounds.min_x.max(bias_bounds.min_x);
        let overlaps_y =
            line.bounds.max_y.min(bias_bounds.max_y) - line.bounds.min_y.max(bias_bounds.min_y);
        assert!(
            overlaps_x <= 1e-9 || overlaps_y <= 1e-9,
            "placed line {:?} must not overlap `bias` {:?}",
            line.bounds,
            bias_bounds
        );
    }

    // Overlap must tie-break before `align_rank`: in room (8,5)..(16,7) with a
    // vertical wire at x=12, a 14-char line clears x=12 by 0.07 steps on either
    // side (`Start` or `End`), so it must not pick `Middle` across the wire.
    let wire_box = GridBox::new(8, 7, 16, 11);
    let wire_room = GridBox::new(8, 5, 16, 7);
    let wire_at_12 = vec![crate::PartPinLabel {
        at: GridPoint::new(12, 7),
        pin_dir: Some(Direction::Up),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 0,
        elbow: false,
        own_pin: false,
        wire_end: Some(GridPoint::new(12, 4)),
    }];
    let narrow_clear =
        crate::layout_part_text(wire_box, wire_room, &["ABCDEFGHIJKLMN"], &wire_at_12);
    assert_ne!(narrow_clear[0].anchor, crate::TextAnchor::Middle);
    assert!(
        narrow_clear[0].bounds.max_x < 12.0 || narrow_clear[0].bounds.min_x > 12.0,
        "14-char line {:?} must not cross vertical wire at x=12",
        narrow_clear[0].bounds
    );

    // Actual wire intersections must rank ahead of the vertical-shift
    // preference: in room (8,4)..(16,7) with `["ABCDEFGHIJKLMN", "child"]`, a
    // vertical wire at x=12, and 1-char upward NET labels at (9,7), (11,7), and
    // (15,7), a vertically shifted side alignment (`Start` or `End`) avoids
    // crossing x=12 and clears all labels while staying inside the room.
    let tall_wire_room = GridBox::new(8, 4, 16, 7);
    let wire_and_labels = vec![
        crate::PartPinLabel {
            at: GridPoint::new(12, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::NET,
            text_len: 0,
            elbow: false,
            own_pin: false,
            wire_end: Some(GridPoint::new(12, 4)),
        },
        crate::PartPinLabel {
            at: GridPoint::new(9, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::NET,
            text_len: 1,
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
        crate::PartPinLabel {
            at: GridPoint::new(11, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::NET,
            text_len: 1,
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
        crate::PartPinLabel {
            at: GridPoint::new(15, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::NET,
            text_len: 1,
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
    ];
    let avoid_wire_shifted = crate::layout_part_text(
        wire_box,
        tall_wire_room,
        &["ABCDEFGHIJKLMN", "child"],
        &wire_and_labels,
    );
    assert_ne!(avoid_wire_shifted[0].anchor, crate::TextAnchor::Middle);
    assert!(
        avoid_wire_shifted.iter().all(|l| {
            (l.bounds.max_x < 12.0 || l.bounds.min_x > 12.0) && l.bounds.min_y >= 4.0 - 1e-9
        }),
        "shifted side placement must clear wire x=12 and stay in room: {:?}",
        avoid_wire_shifted
    );
    for lbl in &wire_and_labels[1..] {
        let lb = crate::layout_label(
            lbl.at,
            "a",
            crate::scene_proto::LabelKind::NET,
            Direction::Up,
            None,
            false,
        )
        .bounds;
        for line in &avoid_wire_shifted {
            let ox = line.bounds.max_x.min(lb.max_x) - line.bounds.min_x.max(lb.min_x);
            let oy = line.bounds.max_y.min(lb.max_y) - line.bounds.min_y.max(lb.min_y);
            assert!(
                ox <= 1e-9 || oy <= 1e-9,
                "placed line {:?} must not overlap boundary label {:?}",
                line.bounds,
                lb
            );
        }
    }

    // Finite wire segments must be scored against each candidate's final 2D
    // line bounds: in room (8,7)..(16,10) below a part with `["X10",
    // "ABCDEFGHIJKLMN"]`, downward ground labels at x = 9, 13, 15, and a bent
    // wire `(12,7)->(12,8)->(10,8)->(10,10)`, the vertically shifted centered
    // placement clears every wire segment and every ground label.
    let bent_box = GridBox::new(8, 5, 16, 7);
    let bent_room = GridBox::new(8, 7, 16, 10);
    let wire_seg = |a: (i32, i32), b: (i32, i32)| crate::PartPinLabel {
        at: GridPoint::new(a.0, a.1),
        pin_dir: None,
        side: None,
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 0,
        elbow: false,
        own_pin: false,
        wire_end: Some(GridPoint::new(b.0, b.1)),
    };
    let gnd_at = |x: i32| crate::PartPinLabel {
        at: GridPoint::new(x, 7),
        pin_dir: Some(Direction::Down),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::GROUND,
        text_len: 3,
        elbow: false,
        own_pin: true,
        wire_end: None,
    };
    let bent_segs = [
        (GridPoint::new(12, 7), GridPoint::new(12, 8)),
        (GridPoint::new(12, 8), GridPoint::new(10, 8)),
        (GridPoint::new(10, 8), GridPoint::new(10, 10)),
    ];
    let bent_obstacles = vec![
        wire_seg((12, 7), (12, 8)),
        wire_seg((12, 8), (10, 8)),
        wire_seg((10, 8), (10, 10)),
        gnd_at(9),
        gnd_at(13),
        gnd_at(15),
    ];
    let bent_lines = crate::layout_part_text(
        bent_box,
        bent_room,
        &["X10", "ABCDEFGHIJKLMN"],
        &bent_obstacles,
    );
    assert_eq!(bent_lines[0].anchor, crate::TextAnchor::Middle);
    for line in &bent_lines {
        assert!(
            line.bounds.min_y >= 7.0 - 1e-9 && line.bounds.max_y <= 10.0 + 1e-9,
            "placed line {:?} must stay inside room y=7..10",
            line.bounds
        );
        for &(a, b) in &bent_segs {
            assert!(
                !line.bounds.intersects_segment(a, b),
                "placed line {:?} must not cross wire segment {a}..{b}",
                line.bounds
            );
        }
        for gx in [9, 13, 15] {
            let gb = crate::layout_label(
                GridPoint::new(gx, 7),
                "vss",
                crate::scene_proto::LabelKind::GROUND,
                Direction::Down,
                None,
                false,
            )
            .bounds;
            let ox = line.bounds.max_x.min(gb.max_x) - line.bounds.min_x.max(gb.min_x);
            let oy = line.bounds.max_y.min(gb.max_y) - line.bounds.min_y.max(gb.min_y);
            assert!(
                ox <= 1e-9 || oy <= 1e-9,
                "placed line {:?} must not overlap ground label at x={gx} {:?}",
                line.bounds,
                gb
            );
        }
    }

    // Clear gap between two horizontal wires: in room (6,7)..(10,11) below a
    // part with two text lines and horizontal wires at y=8 and y=10 spanning
    // the room, vertical placement must use the clear gap between y=8 and y=10.
    let gap_wires = vec![wire_seg((6, 8), (10, 8)), wire_seg((6, 10), (10, 10))];
    let gap_lines = crate::layout_part_text(res_box, res_room, &["R1", "10kΩ"], &gap_wires);
    assert_eq!(gap_lines.len(), 2);
    assert_eq!(gap_lines[0].anchor, crate::TextAnchor::Middle);
    assert!(
        gap_lines[0].bounds.min_y > 8.0 && gap_lines[1].bounds.max_y < 10.0,
        "2-line text {:?} must fit cleanly inside the gap between y=8 and y=10",
        gap_lines
    );

    // Per-line `cy`-space gap complement: in room (6,7)..(10,11) with lines of
    // 2, 6, and 9 chars, a downward ground label at (8,7), and a vertical wire
    // from (8,10) to (8,11), right-aligned text centered at ~9.0375 clears both
    // obstacles (line 1 clears the ground label, line 2 clears the wire).
    let staggered_obs = vec![gnd_at(8), wire_seg((8, 10), (8, 11))];
    let staggered_lines = crate::layout_part_text(
        res_box,
        res_room,
        &["R1", "ABCDEF", "ABCDEFGHI"],
        &staggered_obs,
    );
    assert_eq!(staggered_lines.len(), 3);
    assert!(
        staggered_lines.iter().all(|l| !l
            .bounds
            .intersects_segment(GridPoint::new(8, 10), GridPoint::new(8, 11))),
        "staggered lines {:?} must not cross wire (8,10)..(8,11)",
        staggered_lines
    );
    for line in &staggered_lines {
        let ox = line.bounds.max_x.min(gnd_bounds.max_x) - line.bounds.min_x.max(gnd_bounds.min_x);
        let oy = line.bounds.max_y.min(gnd_bounds.max_y) - line.bounds.min_y.max(gnd_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "staggered line {:?} must not overlap ground label {:?}",
            line.bounds,
            gnd_bounds
        );
        assert!(
            line.bounds.min_y >= 7.0 - 1e-9 && line.bounds.max_y <= 11.0 + 1e-9,
            "staggered line {:?} must stay inside room y=7..11",
            line.bounds
        );
    }

    // Wire-only fallback when no placement clears both label and wire: moving
    // the wire to `(8,9)..(8,11)` leaves no placement clearing both the ground
    // label and the wire, so the scorer must still choose an in-room shift that
    // avoids crossing the wire (preventing avoidable `TEXT_OVER_WIRE`).
    let tight_wire_obs = vec![gnd_at(8), wire_seg((8, 9), (8, 11))];
    let tight_wire_lines = crate::layout_part_text(
        res_box,
        res_room,
        &["R1", "ABCDEF", "ABCDEFGHI"],
        &tight_wire_obs,
    );
    assert_eq!(tight_wire_lines.len(), 3);
    assert!(
        tight_wire_lines.iter().all(|l| {
            !l.bounds
                .intersects_segment(GridPoint::new(8, 9), GridPoint::new(8, 11))
                && l.bounds.min_y >= 7.0 - 1e-9
                && l.bounds.max_y <= 11.0 + 1e-9
        }),
        "wire-only fallback {:?} must avoid crossing wire (8,9)..(8,11) and stay in room",
        tight_wire_lines
    );

    // Crossing-bridge avoidance: in an above-symbol room (6,5)..(18,7) with 10-
    // and 2-char lines, a 22-char upward supply label at (15,7), and an upward
    // semicircular crossing bridge at (9,6) (from crossing wires at y=6 and
    // x=9), placement must clear the bridge arc (radius 0.24), both wires, and
    // the supply label while staying inside the room.
    let bridge_box = GridBox::new(6, 7, 18, 11);
    let bridge_room = GridBox::new(6, 5, 18, 7);
    let bridge_obs = vec![
        crate::PartPinLabel {
            at: GridPoint::new(15, 7),
            pin_dir: Some(Direction::Up),
            side: Some(Direction::Up),
            kind: crate::scene_proto::LabelKind::SUPPLY,
            text_len: 22,
            elbow: false,
            own_pin: true,
            wire_end: None,
        },
        wire_seg((9, 6), (9, 6)), // crossing bridge at (9, 6)
    ];
    let bridge_lines =
        crate::layout_part_text(bridge_box, bridge_room, &["ABCDEFGHIJ", "X1"], &bridge_obs);
    assert_eq!(bridge_lines.len(), 2);
    let sup22_bounds = crate::layout_label(
        GridPoint::new(15, 7),
        "vdd_analog_supply_rail",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    for line in &bridge_lines {
        assert!(
            line.bounds.min_y >= 5.0 - 1e-9 && line.bounds.max_y <= 7.0 + 1e-9,
            "placed line {:?} must stay inside room y=5..7",
            line.bounds
        );
        // Must clear the upward bridge semicircle at (9, 6), r = 0.24.
        let top_y = line.bounds.max_y.min(6.0);
        if line.bounds.min_y <= top_y {
            let nx = 9.0_f64.clamp(line.bounds.min_x, line.bounds.max_x);
            let ny = 6.0_f64.clamp(line.bounds.min_y, top_y);
            let dist_sq = (nx - 9.0).powi(2) + (ny - 6.0).powi(2);
            assert!(
                dist_sq > crate::WIRE_BRIDGE_RADIUS_GRID * crate::WIRE_BRIDGE_RADIUS_GRID,
                "placed line {:?} must clear crossing bridge at (9, 6)",
                line.bounds
            );
        }
        let ox =
            line.bounds.max_x.min(sup22_bounds.max_x) - line.bounds.min_x.max(sup22_bounds.min_x);
        let oy =
            line.bounds.max_y.min(sup22_bounds.max_y) - line.bounds.min_y.max(sup22_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "placed line {:?} must not overlap 22-char supply label {:?}",
            line.bounds,
            sup22_bounds
        );
    }
}

#[test]
fn implicit_resistor_body_uses_two_terminal_symbol_and_legend() {
    // 1. Resistor-only circuit with a single `ground` port `vss`: an unwired,
    //    unflagged `R1.body` labeled `vss` uses `device:resistor_2t`, drops the
    //    `body` label while keeping pin `b`'s label, and emits `Body: R = vss`.
    let r1 = dev("R1", DeviceKind::Resistor, (10, 10));
    let res_only = SceneInput {
        module: "rc_only".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r1],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pin_label("out", "R1", "b"),
            pin_label("vss", "R1", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let resolved = resolve(&res_only).expect("resistor-only implicit body resolves");
    assert_eq!(resolved.scene.parts[0].symbol_id, "device:resistor_2t");
    assert_eq!(resolved.scene.legend, vec!["Body: R = vss"]);
    assert!(
        resolved.scene.labels.iter().all(|l| l.net != "vss"),
        "implicit resistor body label must not be drawn: {:?}",
        resolved.scene.labels
    );
    assert!(
        resolved.scene.labels.iter().any(|l| l.net == "out"),
        "resistor pin `b` label must not be confused with MOSFET bulk pin `b`: {:?}",
        resolved.scene.labels
    );
    assert!(
        resolved.scene.notes.is_empty(),
        "{:?}",
        resolved.scene.notes
    );

    // 2. Mixed implicit and explicit resistor bodies (`R2.body = vdd` or wired):
    //    R1 uses `device:resistor_2t`, R2 stays `device:resistor`, and legend
    //    appends `(unless drawn)`.
    let mut mixed_res = res_only.clone();
    mixed_res
        .ports
        .push(port("vdd", PortDirection::Inout, PortRole::Supply, None));
    mixed_res
        .parts
        .push(dev("R2", DeviceKind::Resistor, (22, 10)));
    mixed_res.labels.extend([
        pin_label("inp", "R2", "a"),
        pin_label("out", "R2", "b"),
        pin_label("vdd", "R2", "body"),
    ]);
    let mixed_resolved = resolve(&mixed_res).expect("mixed implicit/explicit resistors resolve");
    assert_eq!(
        mixed_resolved.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert_eq!(mixed_resolved.scene.parts[1].symbol_id, "device:resistor");
    assert_eq!(
        mixed_resolved.scene.legend,
        vec!["Body: R = vss (unless drawn)"]
    );

    // 3. Explicit wire touching `R1.body` keeps the 3-terminal symbol even when
    //    the wired net is the default ground `vss`.
    let mut wired_body = res_only.clone();
    wired_body.labels.retain(|l| !(l.net == "vss"));
    wired_body.wires.push(wire(
        "vss",
        vec![pin("R1", "body"), WireStep::Track(Track::X(14))],
    ));
    wired_body.labels.push(pt_label("vss", (14, 10), None));
    let wired_resolved = resolve(&wired_body).expect("wired resistor body resolves");
    assert_eq!(wired_resolved.scene.parts[0].symbol_id, "device:resistor");
    assert!(wired_resolved.scene.legend.is_empty());

    // 4. Port flag attached directly to `R1.body` keeps the 3-terminal symbol.
    let mut flagged = res_only.clone();
    flagged.ports.push(port(
        "sub_tap",
        PortDirection::Inout,
        PortRole::Signal,
        Some(PortAt::Pin(PinRef::new("R1", "body"))),
    ));
    flagged
        .labels
        .retain(|l| !matches!(&l.at, LabelAt::Pin(pr) if pr.part == "R1" && pr.pin == "body"));
    let flagged_places = scene_part_places(
        &flagged.ports,
        &flagged.parts,
        &flagged.wires,
        &flagged.labels,
        None,
    )
    .expect("scene_part_places with flagged resistor body");
    assert_eq!(flagged_places[0].symbol_id, "device:resistor");

    // 4b. Bench `ground_net` (with no module ports) also enables implicit
    //     resistor body.
    let mut bench_res = res_only.clone();
    bench_res.ports.clear();
    bench_res.ground_net = Some("gnd".into());
    bench_res.labels[2].net = "gnd".into();
    bench_res.check_nets_rule = false;
    let bench_resolved = resolve(&bench_res).expect("bench ground_net implicit resistor resolves");
    assert_eq!(
        bench_resolved.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert_eq!(bench_resolved.scene.legend, vec!["Body: R = gnd"]);

    // 5. Multiple ground ports disable implicit resistor body (no unique default).
    let mut two_gnds = res_only.clone();
    two_gnds.ports.push(PortInput {
        name: "gnd2".into(),
        direction: PortDirection::Inout,
        role: PortRole::Ground,
        at: None,
        no_connect: true,
        source: None,
    });
    let two_gnds_res = resolve(&two_gnds).expect("multi-ground resistor resolves");
    assert_eq!(two_gnds_res.scene.parts[0].symbol_id, "device:resistor");
    assert!(two_gnds_res.scene.legend.is_empty());

    // 6. Explicitly setting reserved `device:resistor_2t` on a part is rejected.
    let mut forced_2t = res_only.clone();
    forced_2t.parts[0].symbol_id = Some("device:resistor_2t".into());
    forced_2t.parts[0].symbol = Some(crate::resistor_implicit_body_symbol());
    let err = resolve(&forced_2t).expect_err("explicit device:resistor_2t must be rejected");
    assert!(
        err.iter().any(|e| e.message.contains("reserved")),
        "expected reserved symbol error, got: {err:?}"
    );

    // 7. Mixed CMOS + implicit resistor body merges into the single `Bulk:` line
    //    without `(unless drawn)`, and adds `(unless drawn)` when a resistor
    //    draws an explicit body.
    let mut m1 = dev("MP1", DeviceKind::Pmos, (10, 6));
    m1.size_text = "2/0.5".into();
    let mut m2 = dev("MN1", DeviceKind::Nmos, (10, 14));
    m2.size_text = "1/0.5".into();
    let r_imp = dev("R1", DeviceKind::Resistor, (22, 10));
    let mut cmos_res = SceneInput {
        module: "cmos_with_res".into(),
        ports: vec![
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
        ],
        parts: vec![m1, m2, r_imp],
        labels: vec![
            pin_label("vdd", "MP1", "s"),
            pin_label("vdd", "MP1", "b"),
            pin_label("inp", "MP1", "g"),
            pin_label("out", "MP1", "d"),
            pin_label("out", "MN1", "d"),
            pin_label("inp", "MN1", "g"),
            pin_label("vss", "MN1", "s"),
            pin_label("vss", "MN1", "b"),
            pin_label("inp", "R1", "a"),
            pin_label("out", "R1", "b"),
            pin_label("vss", "R1", "body"),
        ],
        sizes_in_um: true,
        check_nets_rule: true,
        ..Default::default()
    };
    let cmos_resolved = resolve(&cmos_res).expect("CMOS + implicit resistor resolves");
    assert_eq!(cmos_resolved.scene.parts[2].symbol_id, "device:resistor_2t");
    assert_eq!(
        cmos_resolved.scene.legend,
        vec!["Bulk: PMOS = vdd, NMOS = vss, R = vss", "W/L in µm"]
    );

    cmos_res
        .parts
        .push(dev("R2", DeviceKind::Resistor, (32, 10)));
    cmos_res.labels.extend([
        pin_label("inp", "R2", "a"),
        pin_label("out", "R2", "b"),
        pin_label("vdd", "R2", "body"),
    ]);
    let cmos_mixed = resolve(&cmos_res).expect("CMOS + mixed resistors resolves");
    assert_eq!(cmos_mixed.scene.parts[2].symbol_id, "device:resistor_2t");
    assert_eq!(cmos_mixed.scene.parts[3].symbol_id, "device:resistor");
    assert_eq!(
        cmos_mixed.scene.legend,
        vec![
            "Bulk: PMOS = vdd, NMOS = vss, R = vss (unless drawn)",
            "W/L in µm",
        ]
    );
}

#[test]
fn passive_label_spacing_uses_uniform_artwork_clearance() {
    let approx = |a: f64, b: f64| (a - b).abs() < 1e-9;

    // Vertical symbol centered at (10, 10): box (9,8)..(11,12), room right (11,8)..(15,12)
    // and room left (5,8)..(9,12).
    let v_box = GridBox::new(9, 8, 11, 12);
    let r_room = GridBox::new(11, 8, 15, 12);
    let l_room = GridBox::new(5, 8, 9, 12);

    // Horizontal symbol centered at (10, 10): box (8,9)..(12,11), room above (8,5)..(12,9)
    // and room below (8,11)..(12,15).
    let h_box = GridBox::new(8, 9, 12, 11);
    let a_room = GridBox::new(8, 5, 12, 9);
    let b_room = GridBox::new(8, 11, 12, 15);

    let cases: &[(&str, f64, f64)] = &[
        ("device:resistor_2t", 0.45, 0.65),
        ("device:ideal_resistor", 0.45, 0.65),
        ("device:capacitor", 0.75, 1.00),
        ("device:diode", 0.60, 0.80),
        ("device:inductor", 0.30, 0.50),
        ("device:vsource", 0.85, 1.00),
        ("device:isource", 0.85, 1.00),
    ];

    let lines = &["R1", "10kΩ"];
    for &(sym_id, ext, inner_dist) in cases {
        assert_eq!(crate::passive_text_artwork_extent(sym_id), Some(ext));
        let expected_offset = ext + 0.35;

        // Right room
        let eff_r = crate::part_text_room_for_symbol(sym_id, v_box, r_room);
        assert!(
            approx(eff_r.min_x, 10.0 + inner_dist),
            "{sym_id} right eff_r={eff_r:?}"
        );
        assert!(approx(eff_r.max_x, 15.0));
        assert!(approx(eff_r.min_y, 8.0));
        assert!(approx(eff_r.max_y, 12.0));
        let placed_r = crate::layout_part_text_for_symbol(sym_id, v_box, r_room, lines, &[]);
        assert_eq!(placed_r.len(), 2);
        assert_eq!(placed_r[0].anchor, crate::TextAnchor::Start);
        assert!(
            approx(placed_r[0].x, 10.0 + expected_offset),
            "{sym_id} right x={}",
            placed_r[0].x
        );
        assert!(
            placed_r
                .iter()
                .all(|l| l.bounds.min_x >= eff_r.min_x - 1e-9)
        );

        // Left room
        let eff_l = crate::part_text_room_for_symbol(sym_id, v_box, l_room);
        assert!(approx(eff_l.min_x, 5.0));
        assert!(
            approx(eff_l.max_x, 10.0 - inner_dist),
            "{sym_id} left eff_l={eff_l:?}"
        );
        let placed_l = crate::layout_part_text_for_symbol(sym_id, v_box, l_room, lines, &[]);
        assert_eq!(placed_l[0].anchor, crate::TextAnchor::End);
        assert!(
            approx(placed_l[0].x, 10.0 - expected_offset),
            "{sym_id} left x={}",
            placed_l[0].x
        );
        assert!(
            placed_l
                .iter()
                .all(|l| l.bounds.max_x <= eff_l.max_x + 1e-9)
        );

        // Above room
        let eff_a = crate::part_text_room_for_symbol(sym_id, h_box, a_room);
        assert!(approx(eff_a.min_y, 5.0));
        assert!(
            approx(eff_a.max_y, 10.0 - inner_dist),
            "{sym_id} above eff_a={eff_a:?}"
        );
        let placed_a = crate::layout_part_text_for_symbol(sym_id, h_box, a_room, lines, &[]);
        assert_eq!(placed_a[0].anchor, crate::TextAnchor::Middle);
        assert!(
            approx(placed_a[1].bounds.max_y, 10.0 - expected_offset),
            "{sym_id} above bottom={}",
            placed_a[1].bounds.max_y
        );
        assert!(placed_a.iter().all(|l| {
            l.bounds.min_y >= eff_a.min_y - 1e-9 && l.bounds.max_y <= eff_a.max_y + 1e-9
        }));

        // Below room
        let eff_b = crate::part_text_room_for_symbol(sym_id, h_box, b_room);
        assert!(
            approx(eff_b.min_y, 10.0 + inner_dist),
            "{sym_id} below eff_b={eff_b:?}"
        );
        assert!(approx(eff_b.max_y, 15.0));
        let placed_b = crate::layout_part_text_for_symbol(sym_id, h_box, b_room, lines, &[]);
        assert_eq!(placed_b[0].anchor, crate::TextAnchor::Middle);
        assert!(
            approx(placed_b[0].bounds.min_y, 10.0 + expected_offset),
            "{sym_id} below top={}",
            placed_b[0].bounds.min_y
        );
        assert!(placed_b.iter().all(|l| {
            l.bounds.min_y >= eff_b.min_y - 1e-9 && l.bounds.max_y <= eff_b.max_y + 1e-9
        }));
    }

    // 3-terminal resistor (`device:resistor`) and MOSFETs/instances stay 100% unchanged.
    for unchanged in [
        "device:resistor",
        "device:nmos",
        "device:pmos",
        "device:nmos_3t",
        "device:pmos_3t",
        "device:npn",
        "device:pnp",
        "module:ota",
    ] {
        assert_eq!(crate::passive_text_artwork_extent(unchanged), None);
        assert_eq!(
            crate::layout_part_text_for_symbol(unchanged, v_box, r_room, lines, &[]),
            crate::layout_part_text(v_box, r_room, lines, &[])
        );
        assert_eq!(
            crate::layout_part_text_for_symbol(unchanged, h_box, a_room, lines, &[]),
            crate::layout_part_text(h_box, a_room, lines, &[])
        );
        assert_eq!(
            crate::layout_part_text_for_symbol(unchanged, h_box, b_room, lines, &[]),
            crate::layout_part_text(h_box, b_room, lines, &[])
        );
    }

    // Wire and crossing-bridge avoidance along `box_edge` for horizontal `device:resistor_2t`:
    // default text bottom is `9.20` (crossing `box_edge` y=9); a wire or bridge along y=9
    // must shift the text cleanly above y=9 (or above the bridge semicircle) inside `eff_room`.
    let wire_seg = |a: (i32, i32), b: (i32, i32)| crate::PartPinLabel {
        at: GridPoint::new(a.0, a.1),
        pin_dir: None,
        side: None,
        kind: crate::scene_proto::LabelKind::NET,
        text_len: 0,
        elbow: false,
        own_pin: false,
        wire_end: Some(GridPoint::new(b.0, b.1)),
    };
    let edge_wire = vec![wire_seg((8, 9), (12, 9))];
    let shifted_wire =
        crate::layout_part_text_for_symbol("device:resistor_2t", h_box, a_room, lines, &edge_wire);
    assert!(
        shifted_wire.iter().all(|l| {
            !l.bounds
                .intersects_segment(GridPoint::new(8, 9), GridPoint::new(12, 9))
                && l.bounds.min_y >= 5.0 - 1e-9
                && l.bounds.max_y < 9.0
        }),
        "wire along box_edge y=9 must shift resistor_2t text above y=9: {shifted_wire:?}"
    );

    let edge_bridge = vec![wire_seg((10, 9), (10, 9))];
    let wide_lines = &["R1", "poly_high_10k"];
    let shifted_bridge = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        h_box,
        a_room,
        wide_lines,
        &edge_bridge,
    );
    assert!(
        shifted_bridge.iter().all(|l| {
            l.bounds.min_y >= 5.0 - 1e-9 && l.bounds.max_y < 9.0 - crate::WIRE_BRIDGE_RADIUS_GRID
        }),
        "bridge at (10, 9) must shift wide resistor_2t text above bridge apex: {shifted_bridge:?}"
    );

    // End-to-end scene resolution of a horizontal implicit-body resistor (`device:resistor_2t`)
    // and capacitor produces zero `TEXT_OVERFLOW` and zero `TEXT_OVER_WIRE` notes.
    let mut r_horiz = dev("R1", DeviceKind::Resistor, (10, 10));
    r_horiz.turn = 90;
    r_horiz.device_class = "poly_high".into();
    r_horiz.size_text = "L=10µ".into();
    let mut c_vert = dev("C1", DeviceKind::Capacitor, (18, 14));
    c_vert.device_class = "mim".into();
    c_vert.size_text = "10µ×10µ".into();
    let rc_scene = SceneInput {
        module: "rc_spacing_check".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_horiz, c_vert],
        wires: vec![wire("out", vec![pin("R1", "b"), pin("C1", "a")])],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pt_label("out", (15, 10), Some(Direction::Up)),
            pin_label("vss", "R1", "body"),
            pin_label("vss", "C1", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let resolved = resolve(&rc_scene).expect("rc_spacing_check resolves cleanly");
    assert_eq!(resolved.scene.parts[0].symbol_id, "device:resistor_2t");
    assert_eq!(resolved.scene.parts[1].symbol_id, "device:capacitor");
    assert!(
        resolved.scene.notes.is_empty(),
        "expected zero style notes, got: {:?}",
        resolved.scene.notes
    );

    // Side-terminal supply/ground elbow avoidance on a 90°/270° rotated
    // `device:resistor_2t`: a long supply label (`vdd_analog_domain`) attached
    // to the right pin `(12, 10)` extends upward into `eff_room` above the
    // resistor, so `L=100.25µ` must shift clear of the label bounds while
    // staying inside `eff_room`.
    let side_supply_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(12, 10),
        pin_dir: Some(Direction::Right),
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::SUPPLY,
        text_len: "vdd_analog_domain".chars().count(),
        elbow: true,
        own_pin: true,
        wire_end: None,
    }];
    let supply_bounds = crate::layout_label(
        GridPoint::new(12, 10),
        "vdd_analog_domain",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        Some(Direction::Right),
        true,
    )
    .bounds;
    let eff_above = crate::part_text_room_for_symbol("device:resistor_2t", h_box, a_room);
    let avoided_supply = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        h_box,
        a_room,
        &["R1", "poly_high", "L=100.25µ"],
        &side_supply_lbl,
    );
    assert_eq!(avoided_supply.len(), 3);
    for line in &avoided_supply {
        assert!(
            line.bounds.min_x >= eff_above.min_x - 1e-9
                && line.bounds.max_x <= eff_above.max_x + 1e-9
                && line.bounds.min_y >= eff_above.min_y - 1e-9
                && line.bounds.max_y <= eff_above.max_y + 1e-9,
            "placed line {:?} must stay inside eff_room {:?}",
            line.bounds,
            eff_above
        );
        let ox =
            line.bounds.max_x.min(supply_bounds.max_x) - line.bounds.min_x.max(supply_bounds.min_x);
        let oy =
            line.bounds.max_y.min(supply_bounds.max_y) - line.bounds.min_y.max(supply_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "placed line {:?} must not overlap side supply label {:?}",
            line.bounds,
            supply_bounds
        );
    }

    // Symmetrically, a long ground elbow on a 270°-rotated `device:resistor_2t`
    // right pin `(12, 10)` extending into the below-room must also be avoided.
    let side_ground_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(12, 10),
        pin_dir: Some(Direction::Right),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::GROUND,
        text_len: "vss_analog_domain".chars().count(),
        elbow: true,
        own_pin: true,
        wire_end: None,
    }];
    let ground_bounds = crate::layout_label(
        GridPoint::new(12, 10),
        "vss_analog_domain",
        crate::scene_proto::LabelKind::GROUND,
        Direction::Down,
        Some(Direction::Right),
        true,
    )
    .bounds;
    let eff_below = crate::part_text_room_for_symbol("device:resistor_2t", h_box, b_room);
    let avoided_ground = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        h_box,
        b_room,
        &["R1", "poly_high", "L=100.25µ"],
        &side_ground_lbl,
    );
    assert_eq!(avoided_ground.len(), 3);
    for line in &avoided_ground {
        assert!(
            line.bounds.min_x >= eff_below.min_x - 1e-9
                && line.bounds.max_x <= eff_below.max_x + 1e-9
                && line.bounds.min_y >= eff_below.min_y - 1e-9
                && line.bounds.max_y <= eff_below.max_y + 1e-9,
            "placed line {:?} must stay inside eff_room {:?}",
            line.bounds,
            eff_below
        );
        let ox =
            line.bounds.max_x.min(ground_bounds.max_x) - line.bounds.min_x.max(ground_bounds.min_x);
        let oy =
            line.bounds.max_y.min(ground_bounds.max_y) - line.bounds.min_y.max(ground_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "placed line {:?} must not overlap side ground label {:?}",
            line.bounds,
            ground_bounds
        );
    }

    // Nearby wire-point supply label at `(13, 10)` (one step past `R1.b` at
    // `(12, 10)` on a 90°-rotated `device:resistor_2t` at `(10, 10)`): both
    // `resolve` and `layout_part_text_for_symbol` must avoid the intruding
    // wire-point supply label while staying inside `eff_room`.
    let wire_pt_lbl = vec![crate::PartPinLabel {
        at: GridPoint::new(13, 10),
        pin_dir: None,
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::SUPPLY,
        text_len: "vdd_analog_domain".chars().count(),
        elbow: false,
        own_pin: false,
        wire_end: None,
    }];
    let wire_supply_bounds = crate::layout_label(
        GridPoint::new(13, 10),
        "vdd_analog_domain",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    let avoided_wire_supply = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        h_box,
        a_room,
        &["R1", "poly_high", "L=100.25µ"],
        &wire_pt_lbl,
    );
    assert_eq!(avoided_wire_supply.len(), 3);
    for line in &avoided_wire_supply {
        assert!(
            line.bounds.min_x >= eff_above.min_x - 1e-9
                && line.bounds.max_x <= eff_above.max_x + 1e-9
                && line.bounds.min_y >= eff_above.min_y - 1e-9
                && line.bounds.max_y <= eff_above.max_y + 1e-9,
            "placed line {:?} must stay inside eff_room {:?}",
            line.bounds,
            eff_above
        );
        let ox = line.bounds.max_x.min(wire_supply_bounds.max_x)
            - line.bounds.min_x.max(wire_supply_bounds.min_x);
        let oy = line.bounds.max_y.min(wire_supply_bounds.max_y)
            - line.bounds.min_y.max(wire_supply_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "placed line {:?} must not overlap wire-point supply label {:?}",
            line.bounds,
            wire_supply_bounds
        );
    }

    let mut r_wire_lbl = dev("R1", DeviceKind::Resistor, (10, 10));
    r_wire_lbl.turn = 90;
    r_wire_lbl.device_class = "poly_high".into();
    r_wire_lbl.size_text = "L=100.25µ".into();
    let wire_lbl_scene = SceneInput {
        module: "res_wire_supply_label".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port(
                "vdd_analog_domain",
                PortDirection::Inout,
                PortRole::Supply,
                None,
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_wire_lbl],
        wires: vec![wire("vdd_analog_domain", vec![pin("R1", "b"), pt(13, 10)])],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pt_label("vdd_analog_domain", (13, 10), None),
            pin_label("vss", "R1", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let wire_lbl_resolved = resolve(&wire_lbl_scene).expect("res_wire_supply_label resolves");
    assert_eq!(
        wire_lbl_resolved.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert!(
        wire_lbl_resolved.scene.notes.is_empty(),
        "expected zero style notes, got: {:?}",
        wire_lbl_resolved.scene.notes
    );

    // Side-room (`is_right`) avoidance of a nearby wire-point supply label:
    // an upright `device:resistor_2t` at `(10, 10)` with `vdd_analog_domain_rail_x`
    // at `(8, 11)` must shift clear of the supply text while staying inside
    // `eff_room`.
    let side_wire_supply = vec![crate::PartPinLabel {
        at: GridPoint::new(8, 11),
        pin_dir: None,
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::SUPPLY,
        text_len: "vdd_analog_domain_rail_x".chars().count(),
        elbow: false,
        own_pin: false,
        wire_end: None,
    }];
    let side_supply_bounds = crate::layout_label(
        GridPoint::new(8, 11),
        "vdd_analog_domain_rail_x",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    let eff_right = crate::part_text_room_for_symbol("device:resistor_2t", v_box, r_room);
    let avoided_side_supply = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        v_box,
        r_room,
        &["R1", "poly_high", "L=10µ"],
        &side_wire_supply,
    );
    assert_eq!(avoided_side_supply.len(), 3);
    for line in &avoided_side_supply {
        assert!(
            line.bounds.min_x >= eff_right.min_x - 1e-9
                && line.bounds.max_x <= eff_right.max_x + 1e-9
                && line.bounds.min_y >= eff_right.min_y - 1e-9
                && line.bounds.max_y <= eff_right.max_y + 1e-9,
            "side-room line {:?} must stay inside eff_room {:?}",
            line.bounds,
            eff_right
        );
        let ox = line.bounds.max_x.min(side_supply_bounds.max_x)
            - line.bounds.min_x.max(side_supply_bounds.min_x);
        let oy = line.bounds.max_y.min(side_supply_bounds.max_y)
            - line.bounds.min_y.max(side_supply_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "side-room line {:?} must not overlap wire-point supply label {:?}",
            line.bounds,
            side_supply_bounds
        );
    }

    let mut r_upright = dev("R1", DeviceKind::Resistor, (10, 10));
    r_upright.device_class = "poly_high".into();
    r_upright.size_text = "L=10µ".into();
    let mut r_feed = dev("R2", DeviceKind::Resistor, (8, 17));
    r_feed.device_class = "poly_high".into();
    r_feed.size_text = "L=10µ".into();
    let side_wire_scene = SceneInput {
        module: "res_side_wire_supply_label".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port(
                "vdd_analog_domain_rail_x",
                PortDirection::Inout,
                PortRole::Supply,
                None,
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_upright, r_feed],
        wires: vec![wire(
            "vdd_analog_domain_rail_x",
            vec![pin("R2", "a"), pt(8, 11)],
        )],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pin_label("out", "R1", "b"),
            pin_label("vss", "R1", "body"),
            pt_label("vdd_analog_domain_rail_x", (8, 11), None),
            pin_label("vss", "R2", "b"),
            pin_label("vss", "R2", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let side_wire_resolved =
        resolve(&side_wire_scene).expect("res_side_wire_supply_label resolves");
    assert_eq!(
        side_wire_resolved.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert!(
        side_wire_resolved.scene.notes.is_empty(),
        "expected zero style notes, got: {:?}",
        side_wire_resolved.scene.notes
    );

    // Neighboring right-facing ground pin at `(11, 7)` (NOT an own pin of `R1`
    // at `(10, 10)`, room `y = 8..12`) must NOT trigger `R1`'s bulk-elbow band
    // rule (which would invert `8.05..6.65` and overflow); instead it is
    // treated as an ordinary intruding obstacle inside `eff_room`.
    let neighbor_gnd = vec![crate::PartPinLabel {
        at: GridPoint::new(11, 7),
        pin_dir: Some(Direction::Right),
        side: Some(Direction::Down),
        kind: crate::scene_proto::LabelKind::GROUND,
        text_len: "vss".len(),
        elbow: true,
        own_pin: false,
        wire_end: None,
    }];
    let neighbor_gnd_bounds = crate::layout_label(
        GridPoint::new(11, 7),
        "vss",
        crate::scene_proto::LabelKind::GROUND,
        Direction::Down,
        Some(Direction::Right),
        true,
    )
    .bounds;
    let placed_neighbor_gnd = crate::layout_part_text_for_symbol(
        "device:resistor_2t",
        v_box,
        r_room,
        &["R1", "poly_high", "L=10µ"],
        &neighbor_gnd,
    );
    assert_eq!(placed_neighbor_gnd.len(), 3);
    for line in &placed_neighbor_gnd {
        assert!(
            line.bounds.min_x >= eff_right.min_x - 1e-9
                && line.bounds.max_x <= eff_right.max_x + 1e-9
                && line.bounds.min_y >= eff_right.min_y - 1e-9
                && line.bounds.max_y <= eff_right.max_y + 1e-9,
            "neighbor ground pin must not push R1 text out of eff_room {:?}: {:?}",
            eff_right,
            line.bounds
        );
        let ox = line.bounds.max_x.min(neighbor_gnd_bounds.max_x)
            - line.bounds.min_x.max(neighbor_gnd_bounds.min_x);
        let oy = line.bounds.max_y.min(neighbor_gnd_bounds.max_y)
            - line.bounds.min_y.max(neighbor_gnd_bounds.min_y);
        assert!(
            ox <= 1e-9 || oy <= 1e-9,
            "R1 text {:?} must not overlap neighbor ground elbow {:?}",
            line.bounds,
            neighbor_gnd_bounds
        );
    }

    // End-to-end scene with a neighboring instance whose right-facing ground
    // pin sits at `(11, 7)` directly above `R1`'s side room boundary `(11, 8)`:
    // zero `TEXT_OVERFLOW` and zero `TEXT_OVER_WIRE`.
    let neighbor_sym = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 0),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("gnd", GridPoint::new(2, 0), "right"),
        ],
        r#"<rect x="-2" y="-2" width="4" height="2" class="outline"/>"#,
        None,
    )
    .expect("neighbor symbol");
    let neighbor_inst = PartInput {
        name: "X1".into(),
        kind: PartKind::Instance,
        symbol_id: Some("block:neighbor_gnd".into()),
        symbol: Some(neighbor_sym),
        expected_ports: None,
        at: GridPoint::new(9, 7),
        flip: false,
        turn: 0,
        device_class: String::new(),
        size_text: String::new(),
        size_formula: String::new(),
        child_module: "neighbor".into(),
        doc: String::new(),
        source: None,
    };
    let mut r_with_neighbor = dev("R1", DeviceKind::Resistor, (10, 10));
    r_with_neighbor.device_class = "poly_high".into();
    r_with_neighbor.size_text = "L=10µ".into();
    let neighbor_scene = SceneInput {
        module: "neighbor_gnd_side_room".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("inp2", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_with_neighbor, neighbor_inst],
        wires: vec![],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pin_label("inp2", "X1", "a"),
            pin_label("vss", "X1", "gnd"),
            pin_label("out", "R1", "b"),
            pin_label("vss", "R1", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let neighbor_resolved = resolve(&neighbor_scene).expect("neighbor_gnd_side_room resolves");
    assert!(
        !neighbor_resolved.scene.notes.iter().any(|n| matches!(
            n.kind.as_known(),
            Some(StyleNoteKind::TEXT_OVERFLOW | StyleNoteKind::TEXT_OVER_WIRE)
        )),
        "neighboring ground pin must not cause TEXT_OVERFLOW or TEXT_OVER_WIRE: {:?}",
        neighbor_resolved.scene.notes
    );

    // Side-room vertical wire avoidance at `x = 12` through upright `R1`
    // (`device:resistor_2t` at `(10, 10)`), both WITHOUT and WITH
    // `vdd_analog_domain_rail_x` at `(8, 11)`: must shift to `x = 12.15`
    // (inside `eff_room` `10.65..15.0`), producing zero `TEXT_OVER_WIRE`, zero
    // `TEXT_OVERFLOW`, and zero label overlap.
    let vert_wire_12 = wire_seg((12, 7), (12, 13));
    for (label_desc, obs) in [
        ("wire_only", vec![vert_wire_12]),
        ("wire_and_supply", vec![vert_wire_12, side_wire_supply[0]]),
    ] {
        let placed = crate::layout_part_text_for_symbol(
            "device:resistor_2t",
            v_box,
            r_room,
            &["R1", "poly_high", "L=10µ"],
            &obs,
        );
        assert_eq!(placed.len(), 3);
        for line in &placed {
            assert!(
                line.bounds.min_x >= eff_right.min_x - 1e-9
                    && line.bounds.max_x <= eff_right.max_x + 1e-9
                    && line.bounds.min_y >= eff_right.min_y - 1e-9
                    && line.bounds.max_y <= eff_right.max_y + 1e-9,
                "{label_desc}: line {:?} overflows eff_room {:?}",
                line.bounds,
                eff_right
            );
            assert!(
                !line
                    .bounds
                    .intersects_segment(GridPoint::new(12, 7), GridPoint::new(12, 13)),
                "{label_desc}: line {:?} must clear vertical wire at x=12",
                line.bounds
            );
            if label_desc == "wire_and_supply" {
                let ox = line.bounds.max_x.min(side_supply_bounds.max_x)
                    - line.bounds.min_x.max(side_supply_bounds.min_x);
                let oy = line.bounds.max_y.min(side_supply_bounds.max_y)
                    - line.bounds.min_y.max(side_supply_bounds.min_y);
                assert!(
                    ox <= 1e-9 || oy <= 1e-9,
                    "{label_desc}: line {:?} must clear supply label {:?}",
                    line.bounds,
                    side_supply_bounds
                );
            }
        }
    }

    // End-to-end scene with a vertical wire at `x = 12` running through `R1`'s
    // side room (both without and with `vdd_analog_domain_rail_x` at `(8, 11)`).
    let mut r_wire12 = dev("R1", DeviceKind::Resistor, (10, 10));
    r_wire12.device_class = "poly_high".into();
    r_wire12.size_text = "L=10µ".into();
    let mut r_bot = dev("R2", DeviceKind::Resistor, (8, 17));
    r_bot.device_class = "poly_high".into();
    r_bot.size_text = "L=10µ".into();
    let wire12_scene = SceneInput {
        module: "res_side_vert_wire12".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port(
                "vdd_analog_domain_rail_x",
                PortDirection::Inout,
                PortRole::Supply,
                None,
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_wire12, r_bot],
        wires: vec![
            wire(
                "out",
                vec![
                    pin("R1", "b"),
                    WireStep::Track(Track::Y(13)),
                    WireStep::Track(Track::X(12)),
                    pt(12, 7),
                ],
            ),
            wire("vdd_analog_domain_rail_x", vec![pin("R2", "a"), pt(8, 11)]),
        ],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pt_label("out", (12, 7), Some(Direction::Up)),
            pin_label("vss", "R1", "body"),
            pt_label("vdd_analog_domain_rail_x", (8, 11), None),
            pin_label("vss", "R2", "b"),
            pin_label("vss", "R2", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let wire12_resolved = resolve(&wire12_scene).expect("res_side_vert_wire12 resolves");
    assert_eq!(
        wire12_resolved.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert!(
        !wire12_resolved.scene.notes.iter().any(|n| matches!(
            n.kind.as_known(),
            Some(StyleNoteKind::TEXT_OVER_WIRE | StyleNoteKind::TEXT_OVERFLOW)
        )),
        "vertical wire at x=12 through resistor_2t side room must not emit TEXT_OVER_WIRE or TEXT_OVERFLOW: {:?}",
        wire12_resolved.scene.notes
    );

    // Tight side-room gap between a vertical wire at `x = 12` and outer wall
    // `x = 15.0` with 11-char `"L=10.5µ ×12"` (`2.97` wide): fixed `12.10` and
    // `12.15` offsets overflow `15.0`, whereas gap-centered `12.015` fits
    // `[12.015, 14.985]` cleanly (both without and with `vdd_analog_domain_rail_x`
    // at `(8, 11)`), and symmetrically for `flip = true` (`x = 8` wire in left
    // room `5..9`).
    let tight_lines = &["R1", "poly_high", "L=10.5µ ×12"];
    for (desc, obs) in [
        ("tight_right_wire_only", vec![vert_wire_12]),
        (
            "tight_right_wire_and_supply",
            vec![vert_wire_12, side_wire_supply[0]],
        ),
    ] {
        let placed = crate::layout_part_text_for_symbol(
            "device:resistor_2t",
            v_box,
            r_room,
            tight_lines,
            &obs,
        );
        assert_eq!(placed.len(), 3);
        for line in &placed {
            assert!(
                line.bounds.min_x >= eff_right.min_x - 1e-9
                    && line.bounds.max_x <= eff_right.max_x + 1e-9
                    && line.bounds.min_y >= eff_right.min_y - 1e-9
                    && line.bounds.max_y <= eff_right.max_y + 1e-9,
                "{desc}: line {:?} overflows eff_room {:?}",
                line.bounds,
                eff_right
            );
            assert!(
                !line
                    .bounds
                    .intersects_segment(GridPoint::new(12, 7), GridPoint::new(12, 13)),
                "{desc}: line {:?} must clear vertical wire at x=12",
                line.bounds
            );
            if desc == "tight_right_wire_and_supply" {
                let ox = line.bounds.max_x.min(side_supply_bounds.max_x)
                    - line.bounds.min_x.max(side_supply_bounds.min_x);
                let oy = line.bounds.max_y.min(side_supply_bounds.max_y)
                    - line.bounds.min_y.max(side_supply_bounds.min_y);
                assert!(
                    ox <= 1e-9 || oy <= 1e-9,
                    "{desc}: line {:?} must clear supply label {:?}",
                    line.bounds,
                    side_supply_bounds
                );
            }
        }
    }

    // End-to-end check on `"L=10.5µ ×12"` (both right-facing and `flip = true`
    // left-facing with wire at `x = 8` and supply at `(12, 11)`).
    let mut tight_wire12_scene = wire12_scene.clone();
    tight_wire12_scene.parts[0].size_text = "L=10.5µ ×12".into();
    let tight_wire12_res = resolve(&tight_wire12_scene).expect("tight right wire12 scene resolves");
    assert!(
        !tight_wire12_res.scene.notes.iter().any(|n| matches!(
            n.kind.as_known(),
            Some(StyleNoteKind::TEXT_OVER_WIRE | StyleNoteKind::TEXT_OVERFLOW)
        )),
        "tight 11-char size beside wire x=12 must not emit TEXT_OVER_WIRE or TEXT_OVERFLOW: {:?}",
        tight_wire12_res.scene.notes
    );

    let eff_left = crate::part_text_room_for_symbol("device:resistor_2t", v_box, l_room);
    let vert_wire_8 = wire_seg((8, 7), (8, 13));
    let right_side_supply = crate::PartPinLabel {
        at: GridPoint::new(12, 11),
        pin_dir: None,
        side: Some(Direction::Up),
        kind: crate::scene_proto::LabelKind::SUPPLY,
        text_len: "vdd_analog_domain_rail_x".chars().count(),
        elbow: false,
        own_pin: false,
        wire_end: None,
    };
    let right_supply_bounds = crate::layout_label(
        GridPoint::new(12, 11),
        "vdd_analog_domain_rail_x",
        crate::scene_proto::LabelKind::SUPPLY,
        Direction::Up,
        None,
        false,
    )
    .bounds;
    for (desc, obs) in [
        ("tight_left_wire_only", vec![vert_wire_8]),
        (
            "tight_left_wire_and_supply",
            vec![vert_wire_8, right_side_supply],
        ),
    ] {
        let placed = crate::layout_part_text_for_symbol(
            "device:resistor_2t",
            v_box,
            l_room,
            tight_lines,
            &obs,
        );
        assert_eq!(placed.len(), 3);
        for line in &placed {
            assert!(
                line.bounds.min_x >= eff_left.min_x - 1e-9
                    && line.bounds.max_x <= eff_left.max_x + 1e-9
                    && line.bounds.min_y >= eff_left.min_y - 1e-9
                    && line.bounds.max_y <= eff_left.max_y + 1e-9,
                "{desc}: line {:?} overflows eff_room {:?}",
                line.bounds,
                eff_left
            );
            assert!(
                !line
                    .bounds
                    .intersects_segment(GridPoint::new(8, 7), GridPoint::new(8, 13)),
                "{desc}: line {:?} must clear vertical wire at x=8",
                line.bounds
            );
            if desc == "tight_left_wire_and_supply" {
                let ox = line.bounds.max_x.min(right_supply_bounds.max_x)
                    - line.bounds.min_x.max(right_supply_bounds.min_x);
                let oy = line.bounds.max_y.min(right_supply_bounds.max_y)
                    - line.bounds.min_y.max(right_supply_bounds.min_y);
                assert!(
                    ox <= 1e-9 || oy <= 1e-9,
                    "{desc}: line {:?} must clear supply label {:?}",
                    line.bounds,
                    right_supply_bounds
                );
            }
        }
    }

    let mut r_left = dev("R1", DeviceKind::Resistor, (10, 10));
    r_left.flip = true;
    r_left.device_class = "poly_high".into();
    r_left.size_text = "L=10.5µ ×12".into();
    let mut r_right_feed = dev("R2", DeviceKind::Resistor, (12, 17));
    r_right_feed.device_class = "poly_high".into();
    r_right_feed.size_text = "L=10µ".into();
    let tight_left_scene = SceneInput {
        module: "res_left_tight_wire8".into(),
        ports: vec![
            port("inp", PortDirection::Input, PortRole::Signal, None),
            port("out", PortDirection::Output, PortRole::Signal, None),
            port(
                "vdd_analog_domain_rail_x",
                PortDirection::Inout,
                PortRole::Supply,
                None,
            ),
            port("vss", PortDirection::Inout, PortRole::Ground, None),
        ],
        parts: vec![r_left, r_right_feed],
        wires: vec![
            wire(
                "out",
                vec![
                    pin("R1", "b"),
                    WireStep::Track(Track::Y(13)),
                    WireStep::Track(Track::X(8)),
                    pt(8, 7),
                ],
            ),
            wire("vdd_analog_domain_rail_x", vec![pin("R2", "a"), pt(12, 11)]),
        ],
        labels: vec![
            pin_label("inp", "R1", "a"),
            pt_label("out", (8, 7), Some(Direction::Up)),
            pin_label("vss", "R1", "body"),
            pt_label("vdd_analog_domain_rail_x", (12, 11), None),
            pin_label("vss", "R2", "b"),
            pin_label("vss", "R2", "body"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };
    let tight_left_res = resolve(&tight_left_scene).expect("tight left wire8 scene resolves");
    assert_eq!(
        tight_left_res.scene.parts[0].symbol_id,
        "device:resistor_2t"
    );
    assert!(
        !tight_left_res.scene.notes.iter().any(|n| matches!(
            n.kind.as_known(),
            Some(StyleNoteKind::TEXT_OVER_WIRE | StyleNoteKind::TEXT_OVERFLOW)
        )),
        "flip=true tight 11-char size beside wire x=8 must not emit TEXT_OVER_WIRE or TEXT_OVERFLOW: {:?}",
        tight_left_res.scene.notes
    );
}
