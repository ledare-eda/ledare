// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The break after layout on real blocks' extractions
//! (proposals/done/loops_inside_blocks.md, "After layout";
//! decisions/netlists_and_simulation.md, "A break moves a device's terminal
//! onto a node of its own, ..."):
//!
//! - **fd_ota's on gf180mcuD:** a cut at M11's gate, of a node of `cm`, and
//!   at M16's, of `cmfb`, with every finger's gate on its device's side, and
//!   M11's drain refused, naming the dummies that share its fingers'
//!   diffusion. It holds no figure of fd_ota's, whose sizes change apart
//!   from this test.
//! - **The OTA's `in_use` follower of the extracted OTA,** on each PDK,
//!   broken at M2's gate: its cut, of a node of `inn`; the follower broken
//!   there and rejoined, the probe at 0 V and 0 A and `VIN`'s drive as it
//!   was, is the extracted follower, of the same operating point and the
//!   same response at `out`, to the solver's tolerance; and its loop gain at
//!   the break, through the ngspice simulator's two programs and the
//!   runner's decoder, is positive and real at the analysis's lowest
//!   frequency.
//!
//! Its arguments (`spec_solved_testing`): `--postlayout=<name>=<path>`, the
//! OTA's post-layout pool's first round's requests and compile inputs on
//! it, and `--fd-ota=gf180mcuD=<path>`, fd_ota's on gf180mcuD
//! (`pool_first_requests`).

mod broken_testing;

use std::collections::BTreeMap;
use std::path::Path;

use buffa::MessageField;
use circuit::canonical;
use circuit_rust_proto::ledare::cards::card;
use circuit_rust_proto::ledare::{Module, Package, device, module};
use compile_rust_proto::ledare::sim::{Ac, Analysis, Fixture, Simulation, analysis};
use protocol_rust_proto::ledare::measurements::AnalysisResult;
use sim_compile_cut::{Cut, Refusal, cut};
use sim_compile_terminal::Pin;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use waveforms_read::{Values, Waveforms};

use broken_testing::{hertz, in_use, loop_gain};
use spec_solved_testing::{arguments, compile_inputs, compiled_and_solved, directory, result};

/// Whether `node` is a node of `net`, as the extraction names its nodes:
/// the net's own, or one of its wiring, `cm.t3` of `cm`.
fn on(node: &str, net: &str) -> bool {
    node.strip_prefix(net)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The block under test of `fixture`, a module of cards: the module, its
/// schematic, and its places, each a card's name and its device's.
fn block_under_test(fixture: &Fixture) -> (&Module, &Package, Vec<(&str, &str)>) {
    let package = fixture.testbench.as_option().expect("a testbench");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("a testbench of a netlist");
    };
    let dut = &netlist
        .instances
        .iter()
        .find(|instance| instance.name == "DUT")
        .expect("DUT")
        .module;
    let module = package
        .modules
        .iter()
        .find(|module| module.name == *dut)
        .expect("the block");
    assert!(
        matches!(module.body, Some(module::Body::Cards(_))),
        "{dut}: an extracted block"
    );
    let annotated = fixture
        .annotated
        .iter()
        .find(|annotated| annotated.module == *dut)
        .expect("its annotation");
    let places = annotated
        .places
        .places
        .iter()
        .map(|place| (place.instance.as_str(), place.device.as_str()))
        .collect();
    (
        module,
        annotated.schematic.as_option().expect("its schematic"),
        places,
    )
}

/// The nets of the card `name` of `module`, a module of cards.
fn card_nets<'a>(module: &'a Module, name: &str) -> &'a [String] {
    let Some(module::Body::Cards(cards)) = &module.body else {
        panic!("{} has no cards", module.name);
    };
    let found = cards
        .cards
        .iter()
        .find(|found| found.name == name)
        .unwrap_or_else(|| panic!("{} has no card {name}", module.name));
    match &found.element {
        Some(card::Element::Device(device)) => &device.nets,
        _ => panic!("{name} is no device's card"),
    }
}

