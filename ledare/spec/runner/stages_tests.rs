// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader of a pool's stages (stages.rs): a simulation placed by its
//! stage's index, its session found in its set's results of its member's
//! stage, its plots decoded by its bindings' labels, refused where a plot is
//! missing, empty, of another role or lacks a vector, a noise analysis's
//! spectra and a complex plot's parts bit for bit, a directory read of
//! private copies, its read-backs' problems in order, of its simulation's
//! seed or of every seed, stages that don't agree refused, and the files of
//! simulations that the in-process callers write; each written as the PDK's
//! programs would write it (stages_testing.rs).

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Netlist, Package, Port, SourceValue, VoltageSource, device,
    module, port,
};
use spec_decode::compile;
use spec_decode::lookup::Lookup;
use spec_decode::results::Unread;
use spec_decode::stages::{Stages, alone, batch, decoded, names, read_back, read_backs};
use stages_testing::{Plot, Pool, Session, ac, noise, op, problems, simulation, simulations, tran};

/// A directory of the test's own.
fn scratch(name: &str) -> std::path::PathBuf {
    let base: std::path::PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("stages_tests-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// A testbench of a voltage source `VIN` from `in` to its ground `gnd`, an
/// instance `DUT` of `cell` between `in` and `out`, and `cell`, a netlist of
/// a net `mid`.
fn fixture() -> compile::Fixture {
    let port_of = |name: &str, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let cell = Module {
        name: "cell".to_string(),
        ports: vec![
            port_of("a", port::Role::SIGNAL),
            port_of("y", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string(), "mid".to_string(), "y".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let bench = Module {
        name: "bench".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![port_of("gnd", port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string(), "in".to_string(), "out".to_string()],
            devices: vec![circuit_rust_proto::ledare::Device {
                name: "VIN".to_string(),
                kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                    p: "in".to_string(),
                    n: "gnd".to_string(),
                    value: MessageField::some(SourceValue {
                        dc: 1.0,
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: "cell".to_string(),
                connections: ["a", "y"]
                    .iter()
                    .zip(["in", "out"])
                    .map(|(port, net)| Connection {
                        port: port.to_string(),
                        net: net.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    compile::Fixture {
        testbench: MessageField::some(Package {
            top: "bench".to_string(),
            modules: vec![cell, bench],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An operating point and a transient of the fixture, probing `DUT/mid`,
/// each a pool's one simulation of a stage of its own: the first's session
/// of `first`, the second's of `second`.
fn pool(name: &str, first: Session, second: Session) -> (Pool, compile::Fixture) {
    let fixture = fixture();
    let mut pool = Pool::new(&scratch(name));
    pool.stage(
        simulations(&[("t/0", fixture.clone(), simulation(&[op()], &["DUT/mid"]))]),
        vec![first],
    );
    pool.stage(
        simulations(&[("t/0", fixture.clone(), simulation(&[tran()], &[]))]),
        vec![second],
    );
    (pool, fixture)
}

/// The operating point of the fixture, each value its label's.
fn point() -> Plot {
    Plot::real(
        "op",
        &[
            ("v(in)", &[1.0]),
            ("v(out)", &[0.5]),
            ("i(VIN)", &[-1e-3]),
            ("v(DUT/mid)", &[0.75]),
        ],
    )
}

/// A transient of the fixture of two points, `v(out)` twice, the later
/// read.
fn transient() -> Plot {
    Plot::real(
        "tran",
        &[
            ("time", &[0.0, 1e-9]),
            ("v(out)", &[9.0, 9.0]),
            ("v(in)", &[1.0, 1.1]),
            ("i(VIN)", &[0.0, -1e-3]),
            ("v(out)", &[0.25, 0.5]),
        ],
    )
}

/// A simulation's analyses name their plots, by its member's set, its
/// session, each file as its index names it and the plot's points, and each
/// series its vector's position there, found by its bindings' labels, which
/// the plot's values give as a type's program reads them.
#[test]
fn a_simulation_decodes_by_its_bindings_labels() {
    let (decoding, fixture) = pool(
        "decodes",
        Session::of(vec![point()]),
        Session::of(vec![transient()]),
    );
    let stages = decoding.stages();
    let point_of = stages.simulated(0, 0).expect("placed");
    assert_eq!(point_of.member.session, "s0_0");
    let session = stages.session(point_of.member, false).expect("its session");
    assert_eq!(session.found_in(), Some(0));
    let lookup = Lookup::for_fixture(&fixture, &["DUT/mid".to_string()]).expect("a lookup");
    let found = decoded(&point_of, &session, &lookup).expect("decoded");
    let [analysis] = found.analyses.as_slice() else {
        panic!("one analysis");
    };
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!(
        (
            place.set.as_str(),
            place.session.as_str(),
            place.file.as_str(),
            place.points
        ),
        ("ordinary", "s0_0", "0_0_op.arrow", 1)
    );
    let named: Vec<(&str, Option<u32>, f64)> = analysis
        .voltages
        .iter()
        .map(|v| {
            (
                v.name.as_str(),
                v.values.vector,
                decoding.real(analysis, &v.values)[0],
            )
        })
        .collect();
    assert_eq!(named, [("in", Some(0), 1.0), ("out", Some(1), 0.5)]);
    assert_eq!(analysis.currents[0].name, "VIN");
    assert_eq!(analysis.currents[0].values.vector, Some(2));
    assert_eq!(
        decoding.real(analysis, &analysis.currents[0].values),
        [-1e-3]
    );
    assert_eq!(analysis.probes[0].inside, ["DUT"]);
    assert_eq!(analysis.probes[0].net, "mid");
    assert_eq!(analysis.probes[0].values.vector, Some(3));
    assert_eq!(decoding.real(analysis, &analysis.probes[0].values), [0.75]);
    assert_eq!(analysis.ground, "gnd");
    // The sweep is the first vector's; a vector of a label twice is the
    // later.
    let transient_of = stages.simulated(1, 0).expect("placed");
    let session = stages
        .session(transient_of.member, false)
        .expect("its session");
    // Stage 1's ordinary results: after the set's stage 0.
    assert_eq!(session.found_in(), Some(1));
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("a lookup");
    let found = decoded(&transient_of, &session, &lookup).expect("decoded");
    let analysis = &found.analyses[0];
    assert_eq!(analysis.sweep.vector, Some(0));
    assert_eq!(decoding.real(analysis, &analysis.sweep), [0.0, 1e-9]);
    assert_eq!(analysis.voltages[1].values.vector, Some(4));
    assert_eq!(
        decoding.real(analysis, &analysis.voltages[1].values),
        [0.25, 0.5]
    );
}

#[test]
fn a_plot_missing_empty_of_another_role_or_short_of_a_vector_is_refused() {
    let lookup = Lookup::for_fixture(&fixture(), &["DUT/mid".to_string()]).expect("a lookup");
    let refused = |name: &str, session: Session| -> String {
        let (refusing, _) = pool(name, session, Session::of(vec![transient()]));
        let stages = refusing.stages();
        let simulated = stages.simulated(0, 0).expect("placed");
        let session = stages
            .session(simulated.member, false)
            .expect("its session");
        match decoded(&simulated, &session, &lookup) {
            Err(Unread::Data(why)) => why,
            found => panic!("{found:?}"),
        }
    };
    let missing = refused(
        "missing",
        Session {
            plots: vec![None],
            ..Default::default()
        },
    );
    assert_eq!(missing, "s0_0 has no output 0_0_op.arrow");
    let empty = refused(
        "empty",
        Session {
            plots: vec![Some(Err(Vec::new()))],
            ..Default::default()
        },
    );
    assert_eq!(empty, "the result of analysis 0 (op) isn't one plot");
    let mut other = point();
    other.role = "dc".to_string();
    assert_eq!(
        refused("other", Session::of(vec![other])),
        "the result of analysis 0 (op) is a plot of 'dc'"
    );
    let mut short = point();
    short.vectors.remove(1);
    assert_eq!(
        refused("short", Session::of(vec![short])),
        "the result of analysis 0 (op) has no vector 'v(out)' (it has: v(in), i(VIN), v(DUT/mid))"
    );
    let garbled = refused(
        "garbled",
        Session {
            plots: vec![Some(Err(b"not an arrow file".to_vec()))],
            ..Default::default()
        },
    );
    assert!(
        garbled.starts_with("0_0_op.arrow of s0_0 doesn't read as a plot: "),
        "{garbled}"
    );
}

#[test]
fn a_session_missing_or_of_another_request_is_refused() {
    let (mut sessions, _) = pool(
        "sessions",
        Session::of(vec![point()]),
        Session::of(vec![transient()]),
    );
    let refused = |pool: &Pool| {
        let stages = pool.stages();
        let simulated = stages.simulated(1, 0).expect("placed");
        stages.session(simulated.member, false).err()
    };
    let missing = |pool: &Pool| {
        let stages = pool.stages();
        let simulated = stages.simulated(1, 0).expect("placed");
        stages.missing(simulated.member)
    };
    assert!(!missing(&sessions));
    // An index that names a session that its results don't hold, which is
    // missing (`Stages::missing`).
    sessions.compiled_mut()[1].members[0].session = "absent".to_string();
    assert_eq!(
        refused(&sessions),
        Some(Unread::Data("missing simulation result k1_0".to_string()))
    );
    assert!(missing(&sessions));
    // A session's directory whose result is another request's.
    let results = sessions.directory("ordinary", 1);
    std::fs::rename(results.join("s1_0"), results.join("moved")).expect("moved");
    sessions.compiled_mut()[1].members[0].session = "moved".to_string();
    assert_eq!(
        refused(&sessions),
        Some(Unread::Data(
            "result identity mismatch for k1_0".to_string()
        ))
    );
    assert!(!missing(&sessions));
    // A session of a set that the pool has no results of.
    sessions.compiled_mut()[1].members[0].set = "other".to_string();
    assert_eq!(
        refused(&sessions),
        Some(Unread::Data("no results of the set other".to_string()))
    );
}

#[test]
fn read_backs_give_the_whole_netlists_problems_then_the_seeds() {
    let (first, _) = pool(
        "read_back",
        Session {
            whole: Some(problems(&["whole"])),
            seeded: Some(problems(&["seed 0: a", "seed 0: b"])),
            ..Session::of(vec![point()])
        },
        Session::of(vec![transient()]),
    );
    let stages = first.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert_eq!(
        read_back(&simulated, &session).expect("read"),
        ["whole", "seed 0: a", "seed 0: b"]
    );
    // A member that reads nothing back has no problem.
    let simulated = stages.simulated(1, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert_eq!(read_back(&simulated, &session), Ok(Vec::new()));
    // A record that its solve program couldn't read refuses the session in
    // its words.
    let (unread, _) = pool(
        "unread",
        Session {
            whole: Some(Default::default()),
            seeded: Some(result_rust_proto::ledare::sim::Record {
                unread: "stress_0.show: no instance".to_string(),
                ..Default::default()
            }),
            ..Session::of(vec![point()])
        },
        Session::of(vec![transient()]),
    );
    let stages = unread.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert_eq!(
        read_back(&simulated, &session),
        Err(Unread::Data("stress_0.show: no instance".to_string()))
    );
}

#[test]
fn stages_that_dont_agree_are_refused() {
    let (agreed, _) = pool(
        "agree",
        Session::of(vec![point()]),
        Session::of(vec![transient()]),
    );
    let compiled = agreed.compiled().to_vec();
    let stages = agreed.stages();
    let files = stages.simulations().to_vec();
    // SAFETY: the test's own directories, which nothing else writes while
    // it reads them.
    let fewer = unsafe { Stages::new(compiled[..1].to_vec(), files.clone(), agreed.results()) };
    assert_eq!(
        fewer.err().as_deref(),
        Some("1 stages' indexes, and 2 stages' simulations")
    );
    let swapped = vec![compiled[1].clone(), compiled[0].clone()];
    // SAFETY: as above.
    let swapped = unsafe { Stages::new(swapped, files.clone(), agreed.results()) };
    assert_eq!(
        swapped.err().as_deref(),
        Some("the index given as stage 0's is of stage 1")
    );
    // Sets given interleaved, `ordinary=A0 mismatch=B0 ordinary=A1
    // mismatch=B1`, which would place A1 at ordinal 1 though it was given
    // at 2, and a set's directories together, in any set's order.
    let named = |set: &str, directory: &str| (set.to_string(), std::path::PathBuf::from(directory));
    let interleaved = vec![
        named("ordinary", "A0"),
        named("mismatch", "B0"),
        named("ordinary", "A1"),
        named("mismatch", "B1"),
    ];
    // SAFETY: as above; nothing is read of the directories.
    let refused = unsafe { Stages::new(compiled.clone(), files.clone(), interleaved) };
    assert_eq!(
        refused.err().as_deref(),
        Some(
            "the set ordinary's results directories aren't together: one is given after \
             another set's began"
        )
    );
    let together = vec![
        named("mismatch", "B0"),
        named("mismatch", "B1"),
        named("ordinary", "A0"),
        named("ordinary", "A1"),
    ];
    // SAFETY: as above.
    assert!(unsafe { Stages::new(compiled.clone(), files.clone(), together) }.is_ok());
    assert_eq!(
        stages.simulated(2, 0).err(),
        Some(Unread::Data("no index of stage 2".to_string()))
    );
    assert_eq!(
        stages.simulated(0, 1).err(),
        Some(Unread::Data("stage 0: no simulation 1".to_string()))
    );
}

#[test]
fn noise_spectra_and_complex_parts_are_named_and_read_bit_for_bit() {
    let fixture = fixture();
    let mut pool = Pool::new(&scratch("spectra"));
    let complex = Plot::complex(
        "ac",
        &[
            ("frequency", &[(-0.0, 0.0), (42.0, f64::NAN)]),
            ("v(in)", &[(1.0, 0.0), (1.0, -0.0)]),
            ("v(out)", &[(0.5, -0.25), (-0.0, 0.125)]),
            ("i(VIN)", &[(-1e-3, 2e-4), (-5e-4, 1e-4)]),
        ],
    );
    let spectra = Plot::real(
        "noise",
        &[
            ("frequency", &[10.0, 100.0]),
            ("output_noise_spectrum", &[2e-9, 4e-9]),
            ("input_noise_spectrum", &[1e-9, 3e-9]),
        ],
    );
    pool.stage(
        simulations(&[("t/0", fixture.clone(), simulation(&[ac(), noise()], &[]))]),
        vec![Session::of(vec![complex, spectra])],
    );
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages.session(simulated.member, true).expect("its session");
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("a lookup");
    let found = decoded(&simulated, &session, &lookup).expect("decoded");
    let [ac, noise] = found.analyses.as_slice() else {
        panic!("two analyses");
    };
    // A complex sweep names its vector, whose two parts the plot keeps, so
    // that Python computes `np.real(real + 1j * imag)` of them, whose bits
    // decode_test.py holds.
    assert_eq!(ac.sweep.vector, Some(0));
    let (real, imaginary) = pool.values(ac, &ac.sweep);
    assert_eq!(real[0].to_bits(), (-0.0_f64).to_bits());
    assert_eq!(imaginary[0].to_bits(), 0.0_f64.to_bits());
    assert_eq!(real[1], 42.0);
    assert!(imaginary[1].is_nan());
    let out = &ac.voltages[1].values;
    assert_eq!(out.vector, Some(2));
    let (real, imaginary) = pool.values(ac, out);
    assert_eq!(real[0].to_bits(), 0.5_f64.to_bits());
    assert_eq!(imaginary[0].to_bits(), (-0.25_f64).to_bits());
    assert_eq!(real[1].to_bits(), (-0.0_f64).to_bits());
    assert_eq!(imaginary[1].to_bits(), 0.125_f64.to_bits());
    // A noise analysis names its two spectra alone, and keeps the ground.
    assert_eq!(
        (
            noise.sweep.vector,
            noise.output_noise.vector,
            noise.input_noise.vector
        ),
        (Some(0), Some(1), Some(2))
    );
    assert_eq!(pool.real(noise, &noise.sweep), [10.0, 100.0]);
    assert_eq!(pool.real(noise, &noise.output_noise), [2e-9, 4e-9]);
    assert_eq!(pool.real(noise, &noise.input_noise), [1e-9, 3e-9]);
    assert!(noise.voltages.is_empty() && noise.currents.is_empty());
    assert_eq!(noise.ground, "gnd");
}

#[test]
fn a_directory_read_of_copies_refuses_what_it_refuses_in_place() {
    use std::os::unix::fs::PermissionsExt;
    let lookup = Lookup::for_fixture(&fixture(), &["DUT/mid".to_string()]).expect("a lookup");
    let (garbled, _) = pool(
        "copies",
        Session {
            plots: vec![Some(Err(b"not an arrow file".to_vec()))],
            ..Default::default()
        },
        Session::of(vec![transient()]),
    );
    let stages = garbled.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let refused = |copying: bool| {
        let session = stages
            .session(simulated.member, copying)
            .expect("its session");
        match decoded(&simulated, &session, &lookup) {
            Err(Unread::Data(why)) => why,
            found => panic!("{found:?}"),
        }
    };
    assert_eq!(refused(true), refused(false));
    // A plot that can't be opened for its copy is the machine's.
    let plot = garbled.directory("ordinary", 0).join("s0_0/0_0_op.arrow");
    std::fs::set_permissions(&plot, std::fs::Permissions::from_mode(0o000)).expect("closed");
    let session = stages.session(simulated.member, true).expect("its session");
    let found = decoded(&simulated, &session, &lookup);
    std::fs::set_permissions(&plot, std::fs::Permissions::from_mode(0o644)).expect("opened");
    assert!(matches!(found, Err(Unread::Io(_))), "{found:?}");
}

#[test]
fn a_sessions_read_backs_give_every_seeds_problems() {
    let (first, _) = pool(
        "read_backs",
        Session {
            whole: Some(problems(&["whole"])),
            seeded: Some(problems(&["seed 0: a"])),
            ..Session::of(vec![point()])
        },
        Session::of(vec![transient()]),
    );
    let stages = first.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert_eq!(
        read_backs(simulated.member, &session).expect("read"),
        ["whole", "seed 0: a"]
    );
    let simulated = stages.simulated(1, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert_eq!(read_backs(simulated.member, &session), Ok(Vec::new()));
}

#[test]
fn a_calls_simulations_are_written_alone_and_batched_once_each() {
    let fixture = fixture();
    let mut condition = compile::Condition {
        sample: 3,
        mismatch: true,
        ..Default::default()
    };
    let taken = simulations_rust_proto::ledare::sim::TakenEstimate {
        name: "estimated_resistor_mismatch".to_string(),
        ..Default::default()
    };
    let inputs = spec_decode::protocol::CompileInputs {
        fixtures: [("bench".to_string(), fixture.clone())]
            .into_iter()
            .collect(),
        calls: vec![spec_decode::protocol::CompileCall {
            id: "c/0".to_string(),
            fixture: "bench".to_string(),
            condition: MessageField::some(condition.clone()),
            ..Default::default()
        }],
        estimates: vec![taken.clone()],
        ..Default::default()
    };
    let plans = [simulation(&[op()], &[]), simulation(&[tran()], &[])];
    let each = alone(&inputs, "c/0", &plans, &[]).expect("written");
    assert_eq!(each.len(), 2);
    for (position, file) in each.iter().enumerate() {
        let [placed] = file.simulations.as_slice() else {
            panic!("one simulation");
        };
        assert_eq!(placed.invocation, "c/0");
        assert_eq!(placed.position as usize, position);
        // Its type named none.
        assert_eq!(placed.name, "");
        // A Monte Carlo sample deals the block's choices.
        assert_eq!(placed.estimates, [0]);
        assert_eq!(file.estimates, std::slice::from_ref(&taken));
        assert_eq!(file.fixtures, std::slice::from_ref(&fixture));
    }
    assert_eq!(
        alone(&inputs, "other", &plans, &[]),
        Err("the compile inputs have no call other".to_string())
    );
    // A nominal simulation deals none.
    condition.sample = 0;
    let mut nominal = inputs.clone();
    nominal.calls[0].condition = MessageField::some(condition);
    let found = alone(&nominal, "c/0", &plans, &[]).expect("written");
    assert!(found[0].simulations[0].estimates.is_empty());
    // Batched, each fixture and choice once, each place apart.
    let joined = batch(&[each[0].clone(), each[1].clone(), found[0].clone()]).expect("batched");
    assert_eq!(joined.fixtures, [fixture]);
    assert_eq!(joined.estimates, [taken]);
    let places: Vec<(&str, u32, u32, &[u32])> = joined
        .simulations
        .iter()
        .map(|s| {
            (
                s.invocation.as_str(),
                s.position,
                s.fixture,
                s.estimates.as_slice(),
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            ("c/0", 0, 0, &[0][..]),
            ("c/0", 1, 0, &[0][..]),
            ("c/0", 2, 0, &[][..])
        ]
    );
    let mut broken = each[0].clone();
    broken.simulations[0].estimates = vec![4];
    assert_eq!(
        batch(&[broken]),
        Err("simulations file 0: its simulation names estimate 4, of 1".to_string())
    );
}

/// A simulation that breaks a loop at `DUT/M1.g`, of one AC analysis, its
/// series run's plot `series` and, where given, its shunt run's `shunt`,
/// each its frequency, its break's node's voltage `v(x)` and its series
/// source's current `i(Vseries)`, its index naming the second run's plot
/// and its break as the compile program does.
fn broken_pool(name: &str, series: Plot, shunt: Option<Plot>) -> Pool {
    let mut pool = Pool::new(&scratch(name));
    let mut planned = simulation(&[ac()], &[]);
    planned.broken = vec!["DUT/M1.g".to_string()];
    pool.stage(
        simulations(&[("t/0", fixture(), planned)]),
        vec![Session::of(vec![series])],
    );
    if let Some(shunt) = shunt {
        shunt.write(
            &pool
                .directory(stages_testing::ORDINARY, 0)
                .join("s0_0")
                .join("0_0_shunt.arrow"),
        );
    }
    let compiled = &mut pool.compiled_mut()[0];
    compiled.simulations[0]
        .outputs
        .as_option_mut()
        .expect("outputs")
        .shunt = "0_0_shunt.arrow".to_string();
    compiled.bindings[0].broken = MessageField::some(index_rust_proto::ledare::sim::Break {
        node: MessageField::some(stages_testing::bound(&["x"], &["x"])),
        source: MessageField::some(stages_testing::bound(&["series"], &["Vseries"])),
        ..Default::default()
    });
    pool
}

/// A run's plot of `x`'s voltage and the series source's current.
fn run(voltage: &[(f64, f64)], current: &[(f64, f64)]) -> Plot {
    Plot::complex(
        "ac",
        &[
            ("frequency", &[(1.0, 0.0), (10.0, 0.0)]),
            ("v(x)", voltage),
            ("i(Vseries)", current),
            ("v(in)", &[(0.0, 0.0), (0.0, 0.0)]),
            ("i(VIN)", &[(0.0, 0.0), (0.0, 0.0)]),
        ],
    )
}

fn decoded_alone(pool: &Pool) -> Result<spec_decode::protocol::SimulationResult, Unread> {
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("simulated");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    let lookup = Lookup::for_fixture(simulated.fixture, &[]).expect("a lookup");
    decoded(&simulated, &session, &lookup)
}

#[test]
fn a_break_decodes_to_the_loop_gain_of_its_two_runs_by_value() {
    let series_voltage = [(0.4, 0.1), (0.3, -0.2)];
    let series_current = [(-1e-3, 2e-4), (5e-4, 1e-4)];
    let shunt_voltage = [(2.0, -0.5), (1.5, 0.25)];
    let shunt_current = [(0.6, 0.05), (0.7, -0.1)];
    let pool = broken_pool(
        "broken",
        run(&series_voltage, &series_current),
        Some(run(&shunt_voltage, &shunt_current)),
    );
    let result = decoded_alone(&pool).expect("decoded");
    let [analysis] = result.analyses.as_slice() else {
        panic!("one analysis");
    };
    // T alone, by its values, of the series run's sweep; no other series.
    assert!(analysis.voltages.is_empty() && analysis.currents.is_empty());
    assert!(analysis.probes.is_empty());
    let place = analysis.plot.as_option().expect("its plot");
    assert_eq!((place.file.as_str(), place.points), ("0_0_ac.arrow", 2));
    let parts = |values: &[(f64, f64)]| sim_compile_broken::Parts {
        real: values.iter().map(|(re, _)| *re).collect(),
        imaginary: values.iter().map(|(_, im)| *im).collect(),
    };
    let expected = sim_compile_broken::loop_gains(
        &parts(&series_voltage),
        &parts(&series_current),
        &parts(&shunt_voltage),
        &parts(&shunt_current),
    )
    .expect("T");
    let broken = analysis.broken.as_option().expect("T");
    assert_eq!(broken.real, expected.real);
    assert_eq!(broken.imaginary, expected.imaginary);
    let (sweep, _) = pool.values(analysis, analysis.sweep.as_option().expect("a sweep"));
    assert_eq!(sweep, vec![1.0, 10.0]);
}

#[test]
fn a_break_without_its_second_run_or_its_vectors_is_refused() {
    let two = [(1.0, 0.0), (1.0, 0.0)];
    let refused = |pool: Pool| match decoded_alone(&pool) {
        Err(Unread::Data(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        refused(broken_pool("no_shunt", run(&two, &two), None)),
        "s0_0 has no output 0_0_shunt.arrow"
    );
    let short = Plot::complex(
        "ac",
        &[
            ("frequency", &[(1.0, 0.0)]),
            ("v(x)", &[(1.0, 0.0)]),
            ("i(Vseries)", &[(1.0, 0.0)]),
        ],
    );
    assert_eq!(
        refused(broken_pool("short", run(&two, &two), Some(short))),
        "the shunt run's plot of a break has 1 points, and the series run's 2"
    );
    let unbound = Plot::complex(
        "ac",
        &[("frequency", &[(1.0, 0.0), (10.0, 0.0)]), ("v(x)", &two)],
    );
    assert_eq!(
        refused(broken_pool("unbound", run(&two, &two), Some(unbound))),
        "the shunt run's plot has no vector 'i(Vseries)' (it has: frequency, v(x))"
    );
    let mut nameless = broken_pool("nameless", run(&two, &two), Some(run(&two, &two)));
    nameless.compiled_mut()[0].simulations[0]
        .outputs
        .as_option_mut()
        .expect("outputs")
        .shunt
        .clear();
    assert_eq!(
        refused(nameless),
        "a simulation that breaks a loop, of which its index names no shunt run's plot"
    );
}

/// A name that a type gave a simulation travels with it into its stage's
/// file, of a call alone and of a pool, and a reader is given it as the
/// simulation's (`Simulated::name`); a simulation that its type named not
/// is known by its place alone.
#[test]
fn a_simulations_name_travels_to_its_readers() {
    let fixture = fixture();
    let inputs = spec_decode::protocol::CompileInputs {
        fixtures: [("bench".to_string(), fixture.clone())]
            .into_iter()
            .collect(),
        calls: vec![spec_decode::protocol::CompileCall {
            id: "c/0".to_string(),
            fixture: "bench".to_string(),
            condition: MessageField::some(compile::Condition::default()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let plans = [simulation(&[op()], &[]), simulation(&[tran()], &[])];
    let given = ["code 3071".to_string(), String::new()];
    let each = alone(&inputs, "c/0", &plans, &given).expect("written");
    let found: Vec<&str> = each
        .iter()
        .map(|file| file.simulations[0].name.as_str())
        .collect();
    assert_eq!(found, ["code 3071", ""]);
    // The simulation itself, which its compile program lowers, holds no
    // name: a named simulation's is the unnamed one's to the byte.
    let unnamed = alone(&inputs, "c/0", &plans, &[]).expect("written");
    for (named, unnamed) in each.iter().zip(&unnamed) {
        assert_eq!(
            named.simulations[0].simulation,
            unnamed.simulations[0].simulation
        );
    }
    assert_eq!(
        alone(&inputs, "c/0", &plans, &given[..1]),
        Err(
            "c/0: expected either no names or one entry per simulation, got 1 for 2 simulations"
                .to_string()
        )
    );
    assert_eq!(
        names(2, &["fine scan".to_string(), "fine scan".to_string()]),
        Err("two simulations of a stage are named 'fine scan'".to_string())
    );
    // Unnamed simulations may be several.
    assert_eq!(names(2, &[String::new(), String::new()]), Ok(vec!["", ""]));
    // A reader is given the name of each simulation that its type named.
    let mut pool = Pool::new(&scratch("named"));
    let mut first = simulations(&[
        ("t/0", fixture.clone(), simulation(&[op()], &[])),
        ("t/0", fixture.clone(), simulation(&[op()], &[])),
    ]);
    first.simulations[0].name = "code 3071".to_string();
    pool.stage(
        first,
        vec![Session::of(vec![point()]), Session::of(vec![point()])],
    );
    let stages = pool.stages();
    let read: Vec<Option<&str>> = stages
        .each(0, &[0, 1])
        .expect("placed")
        .iter()
        .map(|simulated| simulated.name)
        .collect();
    assert_eq!(read, [Some("code 3071"), None]);
}

/// A look's save stands beside the type's probes and reaches no type
/// (proposals/done/looks.md, step 9): a simulation of a net saved by a look,
/// whose plot holds its vector beside the fixture's, decodes for its type to
/// what the same simulation without the save decodes to of a plot without
/// it, each series named and of the same values, and no probe; and the
/// look's reader finds the save by its own binding, which a probe's lookup
/// doesn't.
#[test]
fn a_looks_save_reaches_its_reader_and_no_type() {
    let fixture = fixture();
    let without = Plot::real(
        "op",
        &[("v(in)", &[1.0]), ("v(out)", &[0.5]), ("i(VIN)", &[-1e-3])],
    );
    // ngspice places a node's vector among the others as it will, so the
    // save's comes first here.
    let with = Plot::real(
        "op",
        &[
            ("v(DUT/mid)", &[0.75]),
            ("v(in)", &[1.0]),
            ("v(out)", &[0.5]),
            ("i(VIN)", &[-1e-3]),
        ],
    );
    let mut saving = simulation(&[op()], &[]);
    saving.saves = vec!["DUT/mid".to_string()];
    let mut pool = Pool::new(&scratch("saved"));
    pool.stage(
        simulations(&[
            ("t/0", fixture.clone(), simulation(&[op()], &[])),
            ("t/0", fixture.clone(), saving),
        ]),
        vec![Session::of(vec![without]), Session::of(vec![with])],
    );
    let stages = pool.stages();
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("a lookup");
    let read = |position: u32| {
        let simulated = stages.simulated(0, position).expect("placed");
        let session = stages
            .session(simulated.member, false)
            .expect("its session");
        let found = decoded(&simulated, &session, &lookup).expect("decoded");
        let analysis = found.analyses[0].clone();
        let named: Vec<(String, Vec<f64>)> = analysis
            .voltages
            .iter()
            .chain(&analysis.currents)
            .map(|series| (series.name.clone(), pool.real(&analysis, &series.values)))
            .collect();
        (named, analysis.probes.len())
    };
    let (plain, plain_probes) = read(0);
    let (saved, saved_probes) = read(1);
    assert_eq!(saved, plain);
    assert_eq!((plain_probes, saved_probes), (0, 0));
    // The look's reader finds it by its own binding.
    let simulated = stages.simulated(0, 1).expect("placed");
    let labels = spec_decode::stages::Labels::of(&simulated).expect("its labels");
    assert_eq!(labels.inside("DUT/mid"), Ok("v(DUT/mid)"));
    assert_eq!(
        labels.probe("DUT/mid"),
        Err("the simulation binds no probe 'DUT/mid'".to_string())
    );
    let plain = stages.simulated(0, 0).expect("placed");
    let labels = spec_decode::stages::Labels::of(&plain).expect("its labels");
    assert_eq!(
        labels.inside("DUT/mid"),
        Err("the simulation binds no probe or save of a look's 'DUT/mid'".to_string())
    );
}

/// A simulation's reading of a voltage at a device's terminal or an
/// instance's port (proposals/done/names_and_terminals.md, step 5) decodes for
/// its type to a probe of the path's instances and the part's connection, whose terms
/// name each node's vector of the plot with its weight, the ground's of
/// none, in the binding's order; its labels give them by its path; and a
/// simulation whose bindings hold other readings than its plan's is refused.
#[test]
fn a_reading_decodes_to_its_nodes_vectors_and_their_weights() {
    let fixture = fixture();
    let plot = Plot::real(
        "op",
        &[
            ("v(in)", &[1.0]),
            ("v(out)", &[0.5]),
            ("v(DUT/M1.g.0)", &[0.75]),
            ("i(VIN)", &[-1e-3]),
        ],
    );
    let mut reading = simulation(&[op()], &[]);
    reading.readings = vec!["DUT/M1.g".to_string()];
    let mut pool = Pool::new(&scratch("reading"));
    pool.stage(
        simulations(&[("t/0", fixture.clone(), reading)]),
        vec![Session::of(vec![plot])],
    );
    let stages = pool.stages();
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("a lookup");
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    let found = decoded(&simulated, &session, &lookup).expect("decoded");
    let analysis = &found.analyses[0];
    assert_eq!(analysis.probes.len(), 1);
    let probe = &analysis.probes[0];
    assert_eq!(probe.inside, ["DUT"]);
    assert_eq!(probe.net, "M1.g");
    assert!(probe.values.as_option().is_none());
    let terms: Vec<(Option<Vec<f64>>, f64)> = probe
        .terms
        .iter()
        .map(|term| {
            (
                term.values
                    .as_option()
                    .map(|values| pool.real(analysis, values)),
                term.weight,
            )
        })
        .collect();
    assert_eq!(terms, vec![(Some(vec![0.75]), 0.5), (None, 0.5)]);
    let labels = spec_decode::stages::Labels::of(&simulated).expect("its labels");
    let read = labels.reading("DUT/M1.g").expect("its reading");
    assert_eq!(
        read.terms,
        vec![(Some("v(DUT/M1.g.0)".to_string()), 0.5), (None, 0.5)]
    );
    assert_eq!(read.mean, "mean of 2 fingers");
    assert_eq!(
        labels.reading("DUT/M2.g"),
        Err("the simulation reads no voltage at 'DUT/M2.g'".to_string())
    );
    // Bindings of another plan's readings are refused.
    let mut other = simulated.simulation.clone();
    other.readings.push("DUT/M2.g".to_string());
    let refused = spec_decode::stages::Labels::of(&spec_decode::stages::Simulated {
        simulation: &other,
        ..simulated
    })
    .unwrap_err();
    assert_eq!(refused, "a simulation of 2 readings, bound as 1");
}

/// A simulation of an operating point, a transient and an AC analysis,
/// whose transient aborted and whose AC analysis followed it: the plots'
/// reader refuses a cut-short plot in the failure's words unless its caller
/// asks for one as stored; the simulation's decoding is refused as of the
/// simulation, whatever plot it reaches first; and a walk of its analyses
/// says what became of each, and goes on past the abort and past a plot
/// that ngspice never wrote.
#[test]
fn a_cut_short_plot_is_refused_unless_asked_for_and_a_walk_goes_on() {
    use spec_decode::results::{Fate, Opened};
    use spec_decode::stages::{Outcome, failure, walk};
    use stages_testing::{Failing, file};

    let fixture = fixture();
    let mut pool = Pool::new(&scratch("cut_short"));
    let aborted = "doAnalyses: TRAN:  Timestep too small; time = 5e-10";
    let short = Plot::real("tran", &[("time", &[0.0, 5e-10]), ("v(out)", &[0.0, 0.1])]);
    pool.stage(
        simulations(&[(
            "t/0",
            fixture.clone(),
            simulation(&[op(), tran(), ac()], &[]),
        )]),
        vec![Session {
            plots: vec![Some(Ok(point())), Some(Ok(short)), None],
            failed: vec![
                Failing::aborted(1, aborted),
                Failing::after(2, &file(0, 1, "tran"), aborted),
            ],
            ..Default::default()
        }],
    );
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    // The operating point completed; the transient is cut short.
    assert!(session.cut_short("0_0_op.arrow").is_none());
    let failed = session.cut_short("0_1_tran.arrow").expect("cut short");
    assert_eq!(failed.fate, Fate::Aborted);
    assert!(matches!(
        session.plot("0_0_op.arrow"),
        Ok(Some(Opened::Plot(_)))
    ));
    assert_eq!(
        session.plot("0_1_tran.arrow").err(),
        Some(Unread::Failed(format!(
            "0_1_tran.arrow of s0_0 is cut short, as its analysis failed: {aborted}"
        )))
    );
    let Ok(Some(Opened::Plot(stored))) = session.plot_as_stored("0_1_tran.arrow") else {
        panic!("the transient as stored");
    };
    assert_eq!(stored.points(), 2);
    // The simulation is failed, in the abort's words, before any plot is
    // decoded.
    assert_eq!(failure(&simulated, &session), Some(failed));
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("a lookup");
    assert_eq!(
        decoded(&simulated, &session, &lookup).err(),
        Some(Unread::Failed(format!("session k0_0: {aborted}")))
    );
    // The walk: each analysis, what became of it, and its plot as stored.
    let walked = walk(&simulated, &session).expect("walked");
    let seen: Vec<(usize, &str, &str, Option<&Fate>, bool)> = walked
        .iter()
        .map(|found| {
            (
                found.index,
                found.role,
                found.file.as_str(),
                match found.outcome {
                    Outcome::Completed => None,
                    Outcome::Failed(failed) => Some(&failed.fate),
                },
                found.plot.is_some(),
            )
        })
        .collect();
    let after = Fate::After {
        abort: vec!["0_1_tran.arrow".to_string()],
    };
    assert_eq!(
        seen,
        [
            (0, "op", "0_0_op.arrow", None, true),
            (1, "tran", "0_1_tran.arrow", Some(&Fate::Aborted), true),
            (2, "ac", "0_2_ac.arrow", Some(&after), false),
        ]
    );
    assert_eq!(
        walked[2].outcome,
        Outcome::Failed(session.cut_short("0_2_ac.arrow").expect("followed it"))
    );
    // A session that records nothing as failed has none.
    let mut completed = Pool::new(&scratch("completed"));
    completed.stage(
        simulations(&[("t/0", fixture.clone(), simulation(&[op()], &[]))]),
        vec![Session::of(vec![point()])],
    );
    let stages = completed.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert!(session.failed().is_empty());
    assert_eq!(failure(&simulated, &session), None);
}

/// A merged session's later member, which followed an abort of an earlier
/// member's in the same reading of the circuit, and the capture of each,
/// are found failed through the stage's index, each simulation's own plots
/// by its outputs, as its session's result records them; a member before
/// the abort stands. A plot that is marked as cut short and that the
/// result doesn't record the plots' reader refuses, as of the data.
#[test]
fn a_later_members_and_a_captures_failed_after_are_found_through_the_index() {
    use spec_decode::results::{Fate, Opened};
    use spec_decode::stages::failure;
    use stages_testing::{Failing, file};

    let fixture = fixture();
    let mut pool = Pool::new(&scratch("failed_after"));
    let aborted = "Error: The operating point could not be simulated successfully.";
    let abort = file(1, 0, "op");
    let member = |failed: Vec<Failing>| Session {
        name: Some("merged".to_string()),
        plots: vec![Some(Ok(point()))],
        capture: Some(Plot::real("capture", &[("v(out)", &[0.5])])),
        failed,
        ..Default::default()
    };
    pool.stage(
        simulations(&[
            ("t/0", fixture.clone(), simulation(&[op()], &[])),
            ("t/1", fixture.clone(), simulation(&[op()], &[])),
            ("t/2", fixture.clone(), simulation(&[op()], &[])),
        ]),
        vec![
            member(Vec::new()),
            member(vec![
                Failing::aborted(0, aborted),
                Failing::capture_after(&abort, aborted),
            ]),
            member(vec![
                Failing::after(0, &abort, aborted),
                Failing::capture_after(&abort, aborted),
            ]),
        ],
    );
    let stages = pool.stages();
    let after = Fate::After {
        abort: vec![abort.clone()],
    };
    let mut seen = Vec::new();
    for position in 0..3 {
        let simulated = stages.simulated(0, position).expect("placed");
        let session = stages
            .session(simulated.member, false)
            .expect("its session");
        let outputs = simulated.located.outputs.as_option().expect("outputs");
        seen.push((
            failure(&simulated, &session).map(|failed| failed.fate.clone()),
            session
                .cut_short(&outputs.capture)
                .map(|failed| failed.fate.clone()),
        ));
        if position == 2 {
            // The later member's plot as stored, marked, and refused
            // otherwise in the abort's words.
            let file = &outputs.analyses[0];
            let Ok(Some(Opened::Plot(stored))) = session.plot_as_stored(file) else {
                panic!("its plot as stored");
            };
            assert_eq!(stored.failed(), Some("failed after"));
            assert!(matches!(
                session.plot(file),
                Err(Unread::Failed(why)) if why.ends_with(&format!(
                    "it followed an analysis that aborted in the same reading of the \
                     circuit, {abort}: {aborted}"
                ))
            ));
        }
    }
    assert_eq!(
        seen,
        [
            (None, None),
            (Some(Fate::Aborted), Some(after.clone())),
            (Some(after.clone()), Some(after)),
        ]
    );
    // A marked plot that its result doesn't record: refused of the data.
    let mut marked = Pool::new(&scratch("marked_unrecorded"));
    marked.stage(
        simulations(&[("t/0", fixture.clone(), simulation(&[op()], &[]))]),
        vec![Session::of(vec![point()])],
    );
    let directory = marked.directory(stages_testing::ORDINARY, 0).join("s0_0");
    point().write_marked(&directory.join(file(0, 0, "op")), Some("aborted"));
    let stages = marked.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let session = stages
        .session(simulated.member, false)
        .expect("its session");
    assert!(matches!(
        session.plot(&file(0, 0, "op")),
        Err(Unread::Data(why)) if why.contains("marked as of an analysis that failed")
    ));
}
