// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage at a PDK passive's terminal, a diode's and an instance's port
//! on the passives fixture's blocks, before layout and after, on each PDK:
//! each block's block under test placed in a testbench of DC sources,
//! compiled by `ngspice_compile`, solved by the kernel at its operating
//! point and decoded by the runner's decoder, or refused by the reading's
//! walk (proposals/done/names_and_terminals.md, step 5;
//! decisions/netlists_and_simulation.md, "A voltage at a device's terminal or
//! an instance's port is a reading of weighted nodes, ..."):
//!
//! - **rc**, its resistor's ends and its capacitor's plates, each alone of its
//!   key: before layout the nets that they are on, `a` and `b` to the bit and
//!   the capacitor's `b` the ground, 0 V; after layout the mean of each's
//!   units' ends, each of weight 1/n, of nodes of its net's wiring or its
//!   port's net, within a millivolt of the net, which the resistor's current
//!   drops along its wiring alone; its body refused.
//! - **diode**, its cathode, an N+ diode's diffusion: before layout `g`, after
//!   its card's; its anode, the substrate, refused by the PDK's diode class.
//! - **two_diodes**, X1's diode, its key's with X2's after layout: before layout
//!   read at `g`, after refused, naming `X2/D`.
//! - **two_rc**, X1's pin `b` and X2's pin `a`, both on `n`: before layout
//!   `n`'s vector, the same; after layout each its points' weighted nodes, held
//!   to the extraction's record of them (`Annotated.pins`), each node of `n`'s
//!   wiring; X1's pin `vss`, on the ground, whose points' nodes that are the
//!   ground's port read 0 V with their weights; and the resistor's end inside
//!   X1, `DUT/X1/R.b`, a terminal inside a placed block.
//!
//! Its arguments (`spec_solved_testing`): `--pdk=<name>` with each PDK's
//! simulator's files, `--compile` and `--kernel`. The blocks' files are found
//! by their runfiles paths.

use std::collections::BTreeMap;
use std::path::Path;

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Netlist, Package, Port, SourceValue, VoltageSource,
    device, module, port,
};
use compile_rust_proto::ledare::sim::{Analysis, Condition, Fixture, Simulation, analysis};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use protocol_rust_proto::ledare::measurements::AnalysisResult;
use quantity_rust_proto::ledare::Quantity;
use sim_compile_reading::{Records, diode_side, reading_with};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_solved_testing::{arguments, compiled_and_solved, directory, result, runfile};
use waveforms_read::{Values, Waveforms};

/// The block under test of the fixture's block `name` on `pdk`, of its
/// schematic, or extracted from its layout where `extracted`.
fn block(name: &str, pdk: &str, extracted: bool) -> BlockUnderTest {
    let pool = if extracted {
        "postlayout_simulations"
    } else {
        "simulations"
    };
    let path = runfile(&format!(
        "_main/ledare/tests/passives_fixture/{name}_{pdk}_{pool}/block_under_test.binpb"
    ));
    let bytes = std::fs::read(&path).unwrap_or_else(|_| panic!("{}", path.display()));
    build_decode::decode::<BlockUnderTest>(&bytes).expect("a block under test")
}

fn quantity(value: f64, unit: &str) -> MessageField<Quantity, buffa::Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