/// Holds `cut`, of `device`'s gate on `net` in `module`, to separating
/// every finger's gate that `places` name: each on its device's side or the
/// cut's node, a node of `net`.
fn holds_every_finger(
    cut: &Cut,
    module: &Module,
    places: &[(&str, &str)],
    device: &str,
    net: &str,
) {
    assert!(on(&cut.node, net), "{device}: cut at {}", cut.node);
    let fingers: Vec<&str> = places
        .iter()
        .filter(|(_, of)| *of == device)
        .map(|(card, _)| *card)
        .collect();
    assert!(!fingers.is_empty(), "{device}'s fingers");
    for finger in fingers {
        let gate = &card_nets(module, finger)[1];
        assert!(
            *gate == cut.node || cut.device_side.contains(gate),
            "{device}: {finger}'s gate on {gate}, beyond the cut at {}",
            cut.node
        );
    }
}

/// fd_ota's extraction on gf180mcuD: a cut at M11's and M16's gates, and
/// M11's drain refused, naming the dummies on its fingers' nodes.
fn fd_ota(arguments: &BTreeMap<String, Vec<String>>) {
    let inputs = compile_inputs(
        arguments,
        "fd-ota",
        "gf180mcuD",
        "open_loop_response_compile_inputs.binpb",
    );
    let fixture = &inputs.fixtures[&inputs.calls[0].fixture];
    let (module, schematic, places) = block_under_test(fixture);
    let extracted = sim_compile::adapt::extract_fixture(fixture).expect("the fixture");
    for (device, net) in [("M11", "cm"), ("M16", "cmfb")] {
        let found = cut(module, schematic, Some(&places), device, Pin::Gate)
            .unwrap_or_else(|refusal| panic!("{device}'s gate: {refusal}"));
        holds_every_finger(&found, module, &places, device, net);
        // The compile program's edit splits the net there.
        let (_, probe) = sim_compile::adapt::broken(&extracted, &format!("DUT/{device}.g"))
            .unwrap_or_else(|why| panic!("{device}'s gate: {why}"));
        assert_eq!(probe.node, format!("{device}_g"));
        println!(
            "fd_ota gf180mcuD: {device}'s gate cuts at {}, its device's side {} nodes, {} \
             terminals moved",
            found.node,
            found.device_side.len(),
            found.moved.len()
        );
    }
    match cut(module, schematic, Some(&places), "M11", Pin::Drain) {
        Err(Refusal::Shared {
            device,
            pin,
            nodes,
            instead,
        }) => {
            assert_eq!((device.as_str(), pin), ("M11", Pin::Drain));
            assert!(!nodes.is_empty());
            for (node, others) in &nodes {
                assert!(on(node, "cmfb"), "{node}");
                assert!(!others.is_empty(), "{node}");
            }
            assert!(
                nodes
                    .iter()
                    .flat_map(|(_, others)| others)
                    .any(|other| other.ends_with(", a dummy's, which no place names")),
                "{nodes:?}"
            );
            // It names M11's gate, which a cut separates, in its place.
            assert!(
                instead
                    .iter()
                    .any(|other| other.pin == Pin::Gate && on(&other.node, "cm")),
                "{instead:?}"
            );
            println!(
                "fd_ota gf180mcuD: M11's drain refused, its nodes shared: {nodes:?}; instead: \
                 {instead:?}"
            );
        }
        other => panic!("M11's drain: {other:?}"),
    }
    let refused = sim_compile::adapt::broken(&extracted, "DUT/M11.d").expect_err("M11's drain");
    assert!(
        refused.starts_with("terminal 'DUT/M11.d': M11's drain doesn't break after layout")
            && refused.contains("break instead at M11's gate, whose net a cut splits at cm"),
        "{refused}"
    );
}

