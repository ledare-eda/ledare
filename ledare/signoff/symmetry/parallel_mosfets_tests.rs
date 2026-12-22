// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! MOSFETs in parallel in the symmetry check, of cells drawn finger by
//! finger and the netlist extracted from them: whose each card is, and what
//! the drops, the coupling and the pairs' resistances read by it.

use buffa::{Message as _, MessageField};
use cell_rust_proto::ledare::{
    Cell, DeviceRect, Geometry, Library, Placement, Rect as ProtoRect, Shape, cell,
};
use circuit_rust_proto::ledare::match_group::Electrical;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MatchGroup, MirrorParasitics, Module, Mosfet,
    Netlist as Circuit, Package, PdkResistor, Polarity, Port, SymmetryPair, device, intent,
    module::Body,
};
use extraction_rust_proto::ledare::{Extraction, extraction};
use pdk_rust_proto::ledare::{LayoutRules, MosClassLayout, Pdk};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card, Item, Netlist, Sigma, Terminals, Unit, item,
};
use symmetry_report_rust_proto::ledare::SymmetryReport;

use crate::calibration::Request;
use crate::groups::{COUPLING, DROPS, unit_of};
use crate::networks::MIRROR_ERROR;
use crate::{Evidence, Raised, report};

/// The volts of two unit fingers' spread, whatever they carry.
const SIGMA: f64 = 0.1;