/// A testbench of `dut`'s block, `DUT`, each of its ports on a net of the
/// port's name, its ground's on the testbench's ground, `gnd`, and each
/// port of `drives` driven by a source of that DC voltage to the ground.
fn testbench(dut: &Fixture, drives: &[(&str, f64)]) -> Fixture {
    let package = dut.testbench.as_option().expect("the block's package");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the block's top");
    let net = |found: &Port| {
        if found.role.as_known() == Some(port::Role::GROUND) {
            "gnd".to_string()
        } else {
            found.name.clone()
        }
    };
    let mut nets: Vec<String> = top.ports.iter().map(net).collect();
    nets.sort();
    nets.dedup();
    let devices = drives
        .iter()
        .map(|(name, volts)| Device {
            name: format!("V{}", name.to_uppercase()),
            kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                p: (*name).to_string(),
                n: "gnd".to_string(),
                value: MessageField::some(SourceValue {
                    dc: *volts,
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let bench = Module {
        name: "readings_bench".to_string(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".to_string(),
            direction: EnumValue::Known(port::Direction::INOUT),
            role: EnumValue::Known(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices,
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: top.name.clone(),
                connections: top
                    .ports
                    .iter()
                    .map(|found| Connection {
                        port: found.name.clone(),
                        net: net(found),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut modules = vec![bench];
    modules.extend(package.modules.iter().cloned());
    Fixture {
        testbench: MessageField::some(Package {
            top: "readings_bench".to_string(),
            modules,
            ..Default::default()
        }),
        annotated: dut.annotated.clone(),
        ..Default::default()
    }
}

/// A reading as the decoder gives it: each term's node, the last part of
/// its vector's label's path, `n.t3` of `v(DUT/n.t3)`, `a` of `v(a)`, none
/// of the testbench's ground, and its weight; and its value, their weighted
/// sum at the operating point.
#[derive(Debug)]
struct Read {
    terms: Vec<(Option<String>, f64)>,
    value: f64,
}

/// The value of each voltage of `analysis`, the fixture's nets', by name,
/// and its readings, by their paths inside the block under test, `R.a`,
/// `X1/D.c`, read of its plot in `root`'s results.
fn read(root: &Path, analysis: &AnalysisResult) -> (BTreeMap<String, f64>, BTreeMap<String, Read>) {
    let plot = analysis.plot.as_option().expect("a plot");
    let path = root
        .join("ordinary_results_0")
        .join(&plot.session)
        .join(&plot.file);
    // SAFETY: the test's own file, which nothing modifies while it reads it.
    let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
    let value = |index: u32| -> f64 {
        match waveforms.vector(index as usize).expect("its values") {
            Values::Real(real) => real.to_vec()[0],
            Values::Complex { .. } => panic!("a real plot"),
        }
    };
    let nets = analysis
        .voltages
        .iter()
        .map(|found| {
            let index = found
                .values
                .as_option()
                .and_then(|values| values.vector)
                .expect("its vector");
            (found.name.clone(), value(index))
        })
        .collect();
    let mut readings = BTreeMap::new();
    for probe in &analysis.probes {
        let mut terms = Vec::new();
        let mut sum = 0.0;
        for term in &probe.terms {
            match term.values.as_option().and_then(|values| values.vector) {
                Some(index) => {
                    let label = &waveforms.vectors()[index as usize].name;
                    let path = label
                        .strip_prefix("v(")
                        .and_then(|rest| rest.strip_suffix(')'))
                        .expect("a voltage's label");
                    let node = path.rsplit('/').next().expect("a part").to_string();
                    sum += term.weight * value(index);
                    terms.push((Some(node), term.weight));
                }
                None => terms.push((None, term.weight)),
            }
        }
        // Its path inside the block under test, `X1/D.c` of `DUT/X1/D.c`.
        let path: Vec<&str> = probe
            .inside
            .iter()
            .skip(1)
            .map(String::as_str)
            .chain(std::iter::once(probe.net.as_str()))
            .collect();
        readings.insert(path.join("/"), Read { terms, value: sum });
    }
    (nets, readings)
}

/// `readings` of `block`'s block under test on `pdk`, before layout or
/// after, in a testbench of `drives`, solved at its operating point: each
/// net's voltage and each reading.
fn solved(
    arguments: &BTreeMap<String, Vec<String>>,
    pdk: &str,
    name: &str,
    extracted: bool,
    drives: &[(&str, f64)],
    readings: &[&str],
) -> (BTreeMap<String, f64>, BTreeMap<String, Read>) {
    let found = block(name, pdk, extracted);
    let fixture = testbench(found.dut.as_option().expect("a fixture"), drives);
    let simulations = StageSimulations {
        fixtures: vec![fixture],
        simulations: vec![StageSimulation {
            invocation: format!("{name}/0/readings/0"),
            position: 0,
            fixture: 0,
            condition: MessageField::some(Condition {
                corner: "tt".to_string(),
                passive_corner: "tt".to_string(),
                temperature: quantity(27.0, "degC"),
                supply_scale: quantity(1.0, "1"),
                supply_class: "core".to_string(),
                ..Default::default()
            }),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                readings: readings.iter().map(|path| (*path).to_string()).collect(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = if extracted { "after" } else { "before" };
    let root = directory(&format!("passives_readings_{name}_{pdk}_{at}"));
    let (stages, _, _) = compiled_and_solved(arguments, pdk, &simulations, &root);
    let decoded = result(&stages, 0);
    let [analysis] = decoded.analyses.as_slice() else {
        panic!("{name} {pdk} {at}: one analysis");
    };
    read(&root, analysis)
}

/// Why the reading's walk refuses `path` of `name`'s block under test on
/// `pdk` after layout, placed as `DUT`, of the PDK's diodes' sides.
fn refused(pdk: &str, name: &str, extracted: bool, path: &str) -> String {
    let found = block(name, pdk, extracted);
    let fixture = testbench(found.dut.as_option().expect("a fixture"), &[]);
    let package = fixture.testbench.as_option().expect("a testbench");
    let descriptor = found.pdk.as_option().expect("the PDK's descriptor");
    reading_with(
        package,
        |module| {
            fixture
                .annotated
                .iter()
                .find(|annotated| annotated.module == module)
                .and_then(Records::of)
        },
        path,
        |cell| diode_side(descriptor, cell),
    )
    .expect_err(path)
}

/// Whether `node` is a node of `net`'s wiring, as the extraction names its
/// nodes, `n.t3` of `n`, or the net itself.
fn of_net(node: &str, net: &str) -> bool {
    node.strip_prefix(net)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// rc: its passives, each alone of its key.
fn rc(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let drives = [("a", 1.0), ("b", 0.5)];
    let paths = ["DUT/R.a", "DUT/R.b", "DUT/C.a", "DUT/C.b"];
    let (nets, before) = solved(arguments, pdk, "rc", false, &drives, &paths);
    assert_eq!(before["R.a"].terms, [(Some("a".to_string()), 1.0)], "{pdk}");
    assert_eq!(before["R.a"].value, nets["a"], "{pdk}");
    assert_eq!(before["R.b"].value, nets["b"], "{pdk}");
    assert_eq!(before["C.a"].value, nets["b"], "{pdk}");
    assert_eq!(
        before["C.b"].terms,
        [(None, 1.0)],
        "{pdk}: C's b on the ground"
    );
    let (nets, after) = solved(arguments, pdk, "rc", true, &drives, &paths);
    for (leaf, net) in [("R.a", "a"), ("R.b", "b"), ("C.a", "b"), ("C.b", "vss")] {
        let found = &after[leaf];
        let count = found.terms.len();
        println!("{pdk}: rc's {leaf} after layout: {found:?}");
        assert!(count >= 1, "{pdk}: {leaf}");
        for (node, weight) in &found.terms {
            assert_eq!(*weight, 1.0 / count as f64, "{pdk}: {leaf}");
            if let Some(node) = node {
                assert!(
                    of_net(node, net),
                    "{pdk}: {leaf}'s node {node} isn't of {net}"
                );
            } else {
                assert_eq!(net, "vss", "{pdk}: {leaf} on the ground");
            }
        }
        let expected = nets.get(net).copied().unwrap_or(0.0);
        assert!(
            (found.value - expected).abs() < 1e-3,
            "{pdk}: {leaf} at {} V, its net {net} at {expected} V",
            found.value
        );
    }
    let body = refused(pdk, "rc", true, "DUT/R.body");
    assert!(
        body.contains("'body' is a resistor's body"),
        "{pdk}: {body}"
    );
}

/// diode: its cathode read, its anode refused.
fn diode(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let drives = [("g", 1.0)];
    let (nets, before) = solved(arguments, pdk, "diode", false, &drives, &["DUT/D.c"]);
    assert_eq!(before["D.c"].terms, [(Some("g".to_string()), 1.0)], "{pdk}");
    assert_eq!(before["D.c"].value, nets["g"], "{pdk}");
    let (nets, after) = solved(arguments, pdk, "diode", true, &drives, &["DUT/D.c"]);
    let cathode = &after["D.c"];
    println!("{pdk}: the diode's cathode after layout: {cathode:?}");
    assert_eq!(cathode.terms.len(), 1, "{pdk}: one card");
    let node = cathode.terms[0].0.as_deref().expect("a node");
    assert!(of_net(node, "g"), "{pdk}: the cathode's node {node}");
    assert!((cathode.value - nets["g"]).abs() < 1e-6, "{pdk}");
    for extracted in [false, true] {
        let anode = refused(pdk, "diode", extracted, "DUT/D.a");
        assert!(
            anode.contains("'a' is an N+ diode's anode, the substrate"),
            "{pdk}: {anode}"
        );
    }
}

/// two_diodes: X1's diode, read before layout, refused after it as its
/// key's with X2's.
fn two_diodes(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let (nets, before) = solved(
        arguments,
        pdk,
        "two_diodes",
        false,
        &[("g", 1.0)],
        &["DUT/X1/D.c", "DUT/X2/D.c"],
    );
    assert_eq!(before["X1/D.c"].value, nets["g"], "{pdk}");
    assert_eq!(before["X2/D.c"].value, nets["g"], "{pdk}");
    let pooled = refused(pdk, "two_diodes", true, "DUT/X1/D.c");
    println!("{pdk}: two_diodes' X1/D after layout: {pooled}");
    assert!(pooled.contains("X2/D"), "{pdk}: {pooled}");
}

/// two_rc: the placed blocks' pins on `n` and on the ground, held to the
/// extraction's record of their points, and a resistor's end inside X1.
fn two_rc(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let drives = [("a", 1.0), ("y", 0.0)];
    let paths = ["DUT/X1.b", "DUT/X2.a", "DUT/X1.vss", "DUT/X1/R.b"];
    let (nets, before) = solved(arguments, pdk, "two_rc", false, &drives, &paths);
    let n = before["X1.b"].value;
    assert_eq!(
        before["X1.b"].terms,
        [(Some("n".to_string()), 1.0)],
        "{pdk}"
    );
    assert_eq!(before["X2.a"].value, n, "{pdk}");
    assert_eq!(before["X1/R.b"].value, n, "{pdk}: X1's R's b on n");
    assert_eq!(before["X1.vss"].terms, [(None, 1.0)], "{pdk}");
    assert!(n > nets["y"] && n < nets["a"], "{pdk}: n at {n} V");

    let (_, after) = solved(arguments, pdk, "two_rc", true, &drives, &paths);
    // Each pin's terms, its points' weighted nodes as the extraction records
    // them: each node its point's weight over the number of points, a node
    // of the block's ground port none.
    let found = block("two_rc", pdk, true);
    let dut = found.dut.as_option().expect("a fixture");
    let [annotated] = dut.annotated.as_slice() else {
        panic!("{pdk}: the block's annotation alone");
    };
    let package = dut.testbench.as_option().expect("a package");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("its top");
    let grounds: Vec<&str> = top
        .ports
        .iter()
        .filter(|found| found.role.as_known() == Some(port::Role::GROUND))
        .map(|found| found.name.as_str())
        .collect();
    for (instance, pin, net) in [("X1", "b", "n"), ("X2", "a", "n"), ("X1", "vss", "vss")] {
        let record = annotated
            .pins
            .iter()
            .find(|found| found.instance == instance && found.pin == pin)
            .unwrap_or_else(|| panic!("{pdk}: no record of {instance}.{pin}"));
        let points = record.points.len() as f64;
        let mut expected = Vec::new();
        for point in &record.points {
            assert!(point.unbound.is_empty(), "{pdk}: {instance}.{pin} unbound");
            for node in &point.nodes {
                let named = (!grounds.contains(&node.node.as_str())).then(|| node.node.clone());
                expected.push((named, node.weight / points));
            }
        }
        let leaf = format!("{instance}.{pin}");
        let read = &after[&leaf];
        println!("{pdk}: two_rc's {leaf} after layout: {read:?}");
        assert_eq!(read.terms, expected, "{pdk}: {leaf} held to its record");
        for (node, _) in &read.terms {
            if let Some(node) = node {
                assert!(
                    of_net(node, net),
                    "{pdk}: {leaf}'s node {node} isn't of {net}"
                );
            }
        }
        let total: f64 = read.terms.iter().map(|(_, weight)| weight).sum();
        assert!(
            (total - 1.0).abs() < 1e-12,
            "{pdk}: {leaf}'s weights sum to {total}"
        );
        if net == "n" {
            assert!(
                (read.value - n).abs() < 1e-3,
                "{pdk}: {leaf} at {} V",
                read.value
            );
        } else {
            // The ground's share reads 0 V, and the rest the drop along its
            // wiring: at least one node of each, so that the case holds a
            // pin that is partly on the ground.
            let grounded = read.terms.iter().filter(|(node, _)| node.is_none()).count();
            assert!(
                grounded >= 1 && grounded < read.terms.len(),
                "{pdk}: {leaf} has {grounded} of {} nodes on the ground",
                read.terms.len()
            );
            assert!(read.value.abs() < 1e-3, "{pdk}: {leaf} at {} V", read.value);
        }
    }
    let end = &after["X1/R.b"];
    println!("{pdk}: X1's R's b after layout: {end:?}");
    for (node, _) in &end.terms {
        let node = node.as_deref().expect("a node of n");
        assert!(of_net(node, "n"), "{pdk}: X1's R's b's node {node}");
    }
    assert!((end.value - n).abs() < 1e-3, "{pdk}");
}

fn main() {
    let arguments = arguments();
    for pdk in &arguments["pdk"] {
        rc(&arguments, pdk);
        diode(&arguments, pdk);
        two_diodes(&arguments, pdk);
        two_rc(&arguments, pdk);
    }
}