/// `fixture` broken at `path` by the compile program's edit and rejoined:
/// the probe's series source at 0 V AC as at DC, its shunt source at 0 A,
/// and every other source of the testbench's own its AC value as in
/// `fixture`, its top named by its content, its block's annotation moved to
/// the block's copy.
fn rejoined(fixture: &Fixture, path: &str) -> Fixture {
    let extracted = sim_compile::adapt::extract_fixture(fixture).expect("the fixture");
    let (found, probe) = sim_compile::adapt::broken(&extracted, path).expect("broken");
    let original = fixture.testbench.as_option().expect("a testbench");
    let sources: BTreeMap<&str, (f64, f64)> = original
        .modules
        .iter()
        .filter(|module| module.name == original.top)
        .filter_map(|module| match &module.body {
            Some(module::Body::Netlist(netlist)) => Some(&netlist.devices),
            _ => None,
        })
        .flatten()
        .filter_map(|source| {
            let value = match &source.kind {
                Some(device::Kind::VoltageSource(found)) => found.value.as_option(),
                Some(device::Kind::CurrentSource(found)) => found.value.as_option(),
                _ => None,
            }?;
            Some((
                source.name.as_str(),
                (value.ac_magnitude, value.ac_phase_degrees),
            ))
        })
        .collect();
    let mut package = found.testbench.clone();
    let top = package.top.clone();
    let at = package
        .modules
        .iter()
        .position(|module| module.name == top)
        .expect("its top");
    let Some(module::Body::Netlist(netlist)) = &mut package.modules[at].body else {
        panic!("a testbench of a netlist");
    };
    let mut block = String::new();
    for instance in &netlist.instances {
        if instance.name == "DUT" {
            block = instance.module.clone();
        }
    }
    for source in &mut netlist.devices {
        let value = match &mut source.kind {
            Some(device::Kind::VoltageSource(found)) => found.value.as_option_mut(),
            Some(device::Kind::CurrentSource(found)) => found.value.as_option_mut(),
            _ => None,
        };
        let Some(value) = value else {
            continue;
        };
        if source.name == probe.series || source.name == probe.shunt {
            value.ac_magnitude = 0.0;
            value.ac_phase_degrees = 0.0;
        } else if let Some((magnitude, phase)) = sources.get(source.name.as_str()) {
            value.ac_magnitude = *magnitude;
            value.ac_phase_degrees = *phase;
        }
    }
    let hash = canonical::module_hash(&package, &top).expect("its hash");
    let named = format!(
        "{}_{}",
        top.rsplit_once('_').map_or(top.as_str(), |(base, _)| base),
        &hash[..12]
    );
    package.modules[at].name = named.clone();
    package.top = named;
    let package = canonical::canonicalize(&package).expect("canonical");
    let mut annotated = fixture.annotated.clone();
    assert_eq!(annotated.len(), 1, "the block's annotation alone");
    annotated[0].module = block;
    Fixture {
        testbench: MessageField::some(package),
        annotated,
        ..Default::default()
    }
}

/// Each series of `analysis`, a voltage `v(<net>)` and a source's current
/// `i(<source>)`, its values' real and imaginary parts, read of its plot in
/// `root`'s results.
fn series(root: &Path, analysis: &AnalysisResult) -> BTreeMap<String, Vec<(f64, f64)>> {
    let plot = analysis.plot.as_option().expect("a plot");
    let path = root
        .join("ordinary_results_0")
        .join(&plot.session)
        .join(&plot.file);
    // SAFETY: the test's own file, which nothing modifies while it reads it.
    let waveforms = unsafe { Waveforms::open(&path) }.expect("the plot");
    let named = (analysis.voltages.iter().map(|found| ("v", found)))
        .chain(analysis.currents.iter().map(|found| ("i", found)));
    let mut found = BTreeMap::new();
    for (quantity, one) in named {
        let index = one
            .values
            .as_option()
            .and_then(|values| values.vector)
            .expect("its vector") as usize;
        let values: Vec<(f64, f64)> = match waveforms.vector(index).expect("its values") {
            Values::Real(real) => real.to_vec().into_iter().map(|re| (re, 0.0)).collect(),
            Values::Complex { real, imaginary } => {
                real.to_vec().into_iter().zip(imaginary.to_vec()).collect()
            }
        };
        found.insert(format!("{quantity}({})", one.name), values);
    }
    found
}

