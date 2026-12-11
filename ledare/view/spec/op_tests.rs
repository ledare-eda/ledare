// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the operating point's join to the schematic: of a capture's
//! plot and its listing's devices, as a session's result and its stage's
//! index hold them, by the simulation's bindings (stages_testing.rs's
//! pools); and of the summary's words and the page's data.

use std::collections::BTreeSet;

use index_rust_proto::ledare::sim::{Bindings, Bound};
use preparation_rust_proto::ledare::spec::{PreparedInvocation, Simulated as Placed};
use result_rust_proto::ledare::sim::{Device, DeviceValue, Devices};
use spec_runner::{compile, protocol};
use stages_testing::{Plot, Session, bound};

use super::*;

/// A listed device of the card `card`, its piece `piece`, of
/// `device_class` and `kind`, of `values`, each its quantity and value.
fn listed(
    card: &[&str],
    piece: &str,
    device_class: &str,
    kind: &str,
    values: &[(&str, f64)],
) -> Device {
    Device {
        card: card.iter().map(|part| part.to_string()).collect(),
        piece: piece.to_string(),
        device_class: device_class.to_string(),
        kind: kind.to_string(),
        values: values
            .iter()
            .map(|(quantity, value)| DeviceValue {
                quantity: quantity.to_string(),
                value: Some(*value),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A MOSFET's piece listed of the card `card`, its piece `piece`, its
/// drain current, its V_DS and its V_DS,sat.
fn mosfet_piece(card: &[&str], piece: &str, id: f64, vds: f64, vdsat: f64) -> Device {
    listed(
        card,
        piece,
        "mosfet",
        "BSIM4",
        &[
            ("id", id),
            ("vgs", 0.7),
            ("vds", vds),
            ("vdsat", vdsat),
            ("vth", 0.5),
            ("gm", 1e-4),
            ("gds", 1e-6),
        ],
    )
}

/// The bindings of a fixture whose block under test is its element `DUT`:
/// the testbench's nets `nets`, the nets inside the DUT's instance
/// `inside`, each its path inside it, the testbench's voltage sources
/// `sources`, and the cards `parts`, each its path and the schematic
/// device's names, the DUT's first.
fn bindings(
    nets: &[&str],
    inside: &[&[&str]],
    sources: &[&str],
    parts: &[(&[&str], &[&str])],
) -> Bindings {
    let within = |path: &[&str]| -> Vec<String> {
        std::iter::once("DUT")
            .chain(path.iter().copied())
            .map(str::to_string)
            .collect()
    };
    Bindings {
        nets: nets.iter().map(|net| bound(&[net], &[net])).collect(),
        part_nets: inside
            .iter()
            .map(|path| {
                let path = within(path);
                let path: Vec<&str> = path.iter().map(String::as_str).collect();
                bound(&path, &path)
            })
            .collect(),
        sources: sources
            .iter()
            .map(|source| bound(&[source], &[source]))
            .collect(),
        parts: parts
            .iter()
            .map(|(card, name)| Bound {
                name: name.iter().map(|part| part.to_string()).collect(),
                path: card.iter().map(|part| part.to_string()).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A capture's plot of `vectors`, each its label and its one value.
fn capture(vectors: &[(&str, f64)]) -> Plot {
    let given: Vec<(&str, Vec<f64>)> = vectors.iter().map(|(l, v)| (*l, vec![*v])).collect();
    let named: Vec<(&str, &[f64])> = given.iter().map(|(l, v)| (*l, v.as_slice())).collect();
    Plot::real("op", &named)
}

/// A directory of the test's own named `name`, made anew.
fn directory(name: &str) -> std::path::PathBuf {
    let found = std::env::var("TEST_TMPDIR")
        .map_or_else(|_| std::env::temp_dir(), std::path::PathBuf::from)
        .join(name);
    let _ = std::fs::remove_dir_all(&found);
    found
}

/// The operating points of one call, `t/0/m/0`, of a simulation of
/// `analyses`, bound by `bindings`, in `session`, in a pool of the test's
/// own directory `name`, as the view reads them.
fn points_of(
    name: &str,
    analyses: &[compile::analysis::Kind],
    bindings: Bindings,
    session: Session,
) -> proto::OperatingPoints {
    points_altered(name, analyses, bindings, session, &|_| {})
}

/// As [`points_of`], after `alter` changes the session's files in its
/// directory, which it is given.
fn points_altered(
    name: &str,
    analyses: &[compile::analysis::Kind],
    bindings: Bindings,
    session: Session,
    alter: &dyn Fn(&std::path::Path),
) -> proto::OperatingPoints {
    let root = directory(name);
    let mut stages = stages_testing::Pool::new(&root);
    stages.stage(
        stages_testing::simulations(&[(
            "t/0/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(analyses, &[]),
        )]),
        vec![session],
    );
    alter(&stages.directory("ordinary", 0).join("s0_0"));
    stages.compiled_mut()[0].bindings[0] = bindings;
    let (compiled, simulations, results) = stages.files();
    let plan = Preparation {
        invocations: vec![PreparedInvocation {
            id: "t/0/m/0".to_string(),
            stages: 1,
            history: vec![Placed {
                stage: 0,
                simulations: vec![0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = Pool {
        plan: buffa::Message::encode_to_vec(&plan),
        compiled,
        simulations,
        results,
        compile_inputs: Vec::new(),
        failed: Default::default(),
    };
    let call = Call {
        test: "t".into(),
        condition: 0,
        measure: "m".into(),
        index: 0,
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    unsafe { read(&pool, &[call], &BTreeSet::new(), usize::MAX, &|_| None) }
}

/// The one snapshot of `points`, its call's.
fn only(points: &proto::OperatingPoints) -> &proto::Snapshot {
    assert_eq!(points.calls.len(), 1, "{points:?}");
    let at = usize::try_from(points.calls[0].snapshot).expect("a snapshot");
    &points.snapshots[at]
}

/// A session of an operating point, its capture's plot `plot` and its
/// listing's devices `devices`, which solved where `solved`.
fn captured(plot: Plot, devices: Vec<Device>, solved: bool) -> Session {
    Session {
        capture: Some(plot),
        devices: vec![Devices {
            name: "0_devices".to_string(),
            solved,
            devices,
            ..Default::default()
        }],
        ..Session::of(vec![capture(&[("v(out)", 0.0)])])
    }
}

#[test]
fn a_capture_joins_its_nets_sources_and_devices_by_the_simulations_bindings() {
    // The testbench's own net `out` and the DUT's `tail`, by the page's keys;
    // its source `VDD`; the DUT's `M1`, its card's piece, and a card of the
    // DUT that no binding names, unjoined; the testbench's own resistor,
    // outside the DUT, none.
    let points = points_of(
        "op_joined",
        &[stages_testing::op()],
        bindings(
            &["out"],
            &[&["tail"]],
            &["VDD"],
            &[(&["DUT", "M1"], &["DUT", "M1"])],
        ),
        captured(
            capture(&[
                ("v(out)", 0.9),
                ("v(DUT.tail)", 0.3),
                ("i(VDD)", -1e-3),
                ("v(elsewhere)", 7.0),
            ]),
            vec![
                mosfet_piece(&["DUT", "M1"], "m0", 1e-5, 0.4, 0.1),
                listed(&["DUT", "R9"], "", "resistor", "R", &[("i", 1e-6)]),
                listed(&["RL"], "", "resistor", "R", &[("i", 2e-6)]),
            ],
            true,
        ),
    );
    let snap = only(&points);
    assert_eq!(snap.error, "");
    assert_eq!(
        (snap.nets.as_slice(), snap.volts.as_slice()),
        (
            ["out".to_string(), "xdut.tail".to_string()].as_slice(),
            [0.9, 0.3].as_slice()
        )
    );
    assert_eq!(
        (snap.sources.as_slice(), snap.amps.as_slice()),
        (["vvdd".to_string()].as_slice(), [-1e-3].as_slice())
    );
    assert_eq!(snap.unjoined, ["DUT.R9"]);
    let [m1] = snap.devices.as_slice() else {
        panic!("one device: {:?}", snap.devices)
    };
    assert_eq!((m1.part.as_str(), m1.mosfet, m1.pieces), ("M1", true, 1));
    assert_eq!((m1.id, m1.vds, m1.vdsat), (1e-5, 0.4, 0.1));
}

#[test]
fn a_devices_fingers_sum_their_currents_and_show_the_least_margin_as_they_conduct() {
    assert_eq!(as_conducting(0.5, -0.2), (0.7, 0.2));
    assert_eq!(as_conducting(0.5, 0.2), (0.5, 0.2));
    // Two fingers of `M1`, the second listed turned round: its currents
    // summed, its margin and its spread of the fingers as they conduct.
    let points = points_of(
        "op_fingers",
        &[stages_testing::op()],
        bindings(
            &[],
            &[],
            &[],
            &[
                (&["DUT", "M1_0"], &["DUT", "M1"]),
                (&["DUT", "M1_1"], &["DUT", "M1"]),
            ],
        ),
        captured(
            capture(&[("v(out)", 0.9)]),
            vec![
                mosfet_piece(&["DUT", "M1_0"], "", 1e-5, 0.3, 0.1),
                mosfet_piece(&["DUT", "M1_1"], "", 2e-5, -0.3, 0.1),
            ],
            true,
        ),
    );
    let m1 = &only(&points).devices[0];
    assert_eq!((m1.pieces, m1.vds), (2, 0.3));
    assert!((m1.id - 3e-5).abs() < 1e-18, "{}", m1.id);
    assert!(m1.vds_spread.abs() < 1e-12);
}

#[test]
fn a_resistors_current_is_its_one_cards_and_unknown_of_several() {
    let points = points_of(
        "op_resistors",
        &[stages_testing::op()],
        bindings(
            &[],
            &[],
            &[],
            &[
                (&["DUT", "R1"], &["DUT", "R1"]),
                (&["DUT", "R2_a"], &["DUT", "R2"]),
                (&["DUT", "R2_b"], &["DUT", "R2"]),
            ],
        ),
        captured(
            capture(&[("v(out)", 0.9)]),
            vec![
                // A PDK cell's two pieces in series, of one card.
                listed(&["DUT", "R1"], "rend", "resistor", "B", &[("i", 1e-6)]),
                listed(&["DUT", "R1"], "rbody", "resistor", "R", &[("i", 1e-6)]),
                listed(&["DUT", "R2_a"], "", "resistor", "R", &[("i", 2e-6)]),
                listed(&["DUT", "R2_b"], "", "resistor", "R", &[("i", 3e-6)]),
            ],
            true,
        ),
    );
    let snap = only(&points);
    let device = |part: &str| {
        snap.devices
            .iter()
            .find(|found| found.part == part)
            .expect("the device")
    };
    assert_eq!((device("R1").id, device("R1").no_current), (1e-6, false));
    assert!(device("R2").no_current);
}

#[test]
fn a_switchs_current_is_the_fixtures_by_its_behavioural_sources_name() {
    // A switch of the testbench's own, the behavioural source `S1` at its
    // top, of kind ASRC: its current among the fixture's sources.
    let switch = listed(&["S1"], "", "source", "ASRC", &[("i", 2.5e-4)]);
    assert_eq!(switch_current(&switch), Some(2.5e-4));
    let inside = listed(&["DUT", "S1"], "", "source", "ASRC", &[("i", 1.0)]);
    assert_eq!(switch_current(&inside), None);
    let points = points_of(
        "op_switch",
        &[stages_testing::op()],
        bindings(&["out"], &[], &["VDD"], &[]),
        captured(
            capture(&[("v(out)", 0.9), ("i(VDD)", -1e-3)]),
            vec![switch],
            true,
        ),
    );
    let snap = only(&points);
    assert_eq!(snap.sources, ["vvdd", "bs1"]);
    assert_eq!(snap.amps, [-1e-3, 2.5e-4]);
}

#[test]
fn a_switchs_control_and_a_net_named_all() {
    // Of the cards of a switch's control, its VCCS and its resistor, which
    // the netlister writes beside its behavioural source (spice_writer.rs,
    // `switch_control`), neither is a switch's current; nor is its control's
    // node a net of the fixture's, as no binding names it. A net named
    // `all`, which a switch's deck's capture writes with `plainwrite`, is
    // the fixture's, as one at the same voltage as another is.
    let control = listed(&["S1", "control"], "", "source", "VCCS", &[("i", 0.0)]);
    assert_eq!(switch_current(&control), None);
    let resistor = listed(
        &["S1", "control"],
        "",
        "resistor",
        "Resistor",
        &[("i", 0.0)],
    );
    assert_eq!(switch_current(&resistor), None);
    let points = points_of(
        "op_all",
        &[stages_testing::op()],
        bindings(&["all", "out"], &[], &[], &[]),
        captured(
            capture(&[("v(all)", 1.0), ("v(out)", 1.0)]),
            Vec::new(),
            true,
        ),
    );
    let snap = only(&points);
    assert_eq!(snap.error, "");
    assert_eq!(snap.nets, ["all", "out"]);
}

#[test]
fn a_failed_solve_and_a_simulation_of_no_capture_are_told_apart() {
    // A listing that says the capture's solve failed is read before the
    // plot, whatever the plot is.
    let failed = points_of(
        "op_failed",
        &[stages_testing::op()],
        Bindings::default(),
        captured(capture(&[("v(out)", 1.0)]), Vec::new(), false),
    );
    assert_eq!(only(&failed).error, "no operating point");
    assert!(only(&failed).nets.is_empty());
    let none = points_of(
        "op_none",
        &[stages_testing::op()],
        Bindings::default(),
        Session::of(vec![capture(&[("v(out)", 1.0)])]),
    );
    assert_eq!(none.calls[0].snapshot, -1);
    assert_eq!(
        none.calls[0].error,
        "its simulations kept no operating point"
    );
}

#[test]
fn inside_an_instance_its_devices_noise_shares_by_their_paths() {
    // The DUT's instances X1 and X2 of a buffer, their devices MN and MP by
    // their paths, and a load RL outside the DUT, of a noise analysis's
    // totals by their labels.
    let parts: &[(&[&str], &[&str])] = &[
        (&["DUT", "X1", "MN"], &["DUT", "X1", "MN"]),
        (&["DUT", "X1", "MP"], &["DUT", "X1", "MP"]),
        (&["DUT", "X2", "MN"], &["DUT", "X2", "MN"]),
    ];
    let mosfet = |card: &[&str]| mosfet_piece(card, "", 1e-5, 0.4, 0.1);
    let devices = vec![
        mosfet(&["DUT", "X1", "MN"]),
        mosfet(&["DUT", "X1", "MP"]),
        mosfet(&["DUT", "X2", "MN"]),
        listed(&["RL"], "", "resistor", "R", &[("i", 1e-6)]),
    ];
    let totals = Plot::real(
        "noise_totals",
        &[
            ("output_noise_total", &[1e-4]),
            ("input_noise_total", &[2e-6]),
            ("DUT.X1.MN[noise_total]", &[3.6e-9f64.sqrt()]),
            ("DUT.X1.MN[thermal_noise_total]", &[2.5e-9f64.sqrt()]),
            ("DUT.X1.MN[flicker_noise_total]", &[0.9e-9f64.sqrt()]),
            ("DUT.X1.MP[noise_total]", &[1.6e-9f64.sqrt()]),
            ("DUT.X2.MN[noise_total]", &[0.9e-9f64.sqrt()]),
            ("RL[noise_total]", &[1e-9f64.sqrt()]),
        ],
    );
    let points = points_of(
        "op_noise",
        &[stages_testing::noise()],
        bindings(&[], &[], &[], parts),
        Session {
            noise_totals: vec![Some(totals)],
            ..captured(capture(&[("v(out)", 0.9)]), devices, true)
        },
    );
    let snap = only(&points);
    assert_eq!(snap.error, "");
    let shares = snap.noise.as_option().expect("the noise's shares");
    let power = |part: &str| {
        shares
            .devices
            .iter()
            .find(|d| d.part == part)
            .map(|d| (d.power, d.thermal, d.flicker))
    };
    let close = |a: f64, b: f64| (a - b).abs() < 1e-15;
    // The block's own: each instance its devices' sum.
    let (x1, _, _) = power("X1").expect("X1");
    assert!(close(x1, 3.6e-9 + 1.6e-9), "{x1}");
    assert!(close(power("X2").expect("X2").0, 0.9e-9));
    // Inside each instance, each device by its path, with its parts.
    let (mn, thermal, flicker) = power("X1/MN").expect("X1/MN");
    assert!(close(mn, 3.6e-9) && close(thermal, 2.5e-9) && close(flicker, 0.9e-9));
    assert!(close(power("X1/MP").expect("X1/MP").0, 1.6e-9));
    // The rest, the block's wiring and others: of the total less its own
    // instances' shares, the load's among it.
    assert!(close(shares.output, 1e-8));
    assert!(
        close(shares.rest, 1e-8 - 5.2e-9 - 0.9e-9),
        "{}",
        shares.rest
    );
    assert!(power("RL").is_none());
    // The page's data: each snapshot once, its devices by name, five
    // significant digits.
    let mut out = String::new();
    json(&points, &mut out);
    assert!(out.starts_with(",\"op\":{"), "{out}");
    assert!(out.contains("\"X1/MN\""), "{out}");
    assert!(out.ends_with("\"note\":\"\"}"), "{out}");
    assert_eq!(short(1.234_567_8), "1.2346");
    assert_eq!(short(-2.705_123e-5), "-2.7051e-5");
    assert_eq!(short(0.5), "0.5");
    assert_eq!(short(1e-6), "1e-6");
    assert_eq!(short(f64::NAN), "null");
}

/// The join of the bindings of a fixture whose block under test is its
/// element `DUT`, as the compile program writes them (`bindings`): the nets
/// inside the DUT's instance `inside` and the cards `parts`.
fn joined(inside: &[&[&str]], parts: &[(&[&str], &[&str])]) -> Join {
    Join::of(&bindings(&[], inside, &[], parts), "DUT").expect("the join")
}

/// A listed card's path, of `parts`.
fn card(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

/// The DUT's instance is the one that the fixture's element names, not the
/// first that the bindings list: a testbench's driver, a block instance
/// `BUF` whose name sorts before `DUT`'s, binds its own cards, each a part
/// of the testbench's and none of the block's.
#[test]
fn a_driver_instance_listed_before_the_dut_is_the_testbenchs() {
    let join = joined(
        &[],
        &[
            (&["BUF"], &["BUF"]),
            (&["BUF", "MN"], &["BUF", "MN"]),
            (&["BUF", "MP"], &["BUF", "MP"]),
            (&["DUT"], &["DUT"]),
            (&["DUT", "M1"], &["DUT", "M1"]),
            (&["DUT", "X1"], &["DUT", "X1"]),
            (&["DUT", "X1", "MP"], &["DUT", "X1", "MP"]),
        ],
    );
    assert_eq!(join.part_of(&card(&["DUT", "M1"])), Some(Ok(("M1", true))));
    assert_eq!(
        join.part_of(&card(&["DUT", "X1", "MP"])),
        Some(Ok(("X1", false)))
    );
    assert_eq!(join.part_of(&card(&["BUF", "MN"])), None);
    assert_eq!(join.part_of(&card(&["BUF", "MP"])), None);
    // A capture of the two: the DUT's device joined, the driver's neither
    // joined nor unjoined.
    let points = points_of(
        "op_driver",
        &[stages_testing::op()],
        bindings(
            &["out"],
            &[],
            &[],
            &[
                (&["BUF"], &["BUF"]),
                (&["BUF", "MN"], &["BUF", "MN"]),
                (&["DUT"], &["DUT"]),
                (&["DUT", "M1"], &["DUT", "M1"]),
            ],
        ),
        captured(
            capture(&[("v(out)", 0.9)]),
            vec![
                mosfet_piece(&["BUF", "MN"], "m0", 2e-5, 0.5, 0.2),
                mosfet_piece(&["DUT", "M1"], "m0", 1e-5, 0.4, 0.1),
            ],
            true,
        ),
    );
    let snap = only(&points);
    assert_eq!(snap.error, "");
    assert!(snap.unjoined.is_empty(), "{:?}", snap.unjoined);
    let [m1] = snap.devices.as_slice() else {
        panic!("one device: {:?}", snap.devices)
    };
    assert_eq!((m1.part.as_str(), m1.id), ("M1", 1e-5));
}

/// Main's case of the same name, on the bindings that the compile program
/// writes before layout (bindings.rs): a card of the DUT by its schematic
/// device, a PDK cell's pieces by their card's; a device inside a child
/// block's instance toward the instance; none of the testbench's own, nor of
/// a card outside the DUT; and unjoined, a card of the DUT that no binding
/// names. (Main's refusal of `r.xdut.r1` beside a PDK resistor's `xr1` has
/// no counterpart: a card is one component in Ledare's names, `R1`.)
#[test]
fn before_layout_a_card_is_its_schematic_device() {
    let join = joined(
        &[],
        &[
            (&["DUT", "M6"], &["DUT", "M6"]),
            (&["DUT", "R1"], &["DUT", "R1"]),
            (&["DUT", "X1"], &["DUT", "X1"]),
            (&["DUT", "X1", "MP"], &["DUT", "X1", "MP"]),
        ],
    );
    assert_eq!(join.part_of(&card(&["DUT", "M6"])), Some(Ok(("M6", true))));
    assert_eq!(join.part_of(&card(&["DUT", "R1"])), Some(Ok(("R1", true))));
    assert_eq!(
        join.part_of(&card(&["DUT", "X1", "MP"])),
        Some(Ok(("X1", false)))
    );
    assert_eq!(join.part_of(&card(&["VDD"])), None);
    assert_eq!(join.part_of(&card(&["R2"])), None);
    assert_eq!(join.part_of(&card(&["DUT", "M9"])), Some(Err(())));
}

/// Main's case of the same name: the instance's still, at the block's
/// level, and by its path inside; none deeper than its cell's device, of an
/// instance that the block hasn't or of a device that the child hasn't; and
/// in a snapshot the instance listed by neither, its devices and its own net
/// by their paths, the block's as before. Main's net inside, `y`, was a port
/// of the child, whose node is its parent's, which ngspice names nowhere
/// inside the instance and no binding names: here the child's own net `n`.
#[test]
fn before_layout_a_device_or_net_inside_an_instance_is_kept_by_its_path() {
    let parts: &[(&[&str], &[&str])] = &[
        (&["DUT", "X1"], &["DUT", "X1"]),
        (&["DUT", "X1", "MN"], &["DUT", "X1", "MN"]),
        (&["DUT", "X1", "MP"], &["DUT", "X1", "MP"]),
        (&["DUT", "X2"], &["DUT", "X2"]),
        (&["DUT", "X2", "MN"], &["DUT", "X2", "MN"]),
        (&["DUT", "X2", "MP"], &["DUT", "X2", "MP"]),
    ];
    let inside: &[&[&str]] = &[&["mid"], &["X1", "n"], &["X2", "n"]];
    let join = joined(inside, parts);
    assert_eq!(
        join.part_of(&card(&["DUT", "X1", "MN"])),
        Some(Ok(("X1", false)))
    );
    assert_eq!(
        join.nested_of(&card(&["DUT", "X1", "MN"])),
        Some("X1/MN".to_string())
    );
    assert_eq!(
        join.nested_of(&card(&["DUT", "X2", "MP"])),
        Some("X2/MP".to_string())
    );
    assert_eq!(join.nested_of(&card(&["DUT", "X1", "MN", "M1"])), None);
    assert_eq!(join.nested_of(&card(&["DUT", "X9", "MN"])), None);
    assert_eq!(join.nested_of(&card(&["DUT", "X1", "Q"])), None);
    let key = |label: &str| join.net(label).and_then(|name| net_key(name, "DUT"));
    assert_eq!(key("v(DUT.X1.n)").as_deref(), Some("xdut.x1/n"));
    assert_eq!(key("v(DUT.mid)").as_deref(), Some("xdut.mid"));
    assert_eq!(key("v(DUT.X1.nowhere)"), None);
    let points = points_of(
        "op_nested",
        &[stages_testing::op()],
        bindings(&["a"], inside, &[], parts),
        captured(
            capture(&[("v(DUT.mid)", 0.9), ("v(DUT.X1.n)", 0.7), ("v(a)", 0.1)]),
            vec![
                mosfet_piece(&["DUT", "X1", "MN"], "", 1e-6, 0.3, 0.1),
                mosfet_piece(&["DUT", "X2", "MN"], "", 2e-6, 0.4, 0.1),
            ],
            true,
        ),
    );
    let found = only(&points);
    assert_eq!(found.nets, ["a", "xdut.mid", "xdut.x1/n"]);
    let named: Vec<&str> = found.devices.iter().map(|d| d.part.as_str()).collect();
    assert_eq!(named, ["X1/MN", "X2/MN"]);
    assert!((found.devices[1].id - 2e-6).abs() < 1e-12);
}

/// Main's case of the same name, of the binding that the compile program
/// writes of the place `X1.MN` of the extracted card `X7` (bindings.rs,
/// batch_tests.rs's extracted fixture): toward the instance `X1`, and by
/// its path inside; and no net inside an instance has a name after layout.
#[test]
fn after_layout_a_device_inside_an_instance_is_kept_by_its_places_path() {
    let join = joined(&[], &[(&["DUT", "X7"], &["DUT", "X1", "MN"])]);
    assert_eq!(join.part_of(&card(&["DUT", "X7"])), Some(Ok(("X1", false))));
    assert_eq!(
        join.nested_of(&card(&["DUT", "X7"])),
        Some("X1/MN".to_string())
    );
    assert_eq!(join.net("v(DUT.X7.y)"), None);
}

/// Main's case of the same name, of the bindings that the compile program
/// writes of two places of `M6`, the cards `X7` and `X0`, and of the unit
/// `RZ`, the card `X12`: each card the device that names it, and a card
/// that none names unjoined.
#[test]
fn after_layout_a_card_is_the_device_that_its_places_or_units_name() {
    let join = joined(
        &[],
        &[
            (&["DUT", "X7"], &["DUT", "M6"]),
            (&["DUT", "X0"], &["DUT", "M6"]),
            (&["DUT", "X12"], &["DUT", "RZ"]),
        ],
    );
    assert_eq!(join.part_of(&card(&["DUT", "X7"])), Some(Ok(("M6", true))));
    assert_eq!(join.part_of(&card(&["DUT", "X0"])), Some(Ok(("M6", true))));
    assert_eq!(join.part_of(&card(&["DUT", "X12"])), Some(Ok(("RZ", true))));
    assert_eq!(join.part_of(&card(&["DUT", "X3"])), Some(Err(())));
}

/// Main's `a_devices_fingers_sum_their_currents_and_show_the_least_margin`:
/// two cards of `M6`, its fingers, their currents and their
/// transconductances summed, the margin of the finger of least, 0.25 V -
/// 0.12 V, and their spread; a card that no binding names said, by its
/// card's path and its piece (main said ngspice's `m.xdut.x9.m0`).
#[test]
fn a_devices_fingers_sum_their_currents_and_show_the_least_margin() {
    let points = points_of(
        "op_least_margin",
        &[stages_testing::op()],
        bindings(
            &[],
            &[],
            &[],
            &[
                (&["DUT", "X0"], &["DUT", "M6"]),
                (&["DUT", "X7"], &["DUT", "M6"]),
            ],
        ),
        captured(
            capture(&[("v(out)", 0.9)]),
            vec![
                mosfet_piece(&["DUT", "X0"], "m0", 1e-5, 0.30, 0.10),
                mosfet_piece(&["DUT", "X7"], "m0", 2e-5, 0.25, 0.12),
                mosfet_piece(&["DUT", "X9"], "m0", 4e-5, 0.4, 0.1),
            ],
            true,
        ),
    );
    let snap = only(&points);
    let [m6] = snap.devices.as_slice() else {
        panic!("{:?}", snap.devices)
    };
    assert_eq!((m6.part.as_str(), m6.pieces), ("M6", 2));
    assert!((m6.id - 3e-5).abs() < 1e-12);
    assert!((m6.gm - 2e-4).abs() < 1e-12);
    assert_eq!((m6.vds, m6.vdsat), (0.25, 0.12));
    assert!((m6.vds_spread - 0.05).abs() < 1e-12);
    assert_eq!(snap.unjoined, ["DUT.X9.m0"]);
}

/// A native device's card is the one that the bindings give, as main's
/// `a_native_devices_card_is_the_netlisters_and_joins_its_device` took the
/// netlister's: a primitive diode's `D1` and a cell's `M1`; not a guess of
/// another form of the name.
#[test]
fn a_native_devices_card_is_the_netlisters_and_joins_its_device() {
    let join = joined(
        &[],
        &[
            (&["DUT", "D1"], &["DUT", "D1"]),
            (&["DUT", "M1"], &["DUT", "M1"]),
        ],
    );
    assert_eq!(join.part_of(&card(&["DUT", "D1"])), Some(Ok(("D1", true))));
    assert_eq!(join.part_of(&card(&["DUT", "M1"])), Some(Ok(("M1", true))));
    assert_eq!(join.part_of(&card(&["DUT", "d1"])), Some(Err(())));
    assert_eq!(join.part_of(&card(&["DUT", "XD1"])), Some(Err(())));
}

/// Main's case of the same name: a net of the block whose name holds a
/// dot, `M1.d`, is kept by its binding, beside the block's `tail` and the
/// testbench's `out`; a child's net that no binding names is not.
#[test]
fn a_dotted_net_of_the_block_is_kept_and_a_childs_net_is_not() {
    let dotted = sim_label::label("voltage", &["DUT", "M1.d"][..]).expect("a label");
    let points = points_of(
        "op_dotted",
        &[stages_testing::op()],
        bindings(&["out"], &[&["M1.d"], &["tail"]], &[], &[]),
        captured(
            capture(&[
                ("v(out)", 0.9),
                (dotted.as_str(), 0.4),
                ("v(DUT.tail)", 0.3),
                ("v(DUT.XC.n)", 0.2),
            ]),
            Vec::new(),
            true,
        ),
    );
    assert_eq!(only(&points).nets, ["out", "xdut.m1.d", "xdut.tail"]);
}

/// Main's case of the same name: after layout, the capture's node of the
/// instance `X1`'s own net `mid`, the extraction's `XX1.mid`, which the
/// compile program binds by the instance's path (bindings.rs,
/// `collect_extracted_schematic_nets`), is kept by that path; a piece of
/// wire between nets, which no binding names, never.
#[test]
fn after_layout_a_net_inside_an_instance_is_kept_by_its_path_as_the_capture_names_it() {
    let extracted = Bindings {
        nets: vec![bound(&["in"], &["in"]), bound(&["out"], &["out"])],
        part_nets: vec![bound(&["DUT", "X1", "mid"], &["DUT", "XX1.mid"])],
        ..Default::default()
    };
    let node = sim_label::label("voltage", &["DUT", "XX1.mid"][..]).expect("a label");
    let wire = sim_label::label("voltage", &["DUT", "XX1.mid.n0"][..]).expect("a label");
    let join = Join::of(&extracted, "DUT").expect("the join");
    assert_eq!(
        join.net(&node)
            .and_then(|name| net_key(name, "DUT"))
            .as_deref(),
        Some("xdut.x1/mid")
    );
    assert_eq!(join.net(&wire), None);
    let points = points_of(
        "op_extracted_net",
        &[stages_testing::op()],
        extracted,
        captured(
            capture(&[
                ("v(in)", 1.0),
                ("v(out)", 1.0 / 3.0),
                (node.as_str(), 2.0 / 3.0),
            ]),
            Vec::new(),
            true,
        ),
    );
    let found = only(&points);
    assert_eq!(found.nets, ["in", "out", "xdut.x1/mid"]);
    assert!((found.volts[2] - 2.0 / 3.0).abs() < 1e-12);
}

/// The OTA's operating point and noise, of six MOSFETs `M1` to `M6`, its
/// tail `M5` the pair's current, each a share of the output noise, `M1`'s
/// the largest, their sum the total: a session as main's
/// `a_real_snapshot_joins_each_mosfet_and_the_noise_sums_to_the_total` read
/// of the OTA's noise fixture's real outputs, which are ngspice's raw files
/// and listing, not a session's result (ledare/sim/testdata).
fn ota() -> (Bindings, Session) {
    let parts: Vec<[&str; 2]> = ["M1", "M2", "M3", "M4", "M5", "M6"]
        .iter()
        .map(|part| ["DUT", *part])
        .collect();
    let named: Vec<(&[&str], &[&str])> = parts
        .iter()
        .map(|part| (part.as_slice(), part.as_slice()))
        .collect();
    let bound = bindings(
        &["ibias", "out", "vdd"],
        &[&["tail"], &["x"]],
        &["VDD"],
        &named,
    );
    let shares = [4e-9, 3e-9, 1e-9, 1e-9, 0.5e-9, 0.5e-9];
    let currents = [5e-6, 5e-6, 5e-6, 5e-6, 1e-5, 1e-5];
    let devices = parts
        .iter()
        .zip(currents)
        .map(|(part, id)| mosfet_piece(part.as_slice(), "", id, 0.4, 0.1))
        .collect();
    let mut totals: Vec<(String, Vec<f64>)> = vec![
        (
            "output_noise_total".to_string(),
            vec![shares.iter().sum::<f64>().sqrt()],
        ),
        ("input_noise_total".to_string(), vec![2e-6]),
    ];
    for (part, share) in parts.iter().zip(shares) {
        totals.push((
            sim_label::label("noise_total", part.as_slice()).expect("a label"),
            vec![f64::sqrt(share)],
        ));
    }
    let given: Vec<(&str, &[f64])> = totals
        .iter()
        .map(|(label, values)| (label.as_str(), values.as_slice()))
        .collect();
    let session = Session {
        noise_totals: vec![Some(Plot::real("noise_totals", &given))],
        ..captured(
            capture(&[
                ("v(ibias)", 0.5),
                ("v(out)", 0.9),
                ("v(vdd)", 1.8),
                ("v(DUT.tail)", 0.3),
                ("v(DUT.x)", 1.2),
                ("i(VDD)", -2.1e-5),
            ]),
            devices,
            true,
        )
    };
    (bound, session)
}

/// Main's `a_real_snapshot_joins_each_mosfet_and_the_noise_sums_to_the_total`,
/// of the OTA's session (`ota`): each MOSFET joined, of one piece; the
/// testbench's nets and the DUT's inner ones; its source's current; the
/// tail's current the pair's; the noise's shares summing to the total, the
/// largest first.
#[test]
fn a_snapshot_joins_each_mosfet_and_the_noise_sums_to_the_total() {
    let (bound, session) = ota();
    let points = points_of("op_ota", &[stages_testing::noise()], bound, session);
    let snap = only(&points);
    assert_eq!(snap.error, "");
    let parts: Vec<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
    assert_eq!(parts, ["M1", "M2", "M3", "M4", "M5", "M6"]);
    assert!(snap.devices.iter().all(|d| d.mosfet && d.pieces == 1));
    assert!(snap.unjoined.is_empty());
    for net in ["out", "vdd", "xdut.tail", "xdut.x"] {
        assert!(snap.nets.iter().any(|n| n == net), "{net}");
    }
    let vdd = snap.sources.iter().position(|s| s == "vvdd").unwrap();
    assert!(snap.amps[vdd] < 0.0);
    let id = |part: &str| snap.devices.iter().find(|d| d.part == part).unwrap().id;
    assert!(
        (id("M5") - id("M1") - id("M2")).abs() < 1e-4 * id("M5"),
        "{}",
        id("M5")
    );
    let noise = snap.noise.as_option().unwrap();
    let summed: f64 = noise.devices.iter().map(|d| d.power).sum();
    assert!((summed / noise.output - 1.0).abs() < 1e-6, "{summed}");
    assert!(noise.rest.abs() < 1e-6 * noise.output);
    assert!(noise.devices.windows(2).all(|w| w[0].power >= w[1].power));
}

/// Main's case of the same name: whatever the capture's file, a corrupt
/// one, one of no bytes or one that can't be opened, a session whose
/// listing marks its capture's solve failed shows that mark, the plot not
/// opened; without the mark, a file of no bytes holds no plot and a corrupt
/// one is the reader's refusal, in main's words but for the file's name; a
/// noise analysis's totals of no bytes likewise.
#[test]
fn a_listing_that_says_no_operating_point_is_read_before_the_plot() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &std::path::Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("its mode")
    };
    for (index, (bytes, closed)) in [
        (Some(b"not a plot".to_vec()), false),
        (Some(Vec::new()), false),
        (None, true),
    ]
    .into_iter()
    .enumerate()
    {
        let points = points_altered(
            &format!("op_unread_{index}"),
            &[stages_testing::op()],
            Bindings::default(),
            captured(capture(&[("v(out)", 1.0)]), Vec::new(), false),
            &|directory| {
                let path = directory.join("0_capture.arrow");
                if let Some(bytes) = &bytes {
                    std::fs::write(&path, bytes).expect("the capture's file");
                }
                if closed {
                    mode(&path, 0o000);
                }
            },
        );
        assert_eq!(only(&points).error, "no operating point", "{index}");
    }
    let unmarked = |name: &str, bytes: &[u8]| {
        let points = points_altered(
            name,
            &[stages_testing::op()],
            Bindings::default(),
            captured(capture(&[("v(out)", 1.0)]), Vec::new(), true),
            &|directory| {
                std::fs::write(directory.join("0_capture.arrow"), bytes)
                    .expect("the capture's file")
            },
        );
        only(&points).error.clone()
    };
    assert_eq!(
        unmarked("op_empty", b""),
        "0_capture.arrow: 0 plots, where an operating point is one"
    );
    let error = unmarked("op_corrupt", b"not a plot");
    assert!(
        error.starts_with("0_capture.arrow: 0_capture.arrow of s0_0 doesn't read as a plot: "),
        "{error}"
    );
    let (bound, session) = ota();
    let points = points_altered(
        "op_empty_totals",
        &[stages_testing::noise()],
        bound,
        session,
        &|directory| {
            std::fs::write(directory.join("0_0_noise_totals.arrow"), b"").expect("the totals")
        },
    );
    assert_eq!(
        only(&points).error,
        "the noise totals: 0 plots, where the totals are one"
    );
}

/// Main's case of the same name, of the OTA's session (`ota`) and a failed
/// solve's snapshot: the names once, each snapshot's values in their order,
/// the noise's devices by their index in "p", `M1` the largest, and each
/// call's snapshot and noise; five significant digits.
#[test]
fn the_pages_data_writes_each_snapshot_once_and_each_calls_index() {
    let (bound, session) = ota();
    let read = points_of("op_page", &[stages_testing::noise()], bound, session);
    let points = proto::OperatingPoints {
        snapshots: vec![
            only(&read).clone(),
            proto::Snapshot {
                error: "no operating point".into(),
                ..Default::default()
            },
        ],
        calls: vec![proto::CallSnapshot {
            test: "noise".into(),
            condition: 2,
            measure: "n".into(),
            snapshot: 0,
            noise: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut out = String::new();
    json(&points, &mut out);
    assert!(out.starts_with(",\"op\":{\"k\":[\"ibias\","), "{out}");
    assert!(out.contains("\"xdut.tail\""), "{out}");
    assert!(
        out.contains("\"p\":[\"M1\",\"M2\",\"M3\",\"M4\",\"M5\",\"M6\"]"),
        "{out}"
    );
    assert!(out.contains("\"d\":[[1,1,"), "{out}");
    assert!(out.contains("\"z\":["), "{out}");
    assert!(out.contains(",[[0,"), "{out}");
    assert!(out.contains("{\"e\":\"no operating point\"}"), "{out}");
    assert!(
        out.ends_with("\"c\":{\"noise/2/n\":[0,0,\"\",\"\"]},\"note\":\"\"}"),
        "{out}"
    );
    assert_eq!(short(1.234_567_8), "1.2346");
    assert_eq!(short(-2.705_123e-5), "-2.7051e-5");
    assert_eq!(short(0.5), "0.5");
    assert_eq!(short(1e-6), "1e-6");
    assert_eq!(short(f64::NAN), "null");
}

/// A view of one test, `t`, whose line `t/l` measures `m`, at two
/// conditions, its worst the second; and its check's results, the call at
/// that condition kept `snapshots[0]`, its noise `noise`.
fn summarized(snapshots: Vec<proto::Snapshot>, noise: i32) -> Option<String> {
    let view = proto::BenchView {
        tests: vec![proto::Test {
            name: "t".into(),
            conditions: buffa::MessageField::some(proto::Conditions {
                conditions: vec![at("tt", 27.0), at("ss", 125.0)],
                ..Default::default()
            }),
            expectations: vec![proto::Expectation {
                label: "l".into(),
                measures: vec!["m".into()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = proto::Line {
        test: "t".into(),
        label: "l".into(),
        expectation: "l".into(),
        worst: 1,
        cells: vec![
            proto::Cell {
                condition: 0,
                ..Default::default()
            },
            proto::Cell {
                condition: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let results = proto::Results {
        operating_points: buffa::MessageField::some(proto::OperatingPoints {
            snapshots,
            calls: vec![proto::CallSnapshot {
                test: "t".into(),
                condition: 1,
                measure: "m".into(),
                snapshot: 0,
                noise,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    summary_line(&view, &results, &line)
}

/// A test's condition at `corner` and `temperature`, of the nominal supply.
fn at(corner: &str, temperature: f64) -> proto::Condition {
    proto::Condition {
        corner: corner.into(),
        temperature_c: temperature,
        supply_scale: 1.0,
        ..Default::default()
    }
}

fn mosfet(part: &str, vds: f64, vdsat: f64) -> proto::DevicePoint {
    proto::DevicePoint {
        part: part.into(),
        mosfet: true,
        vds,
        vdsat,
        ..Default::default()
    }
}

#[test]
fn the_summary_names_the_mosfets_closest_to_leaving_saturation_in_words() {
    // Least margin first, three of four, past saturation in words and in
    // saturation signed; a resistor isn't named.
    let snap = proto::Snapshot {
        devices: vec![
            mosfet("M1", 0.5, 0.2),
            mosfet("M2", 0.1, 0.15),
            proto::DevicePoint {
                part: "R1".into(),
                ..Default::default()
            },
            mosfet("M3", 0.3, 0.29),
            mosfet("M4", 0.9, 0.1),
        ],
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![snap], -1).as_deref(),
        Some(
            "at ss, 125 °C, of the call of m: closest to leaving saturation M2 50 mV past saturation, M3 +10 mV, M1 +300 mV"
        )
    );
}

#[test]
fn the_summary_names_the_largest_noise_shares_where_the_call_kept_them() {
    let snap = proto::Snapshot {
        devices: vec![mosfet("M1", 0.5, 0.2)],
        noise: buffa::MessageField::some(proto::NoiseShares {
            output: 4.0,
            devices: vec![
                proto::NoiseShare {
                    part: "M5".into(),
                    power: 2.0,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M1".into(),
                    power: 1.0,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M2".into(),
                    power: 0.5,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M3".into(),
                    power: 0.25,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![snap], 0).as_deref(),
        Some("at ss, 125 °C, of the call of m: largest noise shares M5 50.0%, M1 25.0%, M2 12.5%")
    );
}

#[test]
fn the_summary_says_a_failed_solve_and_nothing_where_no_mosfet_or_point_is() {
    let failed = proto::Snapshot {
        error: "no operating point".into(),
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![failed], -1).as_deref(),
        Some("at ss, 125 °C, of the call of m: no operating point")
    );
    let passive = proto::Snapshot {
        devices: vec![proto::DevicePoint {
            part: "R1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(summarized(vec![passive], -1), None);
    // A call whose snapshot the check doesn't hold.
    assert_eq!(summarized(vec![], -1), None);
}

#[test]
fn a_snapshots_size_counts_its_numbers_and_its_noise_shares() {
    let snap = proto::Snapshot {
        nets: vec!["out".into(), "xdut.tail".into()],
        sources: vec!["vvdd".into()],
        devices: vec![mosfet("M1", 0.5, 0.2)],
        ..Default::default()
    };
    // 3 values and 9 of a device, 9 bytes each, and the snapshot's own 24.
    assert_eq!(size(&snap), 12 * 9 + 24);
    let noisy = proto::Snapshot {
        noise: buffa::MessageField::some(proto::NoiseShares {
            devices: vec![proto::NoiseShare::default(); 2],
            ..Default::default()
        }),
        ..snap
    };
    assert_eq!(size(&noisy), 12 * 9 + 30 + 2 * 30 + 24);
}

#[test]
fn the_summary_prefers_a_measures_solved_snapshot_and_names_its_call() {
    // Two measures at the worst condition: the first's solve failed.
    let view = proto::BenchView {
        tests: vec![proto::Test {
            name: "t".into(),
            conditions: buffa::MessageField::some(proto::Conditions {
                conditions: vec![at("ss", -40.0)],
                ..Default::default()
            }),
            expectations: vec![proto::Expectation {
                label: "l".into(),
                measures: vec!["offset".into(), "nominal_offset".into()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = proto::Line {
        test: "t".into(),
        label: "l".into(),
        expectation: "l".into(),
        worst: 0,
        cells: vec![proto::Cell::default()],
        ..Default::default()
    };
    let call = |measure: &str, snapshot: i32| proto::CallSnapshot {
        test: "t".into(),
        condition: 0,
        measure: measure.into(),
        snapshot,
        noise: -1,
        ..Default::default()
    };
    let results = proto::Results {
        operating_points: buffa::MessageField::some(proto::OperatingPoints {
            snapshots: vec![
                proto::Snapshot {
                    error: "no operating point".into(),
                    ..Default::default()
                },
                proto::Snapshot {
                    devices: vec![mosfet("M1", 0.5, 0.2)],
                    ..Default::default()
                },
            ],
            calls: vec![call("offset", 0), call("nominal_offset", 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    // It names the call's own condition, in full as its record holds it,
    // and that the line has another call there.
    let mut results = results;
    let points = results.operating_points.as_option_mut().expect("points");
    points.calls[1].ran = "tt, 27 °C".into();
    assert_eq!(
        summary_line(&view, &results, &line).as_deref(),
        Some(
            "at tt, 27 °C, of the call of nominal_offset, one of 2 calls: closest to leaving saturation M1 +300 mV"
        )
    );
}

/// The first round's compile inputs of `calls`, each by its id at its
/// condition, as the runner's plan writes them (plan.rs, `call`).
fn first_round(calls: Vec<(&str, compile::Condition)>) -> protocol::CompileInputs {
    protocol::CompileInputs {
        calls: calls
            .into_iter()
            .map(|(id, condition)| protocol::CompileCall {
                id: id.into(),
                condition: buffa::MessageField::some(condition),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn quantity(value: f64, unit: &str) -> quantity_rust_proto::ledare::Quantity {
    quantity_rust_proto::ledare::Quantity {
        value: Some(value),
        unit: Some(unit.into()),
        ..Default::default()
    }
}

/// A condition as a call's request records it (the runner's
/// `Condition::proto`).
fn recorded(corner: &str, passive: &str, temperature: f64, supply: f64) -> compile::Condition {
    compile::Condition {
        corner: corner.into(),
        passive_corner: passive.into(),
        temperature: buffa::MessageField::some(quantity(temperature, "degC")),
        supply_scale: buffa::MessageField::some(quantity(supply, "1")),
        supply_class: "core".into(),
        ..Default::default()
    }
}

#[test]
fn a_calls_condition_is_the_one_its_own_request_ran_at_in_full() {
    // A measurement that sets its temperature alone, 125 °C, of a test at
    // ss with fast passives and 1.1x supply: its request holds the whole
    // condition that it ran at; the typical passive corner goes unsaid, as
    // in a condition's name. A call that no request records has none.
    let mut own = recorded("ss", "ff", 125.0, 1.1);
    own.swept.push(compile::Swept {
        name: "iin".into(),
        quantity: buffa::MessageField::some(quantity(5e-6, "A")),
        ..Default::default()
    });
    let pool = Pool {
        plan: buffa::Message::encode_to_vec(&Preparation::default()),
        compiled: Vec::new(),
        simulations: Vec::new(),
        results: Vec::new(),
        compile_inputs: vec![
            first_round(vec![
                ("t/1/m/0", own),
                ("t/1/m/1", recorded("ff", "tt", 27.0, 1.0)),
            ]),
            first_round(vec![("t/2/n/0", recorded("ff", "tt", -40.0, 1.0))]),
        ],
        failed: Default::default(),
    };
    let call = |condition: u32, measure: &str| Call {
        test: "t".into(),
        condition,
        measure: measure.into(),
        index: condition,
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let points = unsafe {
        read(
            &pool,
            &[call(1, "m"), call(2, "n"), call(0, "m")],
            &BTreeSet::new(),
            usize::MAX,
            &|_| None,
        )
    };
    let ran = |condition: u32| {
        points
            .calls
            .iter()
            .find(|c| c.condition == condition)
            .map(|c| c.ran.clone())
    };
    assert_eq!(
        ran(1).as_deref(),
        Some("ss, passives ff, 125 °C, 1.1x supply, iin 5 uA")
    );
    assert_eq!(ran(2).as_deref(), Some("ff, -40 °C"));
    assert_eq!(ran(0).as_deref(), Some(""));
    // The page writes it as a condition's name: a true minus sign, µ.
    let mut out = String::new();
    json(&points, &mut out);
    assert!(
        out.contains(
            "\"t/2/n\":[-1,-1,\"the pool's plan has no such call\",\"ff, \u{2212}40 °C\"]"
        ),
        "{out}"
    );
}
