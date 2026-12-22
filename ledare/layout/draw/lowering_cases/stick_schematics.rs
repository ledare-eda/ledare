// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schematics, PDK descriptors and parameters of the Stick cases whose
//! lowering tests moved here from `ledare/layout/stick/cases/` (proposals/done/
//! layout_in_rust.md, step 17): capacitors (`centred_on`), frames (`top`, `bottom`,
//! `wide`), landings (`track`), crossings (`latch_below_resets`, `quad`),
//! widths (`neighbours`, `stacked_pads`, `square`, `square_small`), and dummy
//! switches (`stepped`). Each schematic is built by the schematic scripts'
//! host's `Netlist` of the PDK's classes (`pdk_classes`, `procedural_finish`),
//! reusing `rows_cases::declared`'s port and intent helpers.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use cases_rust_proto::ledare::layout::stick::cases::CaseParameters;
use circuit_rust_proto::ledare::{Package, Port, port};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, DeclaredPort, DummySwitch, ParasiticSymmetry, declared_intent,
};
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::declared::{ground, inout, input, output, symmetric};
use rows_cases::descriptor;
use tech::Tech;

/// The tap distance at which Ledare's fixtures whose subject isn't the tap
/// distance draw `sky130A` (tap_distance_testing.py's
/// `FIXTURE_TAP_DISTANCE_NM`): 15 um, as Magic's `drc(full)` codes LU.2/LU.3.
const SKY130A_FIXTURE_TAP_DISTANCE_NM: i64 = 15_000;

/// The PDK descriptor of `pdk`, with `sky130A`'s latch-up distance steps set
/// to 15 um where `at_fixture_tap_distance` is true
/// (tap_distance_testing.py's `fixture_pdk`).
pub fn pdk_descriptor(pdk: &str, at_fixture_tap_distance: bool) -> PdkDescriptor {
    let mut desc = descriptor(pdk);
    if at_fixture_tap_distance
        && pdk == "sky130A"
        && let Some(signoff) = desc.signoff.as_option_mut()
        && let Some(tap) = signoff.tap_distance.as_option_mut()
        && let Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(limits)) = &mut tap.answer
    {
        for rule in &mut limits.rules {
            for step in &mut rule.steps {
                step.distance_nm = SKY130A_FIXTURE_TAP_DISTANCE_NM;
            }
        }
    }
    desc
}

/// Which schematic a Stick case draws.
#[derive(Clone, Copy, Debug)]
pub enum Schematic {
    CapacitorOver,
    TwoStages { capacitor: (i64, i64), strips: i32 },
    LandingTrack,
    Latch,
    LatchBelowResets,
    Quad,
    WidthSwitch { fingers: i32 },
    DummySwitchStepped,
}

/// How a case's `CaseParameters` are built on a PDK's rules.
#[derive(Clone, Copy, Debug)]
pub enum Parameters {
    Empty,
    Stepped,
    WidthFixed { fingers: i32, width: i32 },
    WidthTwoCuts { fingers: i32 },
}

/// One Stick case's diagram, schematic, parameters and tap-distance flag
/// (fixture_goldens.py's `Fixture`).
#[derive(Clone, Copy, Debug)]
pub struct CaseSpec {
    pub diagram: &'static str,
    pub schematic: Schematic,
    pub parameters: Parameters,
    pub at_fixture_tap_distance: bool,
}

impl CaseSpec {
    pub fn pdk(&self, pdk: &str) -> PdkDescriptor {
        pdk_descriptor(pdk, self.at_fixture_tap_distance)
    }

    pub fn parameters(&self, tech: &Tech) -> CaseParameters {
        match self.parameters {
            Parameters::Empty => CaseParameters::default(),
            Parameters::Stepped => CaseParameters {
                stepped: Some(true),
                ..Default::default()
            },
            Parameters::WidthFixed { fingers, width } => CaseParameters {
                fingers: Some(fingers),
                width: Some(width),
                ..Default::default()
            },
            Parameters::WidthTwoCuts { fingers } => CaseParameters {
                fingers: Some(fingers),
                width: Some(i32::try_from(two_cuts_width(tech)).expect("width fits in i32")),
                ..Default::default()
            },
        }
    }