/// The OTA's `in_use` follower of the extracted OTA on `pdk`, broken at
/// M2's gate.
fn ota_follower(arguments: &BTreeMap<String, Vec<String>>, pdk: &str) {
    let (as_is, planned) = in_use(arguments, "postlayout", pdk);
    let (module, schematic, places) = block_under_test(&as_is);
    let found = cut(module, schematic, Some(&places), "M2", Pin::Gate)
        .unwrap_or_else(|refusal| panic!("{pdk}: M2's gate: {refusal}"));
    holds_every_finger(&found, module, &places, "M2", "inn");
    let rejoined = rejoined(&as_is, "DUT/M2.g");
    let ac = Analysis {
        kind: Some(analysis::Kind::Ac(Box::new(Ac {
            start: hertz(1.0),
            stop: hertz(10e9),
            points_per_decade: 20,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let op = Analysis {
        kind: Some(analysis::Kind::Op(Box::default())),
        ..Default::default()
    };
    let response = Simulation {
        analyses: vec![op, ac.clone()],
        ..Default::default()
    };
    let broken = Simulation {
        analyses: vec![ac],
        broken: vec!["DUT/M2.g".to_string()],
        ..Default::default()
    };
    let simulations = StageSimulations {
        fixtures: vec![as_is, rejoined],
        simulations: [
            ("extracted", 0u32, &response),
            ("rejoined", 1, &response),
            ("broken", 0, &broken),
        ]
        .map(|(invocation, fixture, simulation)| StageSimulation {
            invocation: invocation.to_string(),
            fixture,
            simulation: MessageField::some(simulation.clone()),
            ..planned.clone()
        })
        .to_vec(),
        ..Default::default()
    };
    let root = directory(&format!("broken_after_layout_{pdk}"));
    let (stages, _, _) = compiled_and_solved(arguments, pdk, &simulations, &root);

    // Rejoined at 0 V and 0 A, the extracted circuit: every net and source
    // of the extracted follower's at its operating point, and its response
    // at `out` to VIN's drive.
    let extracted = result(&stages, 0);
    let rejoined = result(&stages, 1);
    let [extracted_op, extracted_ac] = extracted.analyses.as_slice() else {
        panic!("{pdk}: two analyses");
    };
    let [rejoined_op, rejoined_ac] = rejoined.analyses.as_slice() else {
        panic!("{pdk}: two analyses");
    };
    let (before, after) = (series(&root, extracted_op), series(&root, rejoined_op));
    let mut volts = 0.0f64;
    let mut amperes = 0.0f64;
    for (name, values) in &before {
        let other = after
            .get(name)
            .unwrap_or_else(|| panic!("{pdk}: {name} of the rejoined follower"));
        let difference = (values[0].0 - other[0].0).abs();
        if name.starts_with("v(") {
            volts = volts.max(difference);
        } else {
            amperes = amperes.max(difference / values[0].0.abs().max(1e-6));
        }
    }
    let (before, after) = (series(&root, extracted_ac), series(&root, rejoined_ac));
    let out = &before["v(out)"];
    let rejoined_out = &after["v(out)"];
    assert_eq!(out.len(), rejoined_out.len(), "{pdk}");
    let response = out
        .iter()
        .zip(rejoined_out)
        .map(|((re, im), (other_re, other_im))| {
            (re - other_re).hypot(im - other_im) / re.hypot(*im)
        })
        .fold(0.0f64, f64::max);
    println!(
        "{pdk}: M2's gate cuts at {}; rejoined, the operating point within {volts:.1e} V and \
         {amperes:.1e} of each source's current (1 uA floor), the response at out within \
         {response:.1e}",
        found.node
    );
    // Measured within 1.1e-12 V, 1.1e-10 (relative to max(|i|, 1 uA); 4.7e-21
    // on sky130A) and 7.4e-10 across both PDKs (2026-12-19): well below
    // ngspice's VNTOL=1e-6 V and ABSTOL=1e-12 A even when the extra probe row
    // shifts Newton exit by one iteration.
    assert!(
        volts < 1e-9,
        "{pdk}: the operating point within {volts:e} V"
    );
    assert!(
        amperes < 1e-9,
        "{pdk}: the sources' currents within {amperes:e} (1 uA floor)"
    );
    assert!(
        response < 1e-8,
        "{pdk}: the response at out within {response:e}"
    );

    // The loop gain at the break: positive and real at 1 Hz, and through 1
    // above it.
    let (real, imaginary) = loop_gain(&stages, 2);
    assert!(
        real[0] > 1.0 && imaginary[0].abs() < 1e-2 * real[0],
        "{pdk}: T at 1 Hz {}{:+}j",
        real[0],
        imaginary[0]
    );
    let magnitude = |at: usize| real[at].hypot(imaginary[at]);
    assert!(
        (1..real.len()).any(|at| magnitude(at - 1) >= 1.0 && magnitude(at) < 1.0),
        "{pdk}: no crossover"
    );
    println!(
        "{pdk}: T at 1 Hz {:.6e}{:+.3e}j after layout",
        real[0], imaginary[0]
    );
}

fn main() {
    let arguments = arguments();
    fd_ota(&arguments);
    for pdk in &arguments["pdk"] {
        ota_follower(&arguments, pdk);
    }
}
