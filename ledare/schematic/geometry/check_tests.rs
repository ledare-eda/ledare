//! Exhaustive tests for every refusal in "What is refused" and every style
//! note in "Style notes" (proposals/schematic_geometry.md, lines 569–655).

use std::collections::BTreeMap;

use scene_rust_proto::ledare::schematic::StyleNoteKind;

use crate::coords::{Direction, GridBox, GridPoint};
use crate::input::{
    ConnectivityInput, ConnectivityPart, DeviceKind, EntryKind, LabelAt, LabelInput, PairInput,
    PairKind, PartInput, PartKind, PinRef, PortAt, PortDirection, PortInput, PortRole, SceneInput,
    Track, WireInput, WireStep, part_places, resolve_wire_places,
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
            .any(|e| e.message.contains("pin `b` of `MN` is on no net"))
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
    assert!(
        errs.iter()
            .any(|e| e.message.contains("net `vsa` is on one pin") && e.message.contains("`vss`"))
    );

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
            .any(|e| e.message.contains("port `unused` is on no pin"))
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
    assert!(
        errs.iter()
            .any(|e| e.message.contains("alphabetically first pin is `M1.d`"))
    );

    // Refused when pin-form name (`M99.g`) is not on the net at all.
    let mut s_missing_pin = s.clone();
    s_missing_pin.wires[2].net = "M99.g".to_string();
    let errs = resolve(&s_missing_pin).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("not on the net") && e.message.contains("`M1.d`"))
    );

    // Legacy dotted net name that is NOT exact `<Name>.<Name>` (e.g. `bus[0].tap`) IS allowed!
    let mut s_bus = s;
    s_bus.wires[2].net = "bus[0].tap".to_string();
    assert!(
        resolve(&s_bus).is_ok(),
        "legacy dotted bus net name `bus[0].tap` must be allowed"
    );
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
    assert!(errs.iter().any(|e| e.message.contains("has no pin `gate`")));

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
    assert!(
        errs.iter()
            .any(|e| e.message.contains("placed at pin `MP.g`"))
    );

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
    // Put a third transistor right next to MP's text_room (13,4)..(17,8): box at x=17..20 (at=(19,6)) touches text_room at x=17!
    let mut m3 = dev("M3", DeviceKind::Pmos, (19, 6));
    m3.flip = false; // box (17, 4)..(20, 8) touches MP text_room (13, 4)..(17, 8)!
    s.parts.push(m3);
    s.labels.push(pin_label("vdd", "M3", "s"));
    s.labels.push(pin_label("vdd", "M3", "b"));
    s.labels.push(pin_label("a", "M3", "g"));
    s.labels.push(pin_label("y", "M3", "d"));
    let errs = resolve(&s).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("text room")));

    // 3. Flag box colliding with part text_room
    let mut s = base_inverter();
    // Move flag `y` to (17, 8) -> extends right (17,7)..(19,9), touches MP text_room (13,4)..(17,8)!
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(17, 8)));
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
// Every Style Note (proposals/schematic_geometry.md, lines 635–655)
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
    // 1. Wire passing through part's text_room (MP text_room is (13,4)..(17,8), pass wire along y=6?
    // MP.b is at (13,6), MP.box ends at x=13, so a wire along x=15 from y=2 to y=10 enters MP's text_room interior!).
    let mut s = base_inverter();
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(15, 2)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(15)),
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

    // 1b. Wire passing through the UNUSED right part of `MP`'s text_room (x=16,
    // while `MP`'s text ends at 13.2 + 7*0.3 = 15.3) must NOT trigger TEXT_OVER_WIRE!
    let mut s_clear_room = base_inverter();
    s_clear_room.ports[1].at = Some(PortAt::Point(GridPoint::new(16, 2)));
    s_clear_room.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(16)),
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
            .any(|e| e.message.contains("pin `p` of `DUT` is on no net")),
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
    //    MP at (12, 6): box (10,4)..(13,8), text_room (13,4)..(17,8).
    //    3 lines: name="MP" (0.6w, y=4.875..5.625 -> x=13.2..13.8),
    //             class="core" (1.2w, y=5.625..6.375 -> x=13.2..14.4),
    //             size="1234567890" (3.0w, y=6.375..7.125 -> x=13.2..16.2).
    //    A horizontal wire at y=5 running from x=15 to x=18 passes inside the
    //    combined envelope (x=13.2..16.2, y=4.875..7.125) beside the short line
    //    "MP" (which ends at x=13.8), so per-line bounds must NOT flag it!
    let mut s = base_inverter();
    s.parts[0].size_text = "1234567890".to_string(); // 10 chars: 3.0 + 0.2 pad = 3.2 <= 4.0
    // Route `y` from `port("y")` at `(22, 5)` horizontally to `x(15)` (inside
    // MP's overall envelope x<=16.2, strictly right of "MP" (x<=13.8), strictly
    // above "core" (y>=5.625)), then up to y=2, left to x=6, down to y=9,
    // and right to x(12) to join `MP.d..MN.d` (crossing `a`'s vertical at (8, 9)).
    s.ports[1].at = Some(PortAt::Point(GridPoint::new(22, 5)));
    s.wires[3] = wire(
        "y",
        vec![
            WireStep::Port("y".into()),
            WireStep::Track(Track::X(15)),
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

    // 2. A 13-character device_class in a 4-step side room extends 0.15 steps
    //    past the room edge once `PART_TEXT_PAD_GRID` (0.25) is included
    //    (0.25 + 13 * 0.3 = 4.15 > 4.0) and MUST trigger TEXT_OVERFLOW.
    let mut s2 = base_inverter();
    s2.parts[0].device_class = "thirteenchars".to_string();
    assert_eq!(s2.parts[0].device_class.len(), 13);
    let res2 = resolve(&s2).expect("13-char class is valid (note only)");
    assert!(
        res2.scene
            .notes
            .iter()
            .any(|n| n.kind.as_known() == Some(StyleNoteKind::TEXT_OVERFLOW)
                && n.message.contains("device_class")
                && n.message.contains("`MP`")),
        "13-char class with 0.25 padding (4.15 > 4.0) must trigger TEXT_OVERFLOW: {:?}",
        res2.scene.notes
    );

    // 3. `layout_part_text` shifts `MP`'s text into the lower half of its text
    //    room (y=6.35..7.95) to clear its bulk `vdd` elbow at (13, 6). A wire
    //    crossing y=7 through that shifted text MUST trigger TEXT_OVER_WIRE!
    let mut s3 = base_inverter();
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

    // 5. An upward crossing bridge arch on horizontal wire `gggggg` `(2,5)..(8,5)`
    //    over vertical wire `v` `(5,2)..(5,8)` rises into `y = 4.76..5.0`,
    //    overlapping an upward `gggggg` label at `(6,5)` (`x = 5.1..6.9`,
    //    `y = 4.285..4.835`) and MUST trigger TEXT_OVER_WIRE; placing the same
    //    label Down clears the upward arch and must NOT trigger TEXT_OVER_WIRE.
    let make_bridge_scene = |side: Direction| SceneInput {
        module: "bridge_label".into(),
        ports: vec![],
        parts: vec![],
        wires: vec![
            wire(
                "gggggg",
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
            pt_label("gggggg", (2, 5), Some(Direction::Left)),
            pt_label("gggggg", (8, 5), Some(Direction::Right)),
            pt_label("v", (5, 2), Some(Direction::Up)),
            pt_label("v", (5, 8), Some(Direction::Down)),
            pt_label("gggggg", (6, 5), Some(side)),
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
                && n.message.contains("label `gggggg` at (6, 5)")),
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
                && n.message.contains("label `gggggg` at (6, 5)")),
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