fn mosfet(name: &str, [d, g, s]: [&str; 3], fingers: i32) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: "nfet".into(),
            device_class: "core".into(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 200,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn intent(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

/// `members` as a matched group that asks for `electrical`.
fn matched(members: &[&str], electrical: &[Electrical]) -> Intent {
    intent(intent::Kind::Match(Box::new(MatchGroup {
        members: members.iter().map(|m| m.to_string()).collect(),
        electrical: electrical.iter().map(|e| (*e).into()).collect(),
        ..Default::default()
    })))
}

const BOTH: &[Electrical] = &[
    Electrical::WIRING_DROP_MATCH,
    Electrical::EQUAL_COUPLING_PER_UNIT,
];

/// A comparison over its limit: each side by its label, and its value.
type Short = (String, f64, String, f64);

/// A layout and its extraction: the circuit's devices, intents and ports,
/// and each device's current at the operating point, from its drain to its
/// source, or from its first end to its second; the top cell's dummies; each
/// finger that it draws, 2 um apart, of its device by name, "" of a dummy's,
/// between its source's and its drain's net, its gate's between them; the
/// extracted cards, and each transistor's card's point, by its finger; and
/// the block `leaf` that it places as X1, by its nets y, g and vss, whose M1
/// has one finger past the top's.
#[derive(Clone, Default)]
struct Layout {
    devices: Vec<Device>,
    intents: Vec<Intent>,
    ports: Vec<&'static str>,
    currents: Vec<(&'static str, f64)>,
    dummies: Vec<Device>,
    fingers: Vec<(&'static str, [String; 3])>,
    lines: Vec<String>,
    points: Vec<(String, usize)>,
    leaf: bool,
    without_cells: bool,
}

impl Layout {
    /// Draws a finger of `device` and extracts it as the card `card` on
    /// `nodes`, its drain's, its gate's and its source's.
    fn finger(&mut self, device: &'static str, card: &str, nodes: [&str; 3]) {
        let nets = nodes.map(|node| node.split('.').next().unwrap_or(node).to_string());
        self.points.push((card.to_string(), self.fingers.len()));
        self.fingers.push((device, nets));
        let [d, g, s] = nodes;
        self.lines.push(format!("{card} {d} {g} {s} vss nfet"));
    }

    fn wire(&mut self, lines: &[&str]) {
        self.lines.extend(lines.iter().map(|line| line.to_string()));
    }

    fn package(&self) -> Package {
        let named = |names: &[&str]| -> Vec<Port> {
            (names.iter())
                .map(|name| Port {
                    name: name.to_string(),
                    ..Default::default()
                })
                .collect()
        };
        let mut nets: Vec<String> = Vec::new();
        for (_, of) in &self.fingers {
            nets.extend(of.iter().cloned());
        }
        nets.extend(self.ports.iter().map(|port| port.to_string()));
        nets.sort();
        nets.dedup();
        let leaf_ports = ["y", "g", "vss"];
        let mut modules = vec![Module {
            name: "top".into(),
            ports: named(&self.ports),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets,
                devices: self.devices.clone(),
                instances: (self.leaf.then(|| Instance {
                    name: "X1".into(),
                    module: "leaf".into(),
                    connections: leaf_ports
                        .map(|net| Connection {
                            port: net.into(),
                            net: net.into(),
                            ..Default::default()
                        })
                        .to_vec(),
                    ..Default::default()
                }))
                .into_iter()
                .collect(),
                intents: self.intents.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }];
        if self.leaf {
            modules.push(Module {
                name: "leaf".into(),
                ports: named(&leaf_ports),
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: leaf_ports.map(String::from).to_vec(),
                    devices: vec![mosfet("M1", leaf_ports, 1)],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        Package {
            top: "top".into(),
            modules,
            ..Default::default()
        }
    }

    fn evidence(&self) -> Result<Evidence, Raised> {
        let mut cells = vec![drawn("top", &self.fingers, &self.dummies)];
        if self.leaf {
            let nets = ["y", "g", "vss"].map(String::from);
            cells.push(drawn("leaf", &[("M1", nets)], &[]));
            if let Some(cell::Body::Geometry(top)) = &mut cells[0].body {
                top.placements.push(Placement {
                    name: "X1".into(),
                    cell: "leaf".into(),
                    x: channel_at(self.fingers.len()) - channel_at(0),
                    ..Default::default()
                });
            }
        }
        let library = Library {
            top: "top".into(),
            cells,
            ..Default::default()
        };
        let extraction = Extraction {
            points: (self.points.iter())
                .map(|(card, at)| extraction::Point {
                    device: card.clone(),
                    x_nm: channel_at(*at),
                    y_nm: 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let cells = (!self.without_cells).then(|| library.encode_to_vec());
        Evidence::of(Some(&extraction), cells.as_deref(), &self.package(), &pdk())
    }

    fn readings(&self) -> SymmetryReadings {
        let of = |ends: fn(f64) -> [f64; 2]| -> Vec<Terminals> {
            (self.currents.iter())
                .map(|&(device, amperes)| {
                    let passive = device.starts_with('R');
                    let named = if passive { ["a", "b"] } else { ["d", "s"] };
                    Terminals {
                        device: device.into(),
                        terminals: named.map(String::from).to_vec(),
                        values: ends(amperes).to_vec(),
                        ..Default::default()
                    }
                })
                .collect()
        };
        // Two units' spread at the current of every group's finger.
        let sigmas = (self.intents.iter())
            .filter_map(|intent| match &intent.kind {
                Some(intent::Kind::Match(group)) => Some(self.per_finger(&group.members)),
                _ => None,
            })
            .map(|amperes| Sigma {
                unit: self.unit(),
                amperes,
                sigma: SIGMA,
                ..Default::default()
            })
            .collect();
        SymmetryReadings {
            spec: true,
            calibrated: true,
            has_operating_point: true,
            currents: of(|amperes| [amperes, -amperes]),
            voltages: of(|_| [1.0, 0.0]),
            sigmas,
            units: (self.devices.iter())
                .filter(|device| matches!(device.kind, Some(device::Kind::PdkResistor(_))))
                .map(|resistor| Unit {
                    device: unit_of(resistor).encode_to_vec(),
                    spread: SIGMA,
                    ..Default::default()
                })
                .take(1)
                .collect(),
            netlist: MessageField::some(Netlist {
                body: (self.lines.iter())
                    .map(|line| Item {
                        item: Some(item::Item::Card(Box::new(Card {
                            words: line.split(' ').map(String::from).collect(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// The unit finger of the devices, as the calibration's key.
    fn unit(&self) -> Vec<u8> {
        let mut unit = mosfet("unit", ["", "", ""], 1);
        match &mut unit.kind {
            Some(device::Kind::Mosfet(m)) => {
                m.b.clear();
                m.encode_to_vec()
            }
            _ => unreachable!("a MOSFET"),
        }
    }

    /// The current per finger of the MOSFETs `members`.
    fn per_finger(&self, members: &[String]) -> f64 {
        let (mut amperes, mut fingers) = (0.0, 0.0);
        for device in &self.devices {
            if let (true, Some(device::Kind::Mosfet(m))) =
                (members.contains(&device.name), &device.kind)
            {
                fingers += f64::from(m.fingers) * f64::from(m.multiplier);
                let own = self.currents.iter().find(|(name, _)| *name == device.name);
                amperes += own.map_or(0.0, |(_, amperes)| *amperes);
            }
        }
        amperes / fingers
    }

    fn report(&self) -> Result<SymmetryReport, Raised> {
        report::report(
            &self.package(),
            &pdk(),
            &self.evidence()?,
            &self.readings(),
            None,
        )
    }

    /// Of its one group's rule `rule`: why it isn't checked, how many
    /// comparisons it made, and each that is over its limit, its sides and
    /// their values.
    fn rule(&self, rule: &str) -> (String, i64, Vec<Short>) {
        let found = self.report().unwrap();
        let [group] = &found.groups[..] else {
            panic!("one group: {found:?}")
        };
        assert_eq!(group.not_checked, "");
        let of = group.rules.iter().find(|r| r.rule == rule);
        let of = of.expect("the rule that the group asks for");
        let short = (of.shortfalls.iter())
            .map(|c| (c.member.clone(), c.value, c.other.clone(), c.other_value))
            .collect();
        (of.not_checked.clone(), of.compared, short)
    }
}

/// The PDK of the cells, of one MOSFET class, whose channels no marker
/// covers.
fn pdk() -> Pdk {
    Pdk {
        layout: MessageField::some(LayoutRules {
            mos_classes: vec![MosClassLayout {
                device_class: "core".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The left edge of the `at`th finger's channel.
fn channel_at(at: usize) -> i64 {
    500 + 2_000 * i64::try_from(at).unwrap()
}

/// The cell `name` that draws `fingers` and records them, and reports
/// `dummies`.
fn drawn(name: &str, fingers: &[(&'static str, [String; 3])], dummies: &[Device]) -> Cell {
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| {
        MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let mut geometry = Geometry {
        dummies: dummies.to_vec(),
        ..Default::default()
    };
    for (at, (device, [d, g, s])) in fingers.iter().enumerate() {
        let x = channel_at(at);
        for (layer, net, rect) in [
            ("diff", s.as_str(), rect(x - 500, 0, x, 1000)),
            ("diff", "", rect(x, 0, x + 200, 1000)),
            ("diff", d.as_str(), rect(x + 200, 0, x + 700, 1000)),
            ("poly", g.as_str(), rect(x, -300, x + 200, 1300)),
            ("nplus", "", rect(x - 600, -100, x + 800, 1100)),
        ] {
            geometry.shapes.push(Shape {
                layer: layer.into(),
                net: net.into(),
                rect,
                ..Default::default()
            });
        }
        geometry.fingers.push(DeviceRect {
            device: device.to_string(),
            rect: rect(x, 0, x + 200, 1000),
            ..Default::default()
        });
    }
    Cell {
        name: name.into(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

/// `value` within the last bits that the network's solve leaves.
fn near(value: f64, want: f64) {
    assert!((value - want).abs() < 1e-12, "{value}, not {want}");
}

/// A mirror bank: M1 of one finger and M2 of three in parallel on y, and M3
/// of two on z, of which M1's one carries 2 mA, and each other finger 1 mA.
/// The sources stand 10 ohms from vss's pin, and M2's 10, 20 and 30; y
/// couples to g and to vss by 0.4 fF, and z by 0.2 fF, 0.1 fF a finger.
fn bank() -> Layout {
    let mut bank = Layout {
        devices: vec![
            mosfet("M1", ["y", "g", "vss"], 1),
            mosfet("M2", ["y", "g", "vss"], 3),
            mosfet("M3", ["z", "g", "vss"], 2),
        ],
        intents: vec![matched(&["M1", "M2", "M3"], BOTH)],
        ports: vec!["g", "y", "z", "vss"],
        currents: vec![("M1", 2e-3), ("M2", 3e-3), ("M3", 2e-3)],
        ..Default::default()
    };
    // The cards' order says nothing of whose they are.
    for (device, card, nodes) in [
        ("M2", "X1", ["y", "g", "vss.a1"]),
        ("M3", "X2", ["z", "g", "vss.b1"]),
        ("M2", "X3", ["y", "g", "vss.c1"]),
        ("M1", "X4", ["y", "g", "vss.d1"]),
        ("M3", "X5", ["z", "g", "vss.e1"]),
        ("M2", "X6", ["y", "g", "vss.f1"]),
    ] {
        bank.finger(device, card, nodes);
    }
    bank.wire(&[
        "R1 vss vss.a1 10",
        "R2 vss vss.b1 10",
        "R3 vss vss.c1 20",
        "R4 vss vss.d1 10",
        "R5 vss vss.e1 10",
        "R6 vss vss.f1 30",
        "C1 y g 0.4f",
        "C2 y vss 0.4f",
        "C3 z g 0.2f",
        "C4 z vss 0.2f",
    ]);
    bank
}

/// A bank with a member in parallel is compared whole: each member's drops
/// by its own cards at its own current per finger, 20 mV of M1's one at 2
/// mA and 10 ohms, and of M2's three at 1 mA and 20 ohms in the mean, and 10
/// mV of M3's; and the coupling of M1 and M2 as one element of their four
/// fingers, never of one with the other.
#[test]
fn a_bank_with_a_parallel_member_is_compared() {
    let bank = bank();
    let (unchecked, compared, short) = bank.rule(DROPS);
    // On g and on vss, each two of three.
    assert_eq!((unchecked.as_str(), compared), ("", 6));
    let limit = |a: f64, b: f64| 0.1 * SIGMA * ((1.0 / a + 1.0 / b) / 2.0).sqrt();
    assert!(limit(1.0, 2.0) < 10e-3 && limit(3.0, 2.0) < 10e-3);
    let [(m1, v1, m3, v3), (m2, v2, also, _)] = &short[..] else {
        panic!("{short:?}")
    };
    assert_eq!(
        [m1.as_str(), m3.as_str(), m2.as_str(), also.as_str()],
        ["M1", "M3", "M2", "M3"]
    );
    near(*v1, 20e-3);
    near(*v2, 20e-3);
    near(*v3, 10e-3);
    let coupled = bank.report().unwrap();
    let coupling = &coupled.groups[0].rules[1];
    assert_eq!(
        (coupling.rule.as_str(), coupling.compared, coupling.passive),
        (COUPLING, 2, false)
    );
    assert!(coupling.shortfalls.is_empty(), "{coupling:?}");
    let worst = &coupling.worst;
    assert_eq!(
        (worst.net.as_str(), worst.member.as_str()),
        ("g", "{M1+M2}")
    );
    assert_eq!(worst.member_devices, ["M1", "M2"]);
    assert_eq!(worst.other_devices, ["M3"]);
}

/// A member wired worse on purpose fails: M1's source 100 ohms away, which
/// moves its own mean alone, and y coupled to g by 0.8 fF, 0.2 fF a finger.
#[test]
fn a_member_wired_worse_fails() {
    let mut far = bank();
    far.lines.retain(|line| !line.starts_with("R4 "));
    far.wire(&["R4 vss vss.d1 100"]);
    let (_, _, short) = far.rule(DROPS);
    let named: Vec<(&str, &str)> = (short.iter())
        .map(|(member, _, other, _)| (member.as_str(), other.as_str()))
        .collect();
    assert_eq!(named, [("M1", "M2"), ("M1", "M3"), ("M2", "M3")]);
    near(short[0].1, 200e-3);
    near(short[0].3, 20e-3);

    let mut coupled = bank();
    coupled.wire(&["C5 y g 0.4f"]);
    let (_, compared, short) = coupled.rule(COUPLING);
    assert_eq!((compared, short.len()), (2, 1));
    let (element, value, other, other_value) = &short[0];
    assert_eq!((element.as_str(), other.as_str()), ("{M1+M2}", "M3"));
    near(*value, 0.2);
    near(*other_value, 0.1);
}

/// A MOSFET in parallel with an element outside the group, the top's or a
/// placed block's, leaves the coupling unchecked, as the capacitance is its
/// too, and the drops measured; one on the element's drain with another gate
/// is a load as any.
#[test]
fn a_parallel_mosfet_outside_the_group_leaves_the_coupling_unchecked() {
    let mut outside = bank();
    outside.devices.push(mosfet("M4", ["z", "g", "vss"], 1));
    outside.currents.push(("M4", 1e-3));
    outside.finger("M4", "X7", ["z", "g", "vss.b1"]);
    let (why, compared, _) = outside.rule(COUPLING);
    assert_eq!(compared, 0);
    assert_eq!(
        why,
        "M4 is on g and z too, outside the group: the capacitance between those nets is of its \
         units as well as M3's, so it gives no coupling per unit of the group's; M4 is on vss \
         and z too, outside the group: the capacitance between those nets is of its units as \
         well as M3's, so it gives no coupling per unit of the group's"
    );
    assert_eq!(outside.rule(DROPS), (String::new(), 6, Vec::new()));
    let found = outside.report().unwrap();
    // M4's 1 mA at vss.b1 beside M3's: 20 and 10 mV in the mean.
    near(found.groups[0].rules[0].worst.other_value, 15e-3);

    let mut placed = bank();
    placed.leaf = true;
    placed.currents.push(("XX1.M1", 1e-3));
    placed.points.push(("X7".into(), placed.fingers.len()));
    placed.wire(&["X7 y g vss.a1 vss nfet"]);
    let (why, _, _) = placed.rule(COUPLING);
    assert!(
        why.starts_with("X1/M1 is on g and y too, outside the group:"),
        "{why}"
    );
    // X1/M1's own 1 mA at vss.a1, 10 ohms from the pin, beside M2's there: 20,
    // 20 and 30 mV in M2's mean.
    let (why, _, short) = placed.rule(DROPS);
    assert_eq!(why, "");
    let (member, value, _, _) = &short[1];
    assert_eq!(member, "M2");
    near(*value, 70e-3 / 3.0);

    let mut load = bank();
    load.devices.push(mosfet("M4", ["z", "h", "vss"], 1));
    load.finger("M4", "X7", ["z", "h", "vss.b1"]);
    assert_eq!(load.rule(COUPLING).0, "");
}

/// A group of one element has no coupling to compare, whatever is in
/// parallel with it outside the group, and its members' drops.
#[test]
fn a_group_of_one_element_passes() {
    let mut one = bank();
    one.intents = vec![matched(&["M1", "M2"], BOTH)];
    assert_eq!(one.rule(COUPLING), (String::new(), 0, Vec::new()));
    assert_eq!(one.rule(DROPS), (String::new(), 3, Vec::new()));
}

/// The fingers of an element pass 64 bits where each member's own do not:
/// their sum is whole, and the coupling per finger is nothing.
#[test]
fn an_elements_fingers_are_summed_whole() {
    let mut wide = bank();
    for device in &mut wide.devices {
        if let Some(device::Kind::Mosfet(m)) = &mut device.kind {
            (m.fingers, m.multiplier) = (i32::MAX, i32::MAX);
        }
    }
    wide.devices.push(mosfet("M4", ["y", "g", "vss"], i32::MAX));
    if let Some(device::Kind::Mosfet(m)) = &mut wide.devices[3].kind {
        m.multiplier = i32::MAX;
    }
    let coupling = &[Electrical::EQUAL_COUPLING_PER_UNIT];
    wide.intents = vec![matched(&["M1", "M2", "M3", "M4"], coupling)];
    let found = wide.report().unwrap();
    let worst = &found.groups[0].rules[0].worst;
    let fingers = 3 * i128::from(i32::MAX) * i128::from(i32::MAX);
    assert_eq!(worst.value.max(worst.other_value), worst.other_value);
    near(worst.value * fingers as f64, 0.4);
}

/// M1 and M2 source 1 mA each into `tail`, and M3 and M4, diodes in
/// parallel on it, sink 1 and 3 mA, each at one of the pair's sources, 10
/// ohms from its pin: a pair whose drops read the current of MOSFETs in
/// parallel that are none of its members.
fn beside() -> Layout {
    let mut beside = Layout {
        devices: vec![
            mosfet("M1", ["outp", "inp", "tail"], 1),
            mosfet("M2", ["outn", "inn", "tail"], 1),
            mosfet("M3", ["tail", "tail", "vss"], 1),
            mosfet("M4", ["tail", "tail", "vss"], 1),
        ],
        intents: vec![matched(&["M1", "M2"], &[Electrical::WIRING_DROP_MATCH])],
        ports: vec!["inp", "inn", "outp", "outn", "tail", "vss"],
        currents: vec![("M1", 1e-3), ("M2", 1e-3), ("M3", 1e-3), ("M4", 3e-3)],
        ..Default::default()
    };
    beside.finger("M1", "X1", ["outp", "inp", "tail.a1"]);
    beside.finger("M2", "X2", ["outn", "inn", "tail.b1"]);
    beside.finger("M3", "X3", ["tail.a1", "tail.a1", "vss"]);
    beside.finger("M4", "X4", ["tail.b1", "tail.b1", "vss"]);
    beside.wire(&["R1 tail tail.a1 10", "R2 tail tail.b1 10"]);
    beside
}

/// Each MOSFET in parallel takes its own current, 1 and 3 mA, where an equal
/// share of their 4 mA read both sources at -10 mV; also of one wired the
/// other way round.
#[test]
fn mosfets_in_parallel_take_their_own_currents() {
    let taken = |layout: &Layout| {
        let found = layout.report().unwrap();
        let worst = &found.groups[0].rules[0].worst;
        near(worst.value, 0.0);
        near(worst.other_value, -20e-3);
    };
    taken(&beside());
    let mut turned = beside();
    turned.devices[3] = mosfet("M4", ["vss", "tail", "tail"], 1);
    turned.currents[3] = ("M4", -3e-3);
    taken(&turned);
}

/// The drops of a group whose nets hold MOSFETs in parallel that are none of
/// its members need their owners: without a point or the cells they are
/// unchecked, with why, and no spread is asked for; and evidence that
/// contradicts itself fails the check, a device without its cards too, where
/// the cells aren't given either.
#[test]
fn a_group_beside_parallel_mosfets_needs_whose_their_cards_are() {
    let apart = "the cards of M3 and M4, in parallel on the same nets, can't be told apart";
    let unchecked = |layout: &Layout| {
        let (why, compared, _) = layout.rule(DROPS);
        assert_eq!(compared, 0);
        let mut unread = layout.readings();
        unread.sigmas.clear();
        let evidence = layout.evidence().unwrap();
        let planned = report::plan_calibrations(&layout.package(), &pdk(), &evidence, &unread);
        assert_eq!(planned.unwrap(), []);
        why
    };
    let mut no_point = beside();
    no_point.points.remove(3);
    assert_eq!(
        unchecked(&no_point),
        format!("{apart}, as the extraction gives the card X4 no point")
    );
    let mut no_cells = beside();
    no_cells.without_cells = true;
    assert_eq!(
        unchecked(&no_cells),
        format!("{apart}, as the layout's cells, whose units hold the cards' points, aren't given")
    );

    let refused = |layout: &Layout| layout.report().unwrap_err();
    let mirror = |words: String| Raised::new(MIRROR_ERROR, words);
    let mut both = beside();
    both.points[3].1 = 2;
    assert_eq!(
        refused(&both),
        mirror(format!(
            "M1+M2: {apart}: the points of the cards X3 and X4 are in one unit, of M3"
        ))
    );
    let mut elsewhere = beside();
    elsewhere.points[3].1 = 1;
    assert_eq!(
        refused(&elsewhere),
        mirror(format!(
            "M1+M2: {apart}: the point of the card X4, (2500, 0) nm, is in a unit of M2"
        ))
    );
    let mut misrecorded = beside();
    misrecorded.fingers[3].0 = "M1";
    let words = refused(&misrecorded).words;
    assert!(
        words.starts_with(&format!("M1+M2: {apart}: top: its fingers aren't the ")),
        "{words}"
    );
    for without_cells in [false, true] {
        let mut lost = beside();
        lost.without_cells = without_cells;
        lost.lines.retain(|line| !line.starts_with("X4 "));
        assert_eq!(
            refused(&lost),
            mirror(
                "M1+M2: the extracted netlist has 1 card of M3 and M4, in parallel on the same \
                 nets, whose fingers are 2"
                    .into()
            )
        );
        lost.lines.retain(|line| !line.starts_with("X3 "));
        assert_eq!(
            refused(&lost),
            mirror(
                "tail: the extracted netlist has 0 cards of M3 and M4, in parallel on the same \
                 nets, whose fingers are 2"
                    .into()
            )
        );
    }
    // Of another cell, whose cards nothing but a missing one mixes up.
    let mut thick = beside();
    if let Some(device::Kind::Mosfet(m)) = &mut thick.devices[3].kind {
        m.cell = "nfet_thick".into();
    }
    thick.lines[3] = "X4 tail.b1 tail.b1 vss vss nfet_thick".into();
    assert_eq!(thick.rule(DROPS).0, "");
    thick.lines.remove(3);
    assert_eq!(
        refused(&thick),
        mirror(
            "tail: the extracted netlist has 0 cards of M4, in parallel on the same nets, whose \
             fingers are 1"
                .into()
        )
    );
}

/// A group of passives asks for whose the cards of MOSFETs in parallel on
/// its nets are, as their current is on its wires.
#[test]
fn a_group_of_passives_beside_parallel_mosfets_needs_whose_their_cards_are() {
    let resistor = |name: &str, a: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: "tail".into(),
            body: "vss".into(),
            cell: "rcell".into(),
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut loads = beside();
    loads
        .devices
        .splice(..2, [resistor("R1", "outp"), resistor("R2", "outn")]);
    loads.currents.splice(..2, [("R1", 1e-3), ("R2", 1e-3)]);
    loads.intents = vec![matched(&["R1", "R2"], &[Electrical::WIRING_DROP_MATCH])];
    loads.fingers.drain(..2);
    loads.points.drain(..2);
    for (_, at) in &mut loads.points {
        *at -= 2;
    }
    loads.lines.splice(
        ..2,
        ["XR1 outp tail.a1 vss rcell", "XR2 outn tail.b1 vss rcell"].map(String::from),
    );
    let found = loads.report().unwrap();
    let worst = &found.groups[0].rules[0].worst;
    // Each end's drop of the volt across it: M3's 1 mA and R1's own into
    // tail.a1, and M4's 3 mA and R2's into tail.b1.
    near(worst.value, 0.0);
    near(worst.other_value, 20e-3);
    loads.points.remove(0);
    assert_eq!(
        loads.rule(DROPS).0,
        "the cards of M3 and M4, in parallel on the same nets, can't be told apart, as the \
         extraction gives the card X3 no point"
    );
}

/// A dummy in parallel with a device takes none of its current, and is none
/// of its cards, though the schematic has the one device on their nets: M3,
/// at tail.a1, sinks its 1 mA whole, and a dummy at tail.b1 nothing. Without
/// the cells no dummy is known, and the two cards are M3's.
#[test]
fn a_dummy_in_parallel_with_a_device_takes_none_of_its_current() {
    let mut dummied = beside();
    dummied.devices.remove(3);
    dummied.currents.remove(3);
    dummied.fingers[3].0 = "";
    dummied.dummies = vec![mosfet("MDUMMY0", ["tail", "tail", "vss"], 1)];
    let found = dummied.report().unwrap();
    let worst = &found.groups[0].rules[0].worst;
    near(worst.value, 0.0);
    near(worst.other_value, 10e-3);

    let mut no_point = dummied.clone();
    no_point.points.remove(3);
    assert_eq!(
        no_point.rule(DROPS).0,
        "the cards of M3 and MDUMMY0, in parallel on the same nets, can't be told apart, as the \
         extraction gives the card X4 no point"
    );
    dummied.without_cells = true;
    assert_eq!(dummied.rule(DROPS), (String::new(), 1, Vec::new()));
}

/// MA and MB, each other's mirror image, in parallel from y to s, and MT, on
/// the axis, from s, whose drain MA's source stands `ohms` from, and MB's 10:
/// a block of no matched group, whose parasitics are to be symmetric.
fn halves(ohms: f64) -> Layout {
    let mut halves = Layout {
        devices: vec![
            mosfet("MA", ["y", "g", "s"], 1),
            mosfet("MB", ["y", "g", "s"], 1),
            mosfet("MT", ["s", "b", "vss"], 1),
        ],
        intents: vec![
            intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "MA".into(),
                b: "MB".into(),
                ..Default::default()
            }))),
            intent(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                capacitance: true,
                resistance: true,
                ..Default::default()
            }))),
        ],
        ports: vec!["y", "g", "b", "vss"],
        ..Default::default()
    };
    halves.finger("MA", "X1", ["y", "g", "s.a1"]);
    halves.finger("MB", "X2", ["y", "g", "s.b1"]);
    halves.finger("MT", "X3", ["s.t1", "b", "vss"]);
    halves.wire(&[&format!("R1 s.t1 s.a1 {ohms}"), "R2 s.t1 s.b1 10"]);
    halves
}

/// The pairs' resistances name a terminal by its card's owner, so that a
/// large imbalance between two halves in parallel fails with no matched
/// group, where a name of both was its own mirror image. A dummy in parallel
/// with them is no terminal of either's, wherever it stands.
#[test]
fn an_imbalance_between_parallel_halves_fails() {
    let alike = halves(10.0).report().unwrap();
    assert_eq!(alike.compared, 1, "{alike:?}");
    assert!(alike.mismatches.is_empty());
    let mut dummied = halves(10.0);
    dummied.dummies = vec![mosfet("MDUMMY0", ["y", "g", "s"], 1)];
    dummied.finger("", "X4", ["y", "g", "s.d1"]);
    dummied.wire(&["R3 s.t1 s.d1 500"]);
    let dummied = dummied.report().unwrap();
    assert_eq!(dummied.compared, 1, "{dummied:?}");
    assert!(dummied.mismatches.is_empty());
    let found = halves(100.0).report().unwrap();
    let [mismatch] = &found.mismatches[..] else {
        panic!("{found:?}")
    };
    assert_eq!(
        (mismatch.quantity.as_str(), mismatch.mirror.as_str()),
        (
            "resistance on s between MA.s and MT.d",
            "resistance on s between MB.s and MT.d"
        )
    );
    near(mismatch.value, 100.0);
    near(mismatch.mirror_value, 10.0);
    assert_eq!(mismatch.devices, ["MA", "MT"]);
}

/// Where whose a card is isn't known, a comparison of resistances that the
/// block asks for fails, naming what is missing, and never takes the halves
/// for one; and one that it doesn't ask for needs none.
#[test]
fn the_resistances_of_parallel_halves_need_whose_their_cards_are() {
    let apart = "the cards of MA and MB, in parallel on the same nets, can't be told apart";
    let on_g = |why: &str| {
        Raised::new(
            MIRROR_ERROR,
            format!("the resistances on g can't be compared: {why}"),
        )
    };
    let mut no_point = halves(100.0);
    no_point.points.remove(0);
    assert_eq!(
        no_point.report().unwrap_err(),
        on_g(&format!(
            "{apart}, as the extraction gives the card X1 no point"
        ))
    );
    let mut no_cells = halves(100.0);
    no_cells.without_cells = true;
    assert_eq!(
        no_cells.report().unwrap_err(),
        on_g(&format!(
            "{apart}, as the layout's cells, whose units hold the cards' points, aren't given"
        ))
    );
    let mut no_cards = halves(100.0);
    no_cards.lines.drain(..2);
    assert_eq!(
        no_cards.report().unwrap_err(),
        on_g(
            "the extracted netlist has 0 cards of MA and MB, in parallel on the same nets, whose \
             fingers are 2"
        )
    );
    if let Some(intent::Kind::MirrorParasitics(asked)) = &mut no_cells.intents[1].kind {
        asked.resistance = false;
    }
    assert_eq!(no_cells.report().unwrap().compared, 0);
}

/// The planner asks for the spread that the report's drops read.
#[test]
fn the_planner_asks_for_a_banks_spread() {
    let bank = bank();
    let planned = report::plan_calibrations(
        &bank.package(),
        &pdk(),
        &bank.evidence().unwrap(),
        &bank.readings(),
    );
    let members = ["M1", "M2", "M3"].map(String::from);
    assert_eq!(
        planned.unwrap(),
        [Request::Sigma {
            unit: bank.unit(),
            amperes: bank.per_finger(&members),
        }]
    );
}