    pub fn package(&self, pdk: &str) -> Package {
        let desc = self.pdk(pdk);
        match self.schematic {
            Schematic::CapacitorOver => capacitor_over(desc),
            Schematic::TwoStages { capacitor, strips } => two_stages(desc, capacitor, strips),
            Schematic::LandingTrack => landing_track(desc),
            Schematic::Latch => latch(desc),
            Schematic::LatchBelowResets => latch_below_resets(desc),
            Schematic::Quad => quad(desc),
            Schematic::WidthSwitch { fingers } => width_switch(desc, fingers),
            Schematic::DummySwitchStepped => dummy_switch_stepped(desc),
        }
    }
}

pub fn capacitors_over() -> CaseSpec {
    CaseSpec {
        diagram: "capacitors_over.stk",
        schematic: Schematic::CapacitorOver,
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn frames_top() -> CaseSpec {
    CaseSpec {
        diagram: "frames_top.stk",
        schematic: Schematic::TwoStages {
            capacitor: (6, 5),
            strips: 1,
        },
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn frames_bottom() -> CaseSpec {
    CaseSpec {
        diagram: "frames_bottom.stk",
        schematic: Schematic::TwoStages {
            capacitor: (6, 5),
            strips: 1,
        },
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn frames_wide() -> CaseSpec {
    CaseSpec {
        diagram: "frames_top.stk",
        schematic: Schematic::TwoStages {
            capacitor: (5, 6),
            strips: 12,
        },
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn landings_track() -> CaseSpec {
    CaseSpec {
        diagram: "landings_track.stk",
        schematic: Schematic::LandingTrack,
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn crossings_latch() -> CaseSpec {
    CaseSpec {
        diagram: "crossings_latch.stk",
        schematic: Schematic::Latch,
        parameters: Parameters::Empty,
        at_fixture_tap_distance: false,
    }
}

pub fn crossings_latch_below_resets() -> CaseSpec {
    CaseSpec {
        diagram: "crossings_latch_below_resets.stk",
        schematic: Schematic::LatchBelowResets,
        parameters: Parameters::Empty,
        at_fixture_tap_distance: true,
    }
}

pub fn crossings_quad() -> CaseSpec {
    CaseSpec {
        diagram: "crossings_quad.stk",
        schematic: Schematic::Quad,
        parameters: Parameters::Empty,
        at_fixture_tap_distance: true,
    }
}

pub fn widths_neighbours() -> CaseSpec {
    CaseSpec {
        diagram: "widths_neighbours.stk",
        schematic: Schematic::WidthSwitch { fingers: 32 },
        parameters: Parameters::WidthFixed {
            fingers: 32,
            width: 2400,
        },
        at_fixture_tap_distance: true,
    }
}

pub fn widths_stacked_pads() -> CaseSpec {
    CaseSpec {
        diagram: "widths_stacked_pads.stk",
        schematic: Schematic::WidthSwitch { fingers: 32 },
        parameters: Parameters::WidthFixed {
            fingers: 32,
            width: 2400,
        },
        at_fixture_tap_distance: true,
    }
}

pub fn widths_square() -> CaseSpec {
    CaseSpec {
        diagram: "widths_square.stk",
        schematic: Schematic::WidthSwitch { fingers: 32 },
        parameters: Parameters::WidthTwoCuts { fingers: 32 },
        at_fixture_tap_distance: true,
    }
}

pub fn widths_square_small() -> CaseSpec {
    CaseSpec {
        diagram: "widths_square_small.stk",
        schematic: Schematic::WidthSwitch { fingers: 6 },
        parameters: Parameters::WidthTwoCuts { fingers: 6 },
        at_fixture_tap_distance: true,
    }
}

pub fn dummy_switches_stepped() -> CaseSpec {
    CaseSpec {
        diagram: "dummy_switches.stk",
        schematic: Schematic::DummySwitchStepped,
        parameters: Parameters::Stepped,
        at_fixture_tap_distance: false,
    }
}

/// As wide as a via2's pads hold 2 x 2 cuts at their space, on the grid
/// (widths.py's `two_cuts`).
pub fn two_cuts_width(tech: &Tech) -> i64 {
    let cut = tech.cut("via2").expect("via2");
    let inset =
        devices::primitives::array_inset(tech, "via2", &["m2", "m3"], None).expect("array inset");
    let least = 2 * cut.size_nm + cut.space_nm + 2 * inset;
    let step = 2 * tech.grid();
    -((-least).div_euclid(step)) * step
}

fn core_min_length(desc: &PdkDescriptor) -> i64 {
    let core = desc
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core device class");
    let nmos = core.nmos.as_option().map_or(0, |c| c.min_length_nm);
    let pmos = core.pmos.as_option().map_or(0, |c| c.min_length_nm);
    nmos.max(pmos)
}

fn supply(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SUPPLY.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn clock(name: &str, complement: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INPUT.into(),
            role: port::Role::CLOCK.into(),
            complement: complement.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn parasitic_symmetry() -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::ParasiticSymmetry(Box::new(
            ParasiticSymmetry {
                capacitance: true,
                resistance: true,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn dummy_switch_intent(
    dummy: &str,
    switch: &str,
    node: &str,
    numerator: i64,
    denominator: i64,
) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::DummySwitch(Box::new(
            DummySwitch {
                dummy: dummy.into(),
                switch: switch.into(),
                node: node.into(),
                numerator,
                denominator,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn mos_pins(d: &str, g: &str, s: &str, b: &str) -> BTreeMap<String, Connected> {
    [("d", d), ("g", g), ("s", s), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn cap_pins(a: &str, b: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn res_pins(a: &str, b: &str, body: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b), ("body", body)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn capacitor_over(desc: PdkDescriptor) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let cap = classes
        .capacitor_class("mim")
        .expect("mim")
        .capacitor(6000, 5000, 1)
        .expect("capacitor");
    let unit = classes
        .resistor_class("poly_high")
        .expect("poly_high")
        .resistor(4000, None, 1)
        .expect("resistor");
    let mut netlist = Netlist::default();
    netlist
        .place_device("CC", cap, &cap_pins("z", "out"))
        .expect("CC");
    netlist
        .place_device("RZ", unit, &res_pins("x", "z", "vss"))
        .expect("RZ");
    netlist
        .build("capacitor_over", &[inout("out"), inout("x"), ground("vss")])
        .expect("capacitor_over")
}

fn two_stages(desc: PdkDescriptor, capacitor: (i64, i64), strips: i32) -> Package {
    let least = core_min_length(&desc);
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let mos = |nmos: bool, width: i64| {
        let size = MosfetSize {
            width_nm: width.into(),
            length_nm: least,
            fingers: 2,
            multiplier: 1,
        };
        if nmos {
            core.nmos(size).expect("nmos")
        } else {
            core.pmos(size).expect("pmos")
        }
    };
    netlist
        .place_device(
            "MP1",
            mos(false, 2000),
            &mos_pins("x", "bias", "vdd", "vdd"),
        )
        .expect("MP1");
    netlist
        .place_device("MN1", mos(true, 2000), &mos_pins("x", "inp", "vss", "vss"))
        .expect("MN1");
    netlist
        .place_device(
            "MP2",
            mos(false, 4000),
            &mos_pins("out", "bias", "vdd", "vdd"),
        )
        .expect("MP2");
    netlist
        .place_device("MN2", mos(true, 4000), &mos_pins("out", "x", "vss", "vss"))
        .expect("MN2");
    let cap = classes
        .capacitor_class("mim")
        .expect("mim")
        .capacitor(capacitor.0 * 1000, capacitor.1 * 1000, 1)
        .expect("CC");
    netlist
        .place_device("CC", cap, &cap_pins("z", "out"))
        .expect("CC");
    let res = classes
        .resistor_class("poly_high")
        .expect("poly_high")
        .resistor(4000, None, strips)
        .expect("RZ");
    netlist
        .place_device("RZ", res, &res_pins("x", "z", "vss"))
        .expect("RZ");
    netlist
        .build(
            "two_stages",
            &[
                supply("vdd"),
                input("bias"),
                input("inp"),
                output("out"),
                ground("vss"),
            ],
        )
        .expect("two_stages")
}

fn landing_track(desc: PdkDescriptor) -> Package {
    let least = core_min_length(&desc);
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let m0 = core
        .nmos(MosfetSize {
            width_nm: 24_000.into(),
            length_nm: 1000,
            fingers: 12,
            multiplier: 1,
        })
        .expect("M0");
    let m5 = core
        .nmos(MosfetSize {
            width_nm: 4000.into(),
            length_nm: 1000,
            fingers: 2,
            multiplier: 1,
        })
        .expect("M5");
    let m1 = core
        .nmos(MosfetSize {
            width_nm: 4000.into(),
            length_nm: least,
            fingers: 4,
            multiplier: 1,
        })
        .expect("M1");
    netlist
        .place_device("M0", m0, &mos_pins("tail", "ibias", "vss", "vss"))
        .expect("M0");
    netlist
        .place_device("M5", m5, &mos_pins("ibias", "ibias", "vss", "vss"))
        .expect("M5");
    netlist
        .place_device("M1", m1, &mos_pins("x", "x", "tail", "vss"))
        .expect("M1");
    netlist
        .build(
            "landing_track",
            &[inout("x"), inout("ibias"), ground("vss")],
        )
        .expect("landing_track")
}

struct CrossingMos<'a> {
    name: &'a str,
    nmos: bool,
    finger_width_nm: i64,
    fingers: i32,
    multiplier: i32,
    pins: [&'a str; 4],
}

fn crossing_block(
    name: &str,
    desc: PdkDescriptor,
    devices: &[CrossingMos<'_>],
    internal: &[&str],
    pairs: &[(&str, &str)],
) -> Package {
    let least = core_min_length(&desc);
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let mut netlist = Netlist::default();
    let mut nets: BTreeSet<&str> = BTreeSet::new();
    for dev in devices {
        let size = MosfetSize {
            width_nm: (dev.finger_width_nm * i64::from(dev.fingers)).into(),
            length_nm: least,
            fingers: dev.fingers,
            multiplier: dev.multiplier,
        };
        let kind = if dev.nmos {
            core.nmos(size).expect("nmos")
        } else {
            core.pmos(size).expect("pmos")
        };
        let [d, g, s, b] = dev.pins;
        netlist
            .place_device(dev.name, kind, &mos_pins(d, g, s, b))
            .expect(dev.name);
        nets.extend(dev.pins);
    }
    for &(a, b) in pairs {
        for intent in [symmetric(a, b), parasitic_symmetry()] {
            let expanded = procedural_finish::intents::expand(&intent).expect("intent");
            netlist.add_intents(&expanded);
        }
    }
    let ports: Vec<DeclaredPort> = nets
        .into_iter()
        .filter(|net| !internal.contains(net))
        .map(|net| match net {
            "vdd" => supply(net),
            "vss" => ground(net),
            _ => inout(net),
        })
        .collect();
    netlist.build(name, &ports).expect(name)
}

fn latch(desc: PdkDescriptor) -> Package {
    let devices = [
        CrossingMos {
            name: "M1",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["q", "qb", "vss", "vss"],
        },
        CrossingMos {
            name: "M2",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["qb", "q", "vss", "vss"],
        },
        CrossingMos {
            name: "M3",
            nmos: false,
            finger_width_nm: 2000,
            fingers: 1,
            multiplier: 1,
            pins: ["q", "qb", "vdd", "vdd"],
        },
        CrossingMos {
            name: "M4",
            nmos: false,
            finger_width_nm: 2000,
            fingers: 1,
            multiplier: 1,
            pins: ["qb", "q", "vdd", "vdd"],
        },
    ];
    crossing_block("latch", desc, &devices, &[], &[("M1", "M2"), ("M3", "M4")])
}

fn latch_below_resets(desc: PdkDescriptor) -> Package {
    let devices = [
        CrossingMos {
            name: "M1",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["q", "qb", "vss", "vss"],
        },
        CrossingMos {
            name: "M2",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["qb", "q", "vss", "vss"],
        },
        CrossingMos {
            name: "M3",
            nmos: false,
            finger_width_nm: 2000,
            fingers: 1,
            multiplier: 1,
            pins: ["q", "qb", "vdd", "vdd"],
        },
        CrossingMos {
            name: "M4",
            nmos: false,
            finger_width_nm: 2000,
            fingers: 1,
            multiplier: 1,
            pins: ["qb", "q", "vdd", "vdd"],
        },
        CrossingMos {
            name: "M7",
            nmos: false,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["q", "clk", "vdd", "vdd"],
        },
        CrossingMos {
            name: "M8",
            nmos: false,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["qb", "clk", "vdd", "vdd"],
        },
    ];
    crossing_block(
        "latch_below_resets",
        desc,
        &devices,
        &[],
        &[("M1", "M2"), ("M3", "M4"), ("M7", "M8")],
    )
}

fn quad(desc: PdkDescriptor) -> Package {
    let devices = [
        CrossingMos {
            name: "M0",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 2,
            multiplier: 1,
            pins: ["t", "bias", "vss", "vss"],
        },
        CrossingMos {
            name: "M1",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 2,
            multiplier: 4,
            pins: ["o1", "i1", "t", "vss"],
        },
        CrossingMos {
            name: "M2",
            nmos: true,
            finger_width_nm: 1000,
            fingers: 2,
            multiplier: 4,
            pins: ["o2", "i2", "t", "vss"],
        },
        CrossingMos {
            name: "M3",
            nmos: false,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["o1", "b", "vdd", "vdd"],
        },
        CrossingMos {
            name: "M4",
            nmos: false,
            finger_width_nm: 1000,
            fingers: 1,
            multiplier: 1,
            pins: ["o2", "b", "vdd", "vdd"],
        },
    ];
    crossing_block(
        "quad",
        desc,
        &devices,
        &["t"],
        &[("M1", "M2"), ("M3", "M4")],
    )
}

fn width_switch(desc: PdkDescriptor, fingers: i32) -> Package {
    let least = core_min_length(&desc);
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let m0 = core
        .nmos(MosfetSize {
            width_nm: (2000 * i64::from(fingers)).into(),
            length_nm: least,
            fingers,
            multiplier: 1,
        })
        .expect("M0");
    let mut netlist = Netlist::default();
    netlist
        .place_device("M0", m0, &mos_pins("out", "g", "vss", "vss"))
        .expect("M0");
    netlist
        .build("width_switch", &[inout("out"), inout("g"), ground("vss")])
        .expect("width_switch")
}

fn dummy_switch_stepped(desc: PdkDescriptor) -> Package {
    let least = core_min_length(&desc);
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let m1 = core
        .nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm: least,
            fingers: 1,
            multiplier: 1,
        })
        .expect("M1");
    let md1 = core
        .nmos(MosfetSize {
            width_nm: 500.into(),
            length_nm: least,
            fingers: 1,
            multiplier: 1,
        })
        .expect("MD1");
    let mut netlist = Netlist::default();
    netlist
        .place_device("M1", m1, &mos_pins("y", "clk", "a", "vss"))
        .expect("M1");
    netlist
        .place_device("MD1", md1, &mos_pins("y", "clkb", "y", "vss"))
        .expect("MD1");
    let expanded = procedural_finish::intents::expand(&dummy_switch_intent("MD1", "M1", "y", 1, 2))
        .expect("dummy switch intent");
    netlist.add_intents(&expanded);
    netlist
        .build(
            "dummy_switch",
            &[
                inout("a"),
                inout("y"),
                clock("clk", "clkb"),
                clock("clkb", "clk"),
                ground("vss"),
            ],
        )
        .expect("dummy_switch")
}
