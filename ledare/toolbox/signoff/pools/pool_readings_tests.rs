// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! pool_readings.rs's tests, of the current mirror fed in its testbench, its
//! hooks given by hand (pools_testing.rs's `Fixed`), at the first condition
//! of its use on gf180mcuD: a pool's last plans and results written by hand,
//! a DC state's state and an activity's transient, of its metered
//! devices, with their channels; and each check's readings of them, whole,
//! as the Python wrote them, its refusals and its failures by their words,
//! of the library and of the program's command line on files.

use std::collections::BTreeMap;
use std::path::Path;

use buffa::{Message, MessageField};
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use declarations_rust_proto::ledare::procedural::{Declarations, Instance, Part, part};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use readings_rust_proto::ledare::PoolReadings;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Held, HeldDevice, Reading, reading::Measured,
};
use result_rust_proto::ledare::sim::Record as SessionRecord;
use signoff_measure::hooks::use_of;
use signoff_readings::{Class, Raised};
use stages_testing::{Plot, Session};

use signoff_measure::identity::PoolIdentity;
use signoff_measure::identity::pool_identity::Kind;
use signoff_prepared::{Fault, Simulations, Start};

use super::{
    CHANNEL_FAILURES, ChannelPool, Child, FAILURES, PlacedChildren, Pool, READERS, Reads, Record,
    Sequence, Target, Written, child_fields_bytes, children_arguments, children_bytes, children_of,
    declared_part, once, readings_paths, reads_of, recorded, run, run_with, write_readings,
    written,
};
use crate::channels_plan::Channels;
use crate::em_plan::{Electromigration, catalog, conditions, workflow};
use crate::layout_pool::{Entry, Given, Measure, Measuring, Paths, Pooled};
use crate::pools_testing::{Fixed, Scratch, gf180_without, given, runfile_path};
use crate::spool::{self, Spool};
use crate::testing::mirror;

/// Replaces readings_test.py's reading of pool_readings.py's `READERS`:
/// each check by its key, with what it reads; a key of no check refused.
#[test]
fn what_each_check_reads() {
    let reads = |currents, voltages, periods, channels, dut, steering, children| Reads {
        currents,
        voltages,
        periods,
        channels,
        dut,
        steering,
        children,
    };
    assert_eq!(
        READERS,
        [
            (
                "diode_bias",
                reads(false, true, true, false, true, false, false)
            ),
            (
                "electromigration",
                reads(true, false, true, false, false, true, true)
            ),
            (
                "high_voltage_wells",
                reads(false, true, true, false, true, false, true)
            ),
            (
                "hot_carriers",
                reads(true, true, false, true, true, false, true)
            ),
            (
                "narrow_poly",
                reads(true, false, false, false, false, false, true)
            ),
            (
                "poly_currents",
                reads(true, false, false, false, false, false, true)
            ),
            (
                "preferred_resistor_currents",
                reads(true, false, true, false, true, false, true)
            ),
            (
                "resistor_currents",
                reads(true, false, true, false, true, false, true)
            ),
            (
                "voltages",
                reads(false, true, true, false, true, false, true)
            ),
        ]
    );
    assert_eq!(
        reads_of("tap_distance"),
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "tap_distance is no check that reads the pool (its checks: diode_bias, \
             electromigration, high_voltage_wells, hot_carriers, narrow_poly, poly_currents, \
             preferred_resistor_currents, resistor_currents, voltages)"
        )))
    );
}

/// Replaces readings_test.py's `FieldsTest`, of what a spec declares: its
/// states and activities, the steered inputs and why none is steered only
/// where the check reads them, the electromigration check.
#[test]
fn what_the_spec_declares_steered_where_read() {
    let mut hooks = Fixed::of(&["high", "rest"], &["cycling"]);
    hooks.declared.states[0].steered = Some("a".to_string());
    hooks.declared.activities[0].steered = vec!["a".to_string(), "b".to_string()];
    let state =
        |name: &str, steered: Option<&str>| readings_rust_proto::ledare::pool_readings::State {
            name: name.to_string(),
            steered: steered.map(str::to_string),
            ..Default::default()
        };
    let activity = |steered: &[&str]| readings_rust_proto::ledare::pool_readings::Activity {
        name: "cycling".to_string(),
        steered: steered.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let steered = declared_part(&hooks.declared, true);
    assert_eq!(
        steered,
        readings_rust_proto::ledare::pool_readings::Declared {
            states: vec![state("high", Some("a")), state("rest", None)],
            activities: vec![activity(&["a", "b"])],
            no_steering: Some("no pair".to_string()),
            ..Default::default()
        }
    );
    assert_eq!(
        declared_part(&hooks.declared, false),
        readings_rust_proto::ledare::pool_readings::Declared {
            states: vec![state("high", None), state("rest", None)],
            activities: vec![activity(&[])],
            ..Default::default()
        }
    );
    let idle = Fixed::of(&[], &[]);
    assert_eq!(
        declared_part(&idle.declared, false),
        readings_rust_proto::ledare::pool_readings::Declared {
            no_operating_point: Some("it has none".to_string()),
            no_activity: Some("it idles".to_string()),
            ..Default::default()
        }
    );
}

/// The instance `name` of the child of the field `child`, as a schematic's
/// declarations name it.
fn placed(name: &str, child: &str) -> Part {
    Part {
        name: name.to_string(),
        part: Some(part::Part::Instance(Box::new(Instance {
            child: child.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A child of the field `field`, of `target`, made by a generator of the
/// identity whose file's bytes are `generator`, of `parameters`.
fn child(field: &str, target: &str, generator: &[u8], parameters: &[u8]) -> Child {
    Child {
        field: field.to_string(),
        target: target.to_string(),
        generator: generator.to_vec(),
        parameters: parameters.to_vec(),
    }
}

/// Of each instance, by its name, its child's target.
fn targets(given: &[(&str, &str)]) -> BTreeMap<String, String> {
    given
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Of each instance, by its name, its child's target and declared field.
fn placed_children(given: &[(&str, &str, &str)]) -> PlacedChildren {
    PlacedChildren {
        targets: given
            .iter()
            .map(|(instance, target, _)| (instance.to_string(), target.to_string()))
            .collect(),
        fields: given
            .iter()
            .map(|(instance, _, field)| (instance.to_string(), field.to_string()))
            .collect(),
    }
}

/// Replaces readings_test.py's `FieldsTest` of the children, and
/// pool_readings.py's `children_of`: each instance of the block's own module
/// maps to the exact target and declared field of the `--child` entry whose
/// field matches `instance.child`, so two fields sharing one generator and
/// parameters map to their own distinct targets and fields regardless of
/// `--child` order. A device, and an instance of a field not given, none;
/// no declarations, none.
#[test]
fn the_children_by_the_fields_that_their_instances_fill() {
    let declarations = Declarations {
        parts: vec![
            placed("XB", "buffer"),
            Part {
                name: "M1".to_string(),
                part: Some(part::Part::Device(Box::default())),
                ..Default::default()
            },
            placed("XA", "amplifier"),
            placed("XC", "other"),
            placed("XD", "buffer"),
            placed("XE", "quiet"),
            placed("XF", "wide"),
        ],
        ..Default::default()
    };
    let amplifier = child("amplifier", "//t:amplifier", b"amp", &[0x08, 0x01]);
    let quiet = child("quiet", "//t:amplifier_quiet", b"amp", &[0x08, 0x01]);
    let wide = child("wide", "//t:amplifier_wide", b"amp", &[0x08, 0x02]);
    let buffer = child("buffer", "//t:buffer", b"buf", &[]);
    let expected = placed_children(&[
        ("XA", "//t:amplifier", "amplifier"),
        ("XB", "//t:buffer", "buffer"),
        ("XD", "//t:buffer", "buffer"),
        ("XE", "//t:amplifier_quiet", "quiet"),
        ("XF", "//t:amplifier_wide", "wide"),
    ]);
    let children = [
        amplifier.clone(),
        buffer.clone(),
        quiet.clone(),
        wide.clone(),
    ];
    assert_eq!(children_of(Some(&declarations), &children), expected);
    // Swapping `--child` order leaves every instance on its own field's target.
    let swapped = [quiet, buffer, amplifier, wide];
    assert_eq!(children_of(Some(&declarations), &swapped), expected);
    assert_eq!(children_of(None, &children), PlacedChildren::default());
}

/// A check's readings' children (field 9) and child_fields (field 13), each
/// entry its instance then its value, in upb's order; none of no child.
#[test]
fn the_children_in_upbs_order() {
    let mut expected = Vec::new();
    for (instance, target) in [("X10", "//t:ten"), ("X1", "//t:one")] {
        let mut entry = vec![0x0a, instance.len() as u8];
        entry.extend(instance.as_bytes());
        entry.extend([0x12, target.len() as u8]);
        entry.extend(target.as_bytes());
        expected.extend([0x4a, entry.len() as u8]);
        expected.extend(entry);
    }
    assert_eq!(
        children_bytes(&targets(&[("X1", "//t:one"), ("X10", "//t:ten")])),
        expected
    );
    assert_eq!(children_bytes(&BTreeMap::new()), b"");

    let mut expected_fields = Vec::new();
    for (instance, field) in [("X10", "ten"), ("X1", "one")] {
        let mut entry = vec![0x0a, instance.len() as u8];
        entry.extend(instance.as_bytes());
        entry.extend([0x12, field.len() as u8]);
        entry.extend(field.as_bytes());
        expected_fields.extend([0x6a, entry.len() as u8]);
        expected_fields.extend(entry);
    }
    assert_eq!(
        child_fields_bytes(&targets(&[("X1", "one"), ("X10", "ten")])),
        expected_fields
    );
    assert_eq!(child_fields_bytes(&BTreeMap::new()), b"");
}

/// `--child`, as ledare.bzl's `_child_arguments` writes it, each its
/// field, its target, its generator's identity's path and its parameters'
/// path; refused, in the usage's words, one of a part missing or empty.
#[test]
fn a_childs_argument() {
    let argv = |given: &[&str]| -> Vec<String> { given.iter().map(|a| a.to_string()).collect() };
    assert_eq!(
        children_arguments(&argv(&[
            "amp|//t:amp|p/amp_generator_identity.binpb|p/amp.binpb"
        ])),
        Ok(vec![(
            "amp".to_string(),
            "//t:amp".to_string(),
            "p/amp_generator_identity.binpb".into(),
            "p/amp.binpb".into()
        )])
    );
    for given in [
        "amp=//t:amp",
        "amp|//t:amp|p/amp_generator_identity.binpb",
        "amp||p/amp_generator_identity.binpb|p",
        "a|b|c|d|e",
    ] {
        assert_eq!(
            children_arguments(&argv(&[given])),
            Err(format!(
                "argument --child: {given:?} isn't <field>|<target>|<identity>|<path>"
            ))
        );
    }
}

/// Replaces pool_readings.py's `_paths`' refusals: each check's file given
/// once, of a check that reads the pool.
#[test]
fn each_checks_file_once() {
    let given = |arguments: &[&str]| {
        readings_paths(&arguments.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(
        given(&["voltages=/v", "electromigration=/e"]),
        Ok(vec![
            ("voltages".to_string(), "/v".into()),
            ("electromigration".to_string(), "/e".into())
        ])
    );
    let refused = |words: &str| Err(Fault::Raised(Raised::new(Class::ValueError, words)));
    assert_eq!(
        given(&["voltages=/v", "voltages=/w"]),
        refused("--readings=voltages=/w: give each check's file once")
    );
    assert_eq!(
        given(&["voltages"]),
        refused("--readings=voltages: give each check's file once")
    );
    assert_eq!(
        given(&["drc=/d"]),
        refused(
            "drc is no check that reads the pool (its checks: diode_bias, electromigration, \
             high_voltage_wells, hot_carriers, narrow_poly, poly_currents, \
             preferred_resistor_currents, resistor_currents, voltages)"
        )
    );
}

thread_local! {
    /// How often `Counted`s were compared.
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A state's name that counts how often it is compared (simulation_test.py's
/// `_Counted`).
struct Counted(String);

impl PartialEq for Counted {
    fn eq(&self, other: &Counted) -> bool {
        COMPARED.with(|compared| compared.set(compared.get() + 1));
        self.0 == other.0
    }
}

impl Eq for Counted {}

impl std::hash::Hash for Counted {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl std::fmt::Display for Counted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Replaces simulation_test.py's `OnceTest.test_twice_is_counted_once`: every
/// pair of a state and a condition given twice, as accepted supplies that
/// `describe` gives alike make it, is named once, sorted, in the check's
/// error; and the pairs are compared about once each, not once for each
/// other pair, which 400 of them would make 160,000 times.
#[test]
fn twice_at_one_condition_is_counted_once() {
    let ats: Vec<(Counted, String)> = (0..200)
        .chain(0..200)
        .map(|k| {
            (
                Counted(format!("s{k:03}")),
                "tt, 125 °C, vdd 3.3 V".to_string(),
            )
        })
        .collect();
    COMPARED.with(|compared| compared.set(0));
    let Err(Fault::Reported(words)) = once(&ats) else {
        panic!("twice");
    };
    let compared = COMPARED.with(std::cell::Cell::get);
    assert!(compared < 10 * ats.len(), "compared {compared} times");
    assert!(words.starts_with(
        "the DC states or the activities are simulated twice at one condition: s000 at tt, \
         125 °C, vdd 3.3 V, s001 at tt, "
    ));
    assert!(words.ends_with("s199 at tt, 125 °C, vdd 3.3 V"));
    assert_eq!(once(&ats[..200]), Ok(()));
}

/// Replaces simulation_test.py's
/// `SimulationTest.test_one_entry_a_state_and_condition`, of the readings'
/// writer: a pool whose last plan holds a DC state twice at one condition,
/// each entry complete and its result written, would keep one state's
/// currents there in one entry, so every check's readings are its error, in
/// its words, and nothing of the pool; the hot carrier check reads no
/// channels.
#[test]
fn a_dc_state_twice_at_one_condition_is_every_checks_error() {
    let given = given(Some(1));
    let hooks = Fixed::of(&["rest"], &[]);
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let scratch = Scratch::new("dc_twice");
    let directory = scratch.0.join("results");
    let found = written(
        &given,
        Some(&hooks as &dyn signoff_measure::hooks::HooksSource),
        &tech,
        &checks,
        |catalog| {
            let entries = catalog.logical;
            assert_eq!(entries.len(), 1, "one DC state at one condition");
            let mut twice = entries.clone();
            twice.extend(entries.iter().map(|entry| Entry {
                id: format!("{}_again", entry.id),
                ..entry.clone()
            }));
            let twice = Pooled::apart(twice);
            Ok(pool_of(&twice, "pool", &directory, &hooks).read_as("pool", twice))
        },
        |_| None,
        &PlacedChildren::default(),
    )
    .expect("the readings");
    let error = |reads: &Reads| PoolReadings {
        read: true,
        error: "the DC states or the activities are simulated twice at one condition: rest at \
                tt, 125 °C, vdd 3.3 V"
            .to_string(),
        ..base_of(&given, &hooks, reads.steering, reads.dut)
    };
    assert_eq!(found.len(), READERS.len());
    for ((check, reads), file) in READERS.iter().zip(&found) {
        let bytes = unkinded(check, file.encode());
        if *check == "hot_carriers" {
            assert_eq!(
                HotCarriersReadings::decode_from_slice(&bytes).expect("the hot carriers'"),
                HotCarriersReadings {
                    pool: MessageField::some(error(reads)),
                    ..Default::default()
                }
            );
        } else {
            assert_eq!(
                PoolReadings::decode_from_slice(&bytes).expect("the readings"),
                error(reads),
                "{check}'s readings"
            );
        }
    }
}

/// Replaces readings_test.py's `_recorded` cases and channel_readings.py's
/// `recorded`: a check's error, a failure of a class of the readings',
/// exactly, and anything else the action's.
#[test]
fn what_the_readings_record() {
    let raised = |class, words: &str| Fault::Raised(Raised::new(class, words));
    assert_eq!(
        recorded(Fault::Reported("over".to_string()), &FAILURES, true),
        Ok(Record::Error("over".to_string()))
    );
    assert_eq!(
        recorded(
            Fault::Reported("over".to_string()),
            &CHANNEL_FAILURES,
            false
        ),
        Err(Fault::Reported("over".to_string()))
    );
    for class in FAILURES {
        assert_eq!(
            recorded(raised(class, "why"), &FAILURES, true),
            Ok(Record::Failure(class.name().to_string(), "why".to_string()))
        );
    }
    for class in [Class::RawFileError, Class::ChannelsError] {
        assert_eq!(
            recorded(raised(class, "why"), &FAILURES, true),
            Err(raised(class, "why"))
        );
        assert_eq!(
            recorded(raised(class, "why"), &CHANNEL_FAILURES, false),
            Ok(Record::Failure(class.name().to_string(), "why".to_string()))
        );
    }
    for fault in [
        raised(Class::TypeError, "why"),
        raised(Class::PdkError, "why"),
        Fault::Readback("read".to_string()),
        Fault::Io("gone".to_string()),
    ] {
        assert_eq!(recorded(fault.clone(), &FAILURES, true), Err(fault));
    }
}

/// The transient of the mirror's metered testbench, of its terminals'
/// currents, circuit net voltages (`v(iin)`, `v(iout)`, with `vss` on ground
/// at 0 V), and its devices' channels, at 0, 10, 15 and 20 ns, whose last
/// 10 ns are its activity's period; each value distinct; each vector by
/// Ledare's label of what its simulation binds, as its solve program writes
/// it.
fn transient() -> Plot {
    let times = [0.0, 1e-8, 1.5e-8, 2e-8];
    let mut vectors: Vec<(String, Vec<f64>)> = vec![
        ("time".to_string(), times.to_vec()),
        (
            "v(iin)".to_string(),
            (0..4).map(|i| 1e-2 * (10 + i) as f64).collect(),
        ),
        (
            "v(iout)".to_string(),
            (0..4).map(|i| -1e-2 * (20 + i) as f64).collect(),
        ),
    ];
    for k in 0..2 {
        for (t, terminal) in ["b", "d", "g", "s"].iter().enumerate() {
            let at = |scale: f64| -> Vec<f64> {
                (0..4)
                    .map(|i| scale * (100 * k + 10 * t + i) as f64)
                    .collect()
            };
            vectors.push((format!("i(VMETERED{k}_{terminal})"), at(1e-6)));
        }
        vectors.push((
            format!("METERED{k}[channel_current]"),
            (0..4)
                .map(|i| -(k as f64 + 1.0) * (i as f64) * 1e-6)
                .collect(),
        ));
    }
    labelled("tran", &vectors)
}

/// A real plot of `role` of `vectors`, each its label and its values.
fn labelled(role: &str, vectors: &[(String, Vec<f64>)]) -> Plot {
    let named: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    Plot::real(role, &named)
}

/// A DC state's state of the mirror, its values exact: -0.0, the least
/// subnormal, 0.1 + 0.2.
fn state() -> DcTerminalsState {
    let values = |base: f64| -> BTreeMap<String, f64> {
        [("b", -0.0), ("d", base), ("g", 5e-324), ("s", 0.1 + 0.2)]
            .into_iter()
            .map(|(t, v)| (t.to_string(), v))
            .collect()
    };
    DcTerminalsState {
        phase: 2,
        currents: [("M1", 1e-5), ("M2", 2e-5)]
            .into_iter()
            .map(|(d, v)| {
                (
                    d.to_string(),
                    TerminalCurrents {
                        amperes: values(v),
                        ..Default::default()
                    },
                )
            })
            .collect(),
        voltages: [("M1", 0.7), ("M2", 1.65)]
            .into_iter()
            .map(|(d, v)| {
                (
                    d.to_string(),
                    TerminalVolts {
                        volts: values(v),
                        ..Default::default()
                    },
                )
            })
            .collect(),
        ..Default::default()
    }
}

/// A pool's last plan, as its planner wrote it, and its stages, as a PDK's
/// two programs wrote them, in their directory.
struct Built {
    planned: Preparation,
    stages: stages_testing::Pool,
}

impl Built {
    /// The pool of the plan and the stages, of `identity` and `catalog`, as
    /// its readings read it.
    fn read_as(&self, identity: &str, catalog: Pooled) -> Pool {
        Pool {
            stages: self.stages.stages(),
            planned: self.planned.clone(),
            identity: identity.to_string(),
            catalog,
        }
    }

    /// Writes its plan at `path`, and gives the program's arguments of its
    /// files, each flag `<flag>-manifest`, `<flag>-compiled`,
    /// `<flag>-simulations` and `<flag>-results`.
    fn arguments(&self, path: &Path, flag: &str) -> Vec<String> {
        std::fs::write(path, self.planned.encode_to_vec()).expect("the plan");
        let (compiled, simulations, results) = self.stages.files();
        let mut found = vec![format!("--{flag}-manifest={}", path.display())];
        found.extend(
            compiled
                .iter()
                .map(|file| format!("--{flag}-compiled={}", file.display())),
        );
        found.extend(
            simulations
                .iter()
                .map(|file| format!("--{flag}-simulations={}", file.display())),
        );
        found.extend(
            results
                .iter()
                .map(|(set, directory)| format!("--{flag}-results={set}={}", directory.display())),
        );
        found
    }
}

/// A pool's last plan of `catalog`'s stored entries, `identity`'s, each
/// complete, each simulated once in its pool's one stage, as the mirror's
/// pools of `hooks` plan it (`Measuring::prepare`), each in a session of
/// its own, `s<k>`, whose results this writes in `directory`: a DC state's
/// operating point, its state the mirror's (`state`), an activity's or its
/// channels' transient (`transient`); and its stages.
fn pool_of(catalog: &Pooled, identity: &str, directory: &Path, hooks: &Fixed) -> Built {
    pool_with(catalog, identity, directory, hooks, &transient, &|_| {})
}

/// `pool_of`, of an activity's or its channels' transient `transient`,
/// its sessions as `edit` changes them.
fn pool_with(
    catalog: &Pooled,
    identity: &str,
    directory: &Path,
    hooks: &Fixed,
    transient: &dyn Fn() -> Plot,
    edit: &dyn Fn(&mut [Session]),
) -> Built {
    let dut = mirror();
    let em = Electromigration {
        hooks: Some(Box::new(hooks.clone())),
        dut: &dut,
    };
    let channels = Channels {
        hooks: Some(Box::new(hooks.clone())),
        dut: &dut,
    };
    let mut file = Simulations::new(&[]);
    let mut sessions = Vec::new();
    let mut invocations = Vec::new();
    for (k, id) in catalog.ids().into_iter().enumerate() {
        let entry = catalog.own(k);
        let (measuring, plot, state): (&dyn Measuring, Plot, _) = match &entry.measure {
            Measure::Terminals(_) => (
                &em,
                labelled("op", &[("v(iin)".to_string(), vec![1.0])]),
                MessageField::some(workflow(&state())),
            ),
            Measure::Period(_) => (&em, transient(), MessageField::none()),
            Measure::Channels(_) => (&channels, transient(), MessageField::none()),
        };
        let simulations = match measuring.prepare(entry).expect("the entry's simulations") {
            Start::Once(simulations) | Start::Step { simulations, .. } => simulations,
        };
        let [simulation] = simulations.as_slice() else {
            panic!("one simulation of {id}")
        };
        let at = file.add(&id, 0, simulation);
        let name = format!("s{k}");
        sessions.push(Session {
            key: Some(name.clone()),
            name: Some(name),
            ..Session::of(vec![plot])
        });
        invocations.push(PreparedInvocation {
            id,
            state,
            complete: true,
            stages: 1,
            history: vec![Simulated {
                stage: 0,
                simulations: vec![at],
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    edit(&mut sessions);
    let mut stages = stages_testing::Pool::new(directory);
    stages.stage(file.file(), sessions);
    Built {
        planned: Preparation {
            identity: identity.to_string(),
            invocations,
            ..Default::default()
        },
        stages,
    }
}

/// `session` reading back the whole netlist and its seed, whose whole
/// netlist's record its solve program couldn't read, in `words`.
fn unread(session: &mut Session, words: &str) {
    session.whole = Some(SessionRecord {
        unread: words.to_string(),
        ..Default::default()
    });
    session.seeded = Some(SessionRecord::default());
}

/// The results directory of `directory`'s pool's one stage, of the models
/// that deal no mismatch.
fn ordinary(directory: &Path) -> std::path::PathBuf {
    directory.join("ordinary_results_0")
}

/// Each of `CHECKS`' readings of the mirror's pools, of `hooks`, written
/// by `written`, each its file's bytes, of a pool of channels where
/// `channels` and its identity `channel_identity`, its instances XA and XB
/// placing the children `//t:a` and `//t:b`.
fn readings_of(
    given: &Given,
    hooks: Option<&Fixed>,
    scratch: &Scratch,
    channels: bool,
    channel_identity: &str,
) -> Result<Vec<Vec<u8>>, Fault> {
    let children = placed_children(&[("XB", "//t:b", "b"), ("XA", "//t:a", "a")]);
    readings_with(given, hooks, scratch, channels, channel_identity, &children)
}

/// `readings_of`, of the children `children`.
fn readings_with(
    given: &Given,
    hooks: Option<&Fixed>,
    scratch: &Scratch,
    channels: bool,
    channel_identity: &str,
    children: &PlacedChildren,
) -> Result<Vec<Vec<u8>>, Fault> {
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let directory = scratch.0.join("results");
    let channel_directory = scratch.0.join("channel_results");
    let planning = hooks.cloned().unwrap_or_else(|| Fixed::of(&[], &[]));
    let found = written(
        given,
        hooks.map(|h| h as &dyn signoff_measure::hooks::HooksSource),
        &tech,
        &checks,
        |catalog| Ok(pool_of(&catalog, "pool", &directory, &planning).read_as("pool", catalog)),
        |catalog| -> ChannelPool<'_> {
            if !channels {
                return None;
            }
            let built = pool_of(&catalog, channel_identity, &channel_directory, &planning);
            Some(Box::new(move || Ok(built.read_as("channels", catalog))))
        },
        children,
    )?;
    Ok(unkinded_all(&found))
}

/// What every check's readings have of the mirror's spec, `hooks`', but the
/// pool's part: the spec, what it declares, its use, and, of the checks
/// that read them, the block under test.
fn base_of(given: &Given, hooks: &Fixed, steering: bool, dut: bool) -> PoolReadings {
    PoolReadings {
        spec: true,
        declared: MessageField::some(declared_part(&hooks.declared, steering)),
        r#use: MessageField::some(
            use_of(hooks, &given.block, &given.pdk)
                .expect("the use")
                .expect("a use"),
        ),
        dut: if dut {
            MessageField::some(given.circuit.clone())
        } else {
            MessageField::none()
        },
        ..Default::default()
    }
}

/// A held reading of the mirror's DC state, of the state's `values`, at
/// `condition`.
fn held(condition: &str, base: [f64; 2]) -> Reading {
    Reading {
        state: "rest".to_string(),
        condition: condition.to_string(),
        measured: Some(Measured::Held(Box::new(Held {
            devices: ["M1", "M2"]
                .into_iter()
                .zip(base)
                .map(|(device, base)| HeldDevice {
                    name: device.to_string(),
                    terminals: ["b", "d", "g", "s"].map(str::to_string).to_vec(),
                    values: vec![-0.0, base, 5e-324, 0.1 + 0.2],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The period's reading of the activity: the transient's last 10 ns, from
/// its sample at 10 ns, of each terminal's values at 10, 15 and 20 ns
/// (`transient`'s, of `scale`), each device's terminals in their names'
/// order, or of its channels.
fn cycled(condition: &str, terminals: impl Fn(usize) -> Vec<(String, Vec<f64>)>) -> Reading {
    Reading {
        state: "cycling".to_string(),
        condition: condition.to_string(),
        measured: Some(Measured::Cycled(Box::new(Cycled {
            times: vec![1e-8, 1.5e-8, 2e-8],
            devices: ["M1", "M2"]
                .into_iter()
                .enumerate()
                .map(|(k, device)| CycledDevice {
                    name: device.to_string(),
                    terminals: terminals(k)
                        .into_iter()
                        .map(|(name, values)| CycledTerminal {
                            name,
                            values,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Of `transient`'s, the metered device `k`'s terminals' values of `scale`.
fn metered(k: usize, scale: f64) -> Vec<(String, Vec<f64>)> {
    ["b", "d", "g", "s"]
        .iter()
        .enumerate()
        .map(|(t, terminal)| {
            (
                terminal.to_string(),
                (1..4)
                    .map(|i| scale * (100 * k + 10 * t + i) as f64)
                    .collect(),
            )
        })
        .collect()
}

/// Of `transient`'s, the metered device `k`'s terminal voltages: M1 has d/g on
/// `iin` and s/b on ground (0 V); M2 has d on `iout`, g on `iin`, s/b on ground.
fn metered_volts(k: usize) -> Vec<(String, Vec<f64>)> {
    let iin: Vec<f64> = (1..4).map(|i| 1e-2 * (10 + i) as f64).collect();
    let iout: Vec<f64> = (1..4).map(|i| -1e-2 * (20 + i) as f64).collect();
    let gnd = vec![0.0; 3];
    if k == 0 {
        vec![
            ("b".to_string(), gnd.clone()),
            ("d".to_string(), iin.clone()),
            ("g".to_string(), iin),
            ("s".to_string(), gnd),
        ]
    } else {
        vec![
            ("b".to_string(), gnd.clone()),
            ("d".to_string(), iout),
            ("g".to_string(), iin),
            ("s".to_string(), gnd),
        ]
    }
}

/// Replaces readings_test.py's `RoundTripTest.test_every_double_exactly`
/// and `LazyTest.test_the_whole_pool_read_once`, and channel_readings_test.py's
/// `EncodingTest.test_channels_and_the_states_alone`: the pool read once
/// for every check, each check's readings whole, as the Python wrote them,
/// every double exactly, the DC states' currents of the checks that read no
/// period alone, the hot carrier check's channels, each MOSFET's current
/// signed by its V_DS, and its terminals' voltages.
#[test]
fn every_checks_readings_whole() {
    let given = given(Some(1));
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let scratch = Scratch::new("whole");
    let found =
        readings_of(&given, Some(&hooks), &scratch, true, "channels").expect("the readings");
    let condition = "tt, 125 °C, vdd 3.3 V";
    let currents = || {
        vec![
            held(condition, [1e-5, 2e-5]),
            cycled(condition, |k| metered(k, 1e-6)),
        ]
    };
    let voltages = || {
        vec![
            held(condition, [0.7, 1.65]),
            cycled(condition, metered_volts),
        ]
    };
    let pool = |base: PoolReadings, currents: Vec<Reading>, voltages: Vec<Reading>| PoolReadings {
        read: true,
        currents,
        voltages,
        ..base
    };
    let with_children = |mut found: PoolReadings| -> PoolReadings {
        found.children = [("XA", "//t:a"), ("XB", "//t:b")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        found.child_fields = [("XA", "a"), ("XB", "b")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        found
    };
    let electromigration = with_children(pool(
        base_of(&given, &hooks, true, false),
        currents(),
        vec![],
    ));
    let of_diode_bias = pool(base_of(&given, &hooks, false, true), vec![], voltages());
    let of_voltages = with_children(of_diode_bias.clone());
    let of_currents = with_children(pool(
        base_of(&given, &hooks, false, true),
        currents(),
        vec![],
    ));
    let of_poly = with_children(pool(
        base_of(&given, &hooks, false, false),
        vec![held(condition, [1e-5, 2e-5])],
        vec![],
    ));
    // Each MOSFET's channel: its static drain current, a magnitude, signed
    // by its V_DS (positive for M1 on v(iin) > 0, negative for M2 on
    // v(iout) < 0, both sources on ground); its drain's and its source's
    // voltages.
    let channel = |k: usize| -> Vec<(String, Vec<f64>)> {
        let volts = metered_volts(k);
        let sign = if k == 0 { 1.0 } else { -1.0 };
        vec![
            (
                "id".to_string(),
                (1..4)
                    .map(|i| sign * (k as f64 + 1.0) * i as f64 * 1e-6)
                    .collect(),
            ),
            ("d".to_string(), volts[1].1.clone()),
            ("s".to_string(), volts[3].1.clone()),
        ]
    };
    let hot_carriers = HotCarriersReadings {
        pool: MessageField::some(with_children(pool(
            base_of(&given, &hooks, false, true),
            vec![held(condition, [1e-5, 2e-5])],
            vec![held(condition, [0.7, 1.65])],
        ))),
        channels: vec![cycled(condition, channel)],
        ..Default::default()
    };
    // Each period names its plot's rows: the activity's stored entry's
    // session, s1, its plot, the time column, the row after the start, at
    // 15 ns, and each terminal's column and its first point, at 10 ns.
    let raw = PoolReadings::decode_from_slice(&found[1]).expect("the readings");
    let Some(Measured::Stored(stored)) = &raw.currents[1].measured else {
        panic!("a period that names its plot's rows: {:?}", raw.currents[1]);
    };
    assert_eq!(
        (
            stored.results,
            stored.session.as_str(),
            stored.plot.as_str(),
            stored.time,
            stored.row,
            stored.start
        ),
        (0, "s1", "1_0_tran.arrow", 0, 2, 1e-8)
    );
    let m2 = &stored.devices[1];
    assert_eq!(m2.name, "M2");
    let d = &m2.terminals[1];
    assert_eq!(
        (d.name.as_str(), d.column, d.signed.is_set(), d.zero),
        ("d", 9, false, false)
    );
    assert_eq!(d.first, 1e-6 * 111.0);
    let carried = HotCarriersReadings::decode_from_slice(&found[3]).expect("the hot carriers'");
    let Some(Measured::Stored(stored)) = &carried.channels[0].measured else {
        panic!("a period of channels that names its plot's rows");
    };
    let id = &stored.devices[1].terminals[0];
    let signed = id
        .signed
        .as_option()
        .expect("a channel's current is signed");
    assert_eq!(
        (
            id.name.as_str(),
            id.column,
            signed.drain,
            signed.drain_zero,
            signed.source_zero
        ),
        ("id", 12, 2, false, true)
    );
    assert_eq!(id.first, -2e-6);
    assert!(stored.devices[1].terminals[2].zero);
    let results = scratch.0.join("results");
    let channel_results = scratch.0.join("channel_results");
    // And the plot's shape, as the readings action read it: its file's
    // length, its points, its columns and its footer's SHA-256.
    let path = ordinary(&results).join("s1").join("1_0_tran.arrow");
    // SAFETY: the test's own file, which nothing writes while it reads it.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("the plot");
    let shape = (raw.currents[1].measured.as_ref())
        .and_then(|measured| match measured {
            Measured::Stored(stored) => stored.shape.as_option(),
            _ => None,
        })
        .expect("the plot's shape");
    assert_eq!(*shape, signoff_readings::shape_of(&plot));
    assert_eq!(
        (
            shape.length,
            shape.points,
            shape.columns,
            shape.footer.len()
        ),
        (
            std::fs::metadata(&path).expect("the plot's file").len(),
            4,
            13,
            32
        )
    );
    drop(plot);
    let decoded = |bytes: &[u8]| {
        cycled_pool(
            PoolReadings::decode_from_slice(bytes).expect("the readings"),
            &results,
        )
    };
    let carried = |bytes: &[u8]| {
        cycled_carriers(
            HotCarriersReadings::decode_from_slice(bytes).expect("the hot carriers'"),
            &results,
            &channel_results,
        )
    };
    // Each part apart first, so that a failure shows what differs.
    for (k, expected) in [
        (0, &of_diode_bias),
        (1, &electromigration),
        (2, &of_voltages),
        (4, &of_poly),
        (6, &of_currents),
    ] {
        let found = decoded(&found[k]);
        assert_eq!(
            (
                found.read,
                &found.error,
                &found.failure,
                &found.children,
                &found.child_fields
            ),
            (
                expected.read,
                &expected.error,
                &expected.failure,
                &expected.children,
                &expected.child_fields
            ),
            "{k}'s part"
        );
        assert_eq!(found.currents, expected.currents, "{k}'s currents");
        assert_eq!(found.voltages, expected.voltages, "{k}'s voltages");
    }
    assert_eq!(
        carried(&found[3]).channels,
        hot_carriers.channels,
        "the channels"
    );
    assert_eq!(decoded(&found[0]), of_diode_bias);
    assert_eq!(decoded(&found[1]), electromigration);
    assert_eq!(decoded(&found[2]), of_voltages);
    assert_eq!(carried(&found[3]), hot_carriers);
    assert_eq!(decoded(&found[4]), of_poly);
    assert_eq!(decoded(&found[5]), of_poly);
    assert_eq!(decoded(&found[6]), of_currents);
    assert_eq!(decoded(&found[7]), of_currents);
    assert_eq!(decoded(&found[8]), of_voltages);
    // Every double exactly, as its bits.
    let Some(Measured::Held(values)) = &decoded(&found[1]).currents[0].measured else {
        panic!("a held reading");
    };
    let bits: Vec<u64> = values.devices[0]
        .values
        .iter()
        .map(|v| v.to_bits())
        .collect();
    assert_eq!(
        bits,
        [
            (-0.0f64).to_bits(),
            1e-5f64.to_bits(),
            1,
            (0.1f64 + 0.2).to_bits()
        ]
    );
    // Replaces readings_test.py's `OrderTest`: the same bytes again.
    let again = Scratch::new("whole_again");
    assert_eq!(
        readings_of(&given, Some(&hooks), &again, true, "channels").expect("the readings"),
        found
    );
}

/// Replaces readings_test.py's `MissingResultTest`: a result that the pool
/// lacks, or that doesn't parse, is each reading check's failure, of its
/// class, as the check's reading raised it; anything else, a read-back that
/// isn't the run's source, fails the action.
#[test]
fn a_result_that_the_pool_lacks_is_each_readers_failure() {
    let given = given(Some(1));
    let hooks = Fixed::of(&["rest"], &[]);
    let at = {
        let tech = given.tech().expect("the limits");
        conditions(&given, Some(&hooks), || Ok(tech)).expect("the conditions")
    };
    let entries = Pooled::apart(catalog(Some(&hooks), &at));
    let tech = given.tech().expect("the limits");
    let checks = vec!["voltages".to_string(), "hot_carriers".to_string()];
    let read = |write: &dyn Fn(&std::path::Path),
                edit: &dyn Fn(&mut [Session])|
     -> Result<Vec<Vec<u8>>, Fault> {
        let scratch = Scratch::new("missing");
        let directory = scratch.0.join("results");
        let built = pool_with(&entries, "pool", &directory, &hooks, &transient, edit);
        write(&ordinary(&directory));
        let found = written(
            &given,
            Some(&hooks),
            &tech,
            &checks,
            |catalog| Ok(built.read_as("pool", catalog)),
            |_| None,
            &PlacedChildren::default(),
        )?;
        Ok(found
            .iter()
            .zip(&checks)
            .map(|(written, check)| unkinded(check, written.encode()))
            .collect())
    };
    let failed = |class: &str, words: &str| PoolReadings {
        read: true,
        failure_type: class.to_string(),
        failure: words.to_string(),
        ..base_of(&given, &hooks, false, true)
    };
    let missing = |directory: &Path| {
        std::fs::remove_dir_all(directory.join("s0")).expect("the session's directory")
    };
    let found = read(&missing, &|_| {}).expect("the readings");
    let words = "missing simulation result s0";
    assert_eq!(
        PoolReadings::decode_from_slice(&found[0]).expect("the voltages'"),
        failed("ValueError", words)
    );
    // The hot carrier check reads no channels where its pool's part failed.
    assert_eq!(
        HotCarriersReadings::decode_from_slice(&found[1]).expect("the hot carriers'"),
        HotCarriersReadings {
            pool: MessageField::some(failed("ValueError", words)),
            ..Default::default()
        }
    );
    let found = read(
        &|directory| {
            std::fs::write(directory.join("s0").join("session.binpb"), b"\xff\xff")
                .expect("a result")
        },
        &|_| {},
    )
    .expect("the readings");
    assert_eq!(
        PoolReadings::decode_from_slice(&found[0]).expect("the voltages'"),
        failed(
            "DecodeError",
            "Error parsing message with type 'ledare.sim.SessionResult'"
        )
    );
    let other = read(&|_| {}, &|sessions| {
        unread(&mut sessions[0], "stress_0.show: corrupted")
    });
    assert_eq!(
        other,
        Err(Fault::Readback(
            "bench/0: session s0: stress_0.show: corrupted".to_string()
        ))
    );
}

/// Replaces readings_test.py's `EmptyPoolTest`: a block without a spec, a
/// spec whose use states no lifetime, and one at limits that cover none of
/// its use, read no pool, which no check's readings hold.
#[test]
fn no_pool_where_its_planning_planned_none() {
    let given = given(Some(1));
    let scratch = Scratch::new("empty");
    let found = readings_of(&given, None, &scratch, true, "channels").expect("the readings");
    let mut expected = vec![Vec::new(); 9];
    expected[3] = vec![0x0a, 0x00];
    assert_eq!(found, expected);
    let unlived = Fixed {
        lifetime: Err("//t:mirror states no lifetime".to_string()),
        ..Fixed::of(&["rest"], &[])
    };
    let found =
        readings_of(&given, Some(&unlived), &scratch, true, "channels").expect("the readings");
    let voltages = PoolReadings::decode_from_slice(&found[0]).expect("the voltages'");
    assert!(!voltages.read);
    assert_eq!(
        voltages
            .r#use
            .as_option()
            .and_then(|u| u.lifetime_error.clone()),
        Some("//t:mirror states no lifetime".to_string())
    );
    assert_eq!(voltages.currents.len() + voltages.voltages.len(), 0);
}

/// Each check's readings of the mirror's pools, of `hooks`, as `readings_of`
/// writes them, but every logical entry of each pool a stored entry of its
/// own, as the pools stored them before a group shared one.
fn readings_apart(given: &Given, hooks: &Fixed, scratch: &Scratch) -> Vec<Vec<u8>> {
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let directory = scratch.0.join("results");
    let channel_directory = scratch.0.join("channel_results");
    let found = written(
        given,
        Some(hooks as &dyn signoff_measure::hooks::HooksSource),
        &tech,
        &checks,
        |catalog| {
            let catalog = Pooled::apart(catalog.logical);
            Ok(pool_of(&catalog, "pool", &directory, hooks).read_as("pool", catalog))
        },
        |catalog| -> ChannelPool<'_> {
            let catalog = Pooled::apart(catalog.logical);
            let built = pool_of(&catalog, "channels", &channel_directory, hooks);
            Some(Box::new(move || Ok(built.read_as("channels", catalog))))
        },
        &placed_children(&[("XB", "//t:b", "b"), ("XA", "//t:a", "a")]),
    )
    .expect("the readings");
    unkinded_all(&found)
}

/// `readings`, a repeated field of a file's, each period that names its
/// plot's rows, of `of`'s results in `directory`, held whole, as the
/// readings' resolver gives it (`signoff_readings::Plots`), which the
/// readings action wrote before periods named their rows.
fn cycled_in(readings: &[Reading], directory: &Path, of: signoff_readings::Pool) -> Vec<Reading> {
    let directories = vec![("ordinary".to_string(), ordinary(directory))];
    let (pool, channels) = match of {
        signoff_readings::Pool::Pool => (directories, Vec::new()),
        signoff_readings::Pool::Channels => (Vec::new(), directories),
    };
    // SAFETY: the test's own directories, which nothing else writes while it
    // reads them.
    let plots = unsafe { signoff_readings::Plots::new(pool, channels) };
    readings
        .iter()
        .map(|reading| match &reading.measured {
            Some(Measured::Stored(stored)) => Reading {
                measured: Some(Measured::Cycled(Box::new(
                    plots
                        .period(of, stored)
                        .and_then(|period| period.cycled())
                        .expect("the period that it names"),
                ))),
                ..reading.clone()
            },
            _ => reading.clone(),
        })
        .collect()
}

/// `found`'s currents and voltages held whole, of the pool's results in
/// `directory` (`cycled_in`).
fn cycled_pool(mut found: PoolReadings, directory: &Path) -> PoolReadings {
    found.currents = cycled_in(&found.currents, directory, signoff_readings::Pool::Pool);
    found.voltages = cycled_in(&found.voltages, directory, signoff_readings::Pool::Pool);
    found
}

/// The hot carrier check's `found` held whole: its pool's part, of the
/// pool's results in `directory`, and its channels, of the pool of
/// channels' in `channels` (`cycled_in`).
fn cycled_carriers(
    mut found: HotCarriersReadings,
    directory: &Path,
    channels: &Path,
) -> HotCarriersReadings {
    if let Some(part) = found.pool.as_option().cloned() {
        found.pool = MessageField::some(cycled_pool(part, directory));
    }
    found.channels = cycled_in(&found.channels, channels, signoff_readings::Pool::Channels);
    found
}

/// `readings`, a repeated field of a file's, each that shares an earlier
/// reading's values given them, as the decoders give them
/// (`signoff_readings::holding`).
fn resolved(readings: &[Reading]) -> Vec<Reading> {
    (0..readings.len())
        .map(|index| Reading {
            measured: signoff_readings::holding(readings, index)
                .expect("an earlier reading of values")
                .measured
                .clone(),
            ..readings[index].clone()
        })
        .collect()
}

/// Of `readings`, a repeated field of a file's, each reading's position that
/// it shares the values of (`Measured::SameAs`), none of one that holds its
/// own.
fn same_as(readings: &[Reading]) -> Vec<Option<u32>> {
    readings
        .iter()
        .map(|reading| match reading.measured {
            Some(Measured::SameAs(position)) => Some(position),
            _ => None,
        })
        .collect()
}

/// The readings of a pool's group: of the mirror's DC state and activity at
/// the 25 conditions of its use, each check's file holds the readings that
/// it held before the group shared a stored entry, in their order, each
/// group's later ones naming its first's position in the same field as it
/// is written, which holds its values; given them, each file is what it was
/// when every logical entry was stored apart, the hot carrier check's
/// channels among them. The positions: of the currents, which hold each
/// condition's DC state and activity in turn, the group's first's; of the
/// voltages, the DC states' 25 first, then the activities', each of which
/// names a position past them; of the DC states alone, their own.
#[test]
fn a_groups_logical_entries_share_their_stored_entrys_readings() {
    let given = given(None);
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let (grouped_scratch, apart_scratch) = (Scratch::new("grouped"), Scratch::new("apart"));
    let grouped = readings_of(&given, Some(&hooks), &grouped_scratch, true, "channels")
        .expect("the readings");
    let apart = readings_apart(&given, &hooks, &apart_scratch);
    assert_ne!(grouped, apart);
    let pool = |bytes: &[u8]| PoolReadings::decode_from_slice(bytes).expect("the readings");
    let whole = |mut found: PoolReadings| {
        found.currents = resolved(&found.currents);
        found.voltages = resolved(&found.voltages);
        found
    };
    // Each period held whole of its own pool's results, whose sessions the
    // stored entries name apart.
    let results =
        |scratch: &Scratch| (scratch.0.join("results"), scratch.0.join("channel_results"));
    let (grouped_results, grouped_channels) = results(&grouped_scratch);
    let (apart_results, apart_channels) = results(&apart_scratch);
    for (k, (check, _)) in READERS.iter().enumerate() {
        if *check == "hot_carriers" {
            let mut found = cycled_carriers(
                HotCarriersReadings::decode_from_slice(&grouped[k]).expect("the hot carriers'"),
                &grouped_results,
                &grouped_channels,
            );
            let part = found.pool.as_option().cloned().expect("its pool's part");
            found.pool = MessageField::some(whole(part));
            found.channels = resolved(&found.channels);
            assert_eq!(
                found,
                cycled_carriers(
                    HotCarriersReadings::decode_from_slice(&apart[k]).expect("the hot carriers'"),
                    &apart_results,
                    &apart_channels,
                )
            );
        } else {
            assert_eq!(
                whole(cycled_pool(pool(&grouped[k]), &grouped_results)),
                cycled_pool(pool(&apart[k]), &apart_results),
                "{check}'s file"
            );
        }
    }
    // Each group's first at the typical passive corner, at its own
    // position; each later one naming the first's.
    let grouped_at = |first: u32, count: u32, step: u32| -> Vec<Option<u32>> {
        (0..count)
            .flat_map(|condition| {
                (0..step).map(move |measure| {
                    let own = first + step * (condition - condition % 5) + measure;
                    (condition % 5 != 0).then_some(own)
                })
            })
            .collect()
    };
    let electromigration = pool(&grouped[1]);
    assert_eq!(same_as(&electromigration.currents), grouped_at(0, 25, 2));
    let voltages = pool(&grouped[8]);
    let mut expected = grouped_at(0, 25, 1);
    expected.extend(grouped_at(25, 25, 1));
    assert_eq!(same_as(&voltages.voltages), expected);
    assert!(
        matches!(voltages.voltages[26].measured, Some(Measured::SameAs(25))),
        "an activity's names its group's first, after the DC states"
    );
    assert!(matches!(
        voltages.voltages[31].measured,
        Some(Measured::SameAs(30))
    ));
    let poly = pool(&grouped[4]);
    assert_eq!(same_as(&poly.currents), grouped_at(0, 25, 1));
    let carried = HotCarriersReadings::decode_from_slice(&grouped[3]).expect("the hot carriers'");
    let part = carried.pool.as_option().cloned().expect("its pool's part");
    assert_eq!(same_as(&part.currents), grouped_at(0, 25, 1));
    assert_eq!(same_as(&part.voltages), grouped_at(0, 25, 1));
    assert_eq!(same_as(&carried.channels), grouped_at(0, 25, 1));
    // Each later one keeps its own state and condition.
    assert_eq!(
        (
            voltages.voltages[26].state.as_str(),
            voltages.voltages[26].condition.as_str()
        ),
        ("cycling", "tt, passives ll, 125 °C, vdd 3.3 V")
    );
}

/// Grouping reports nothing in the readings action either: of a pool whose
/// plan is another pool's and a PDK that lacks a passive corner of its use,
/// gf180mcuD without "ll", or without "tt" and "ll", beside its MOSFET
/// corner "tt", every check's file is what it was when every logical entry
/// was stored apart, the plan's failure to bind, in its words.
#[test]
fn grouping_reports_nothing_where_the_pool_fails_to_bind() {
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let words = "prepared measurements belong to another circuit or population";
    for missing in [&["ll"][..], &["tt", "ll"]] {
        let mut given = given(None);
        given.facts = gf180_without(missing);
        let tech = given.tech().expect("the limits");
        let scratch = Scratch::new("unbound");
        let directory = scratch.0.join("results");
        let read = |apart: bool| -> Vec<Vec<u8>> {
            let found = written(
                &given,
                Some(&hooks as &dyn signoff_measure::hooks::HooksSource),
                &tech,
                &checks,
                |catalog| {
                    let catalog = if apart {
                        Pooled::apart(catalog.logical)
                    } else {
                        catalog
                    };
                    Ok(pool_of(&catalog, "another", &directory, &hooks).read_as("pool", catalog))
                },
                |_| None,
                &PlacedChildren::default(),
            )
            .expect("the readings");
            unkinded_all(&found)
        };
        let found = read(false);
        assert_eq!(found, read(true), "{missing:?}");
        for (k, (check, reads)) in READERS.iter().enumerate() {
            let pool = if *check == "hot_carriers" {
                HotCarriersReadings::decode_from_slice(&found[k])
                    .expect("the hot carriers'")
                    .pool
                    .as_option()
                    .cloned()
                    .expect("its pool's part")
            } else {
                PoolReadings::decode_from_slice(&found[k]).expect("the readings")
            };
            assert_eq!(
                pool,
                PoolReadings {
                    read: true,
                    failure_type: "ValueError".to_string(),
                    failure: words.to_string(),
                    ..base_of(&given, &hooks, reads.steering, reads.dut)
                },
                "{check}, {missing:?}"
            );
        }
    }
}

/// Where a failure's words name an entry, they name the logical one: a
/// stored entry whose name differs from its logical one's, the second
/// corner's DC state, `bench/1`, whose own logical entry is `bench/5`,
/// whose read-back its solve program couldn't read, fails the action naming
/// `bench/5`, as it did before its group shared it.
#[test]
fn a_failing_stored_entry_is_named_by_its_logical_entry() {
    let given = given(None);
    let hooks = Fixed::of(&["rest"], &[]);
    let tech = given.tech().expect("the limits");
    let scratch = Scratch::new("named");
    let directory = scratch.0.join("results");
    let found = written(
        &given,
        Some(&hooks as &dyn signoff_measure::hooks::HooksSource),
        &tech,
        &["voltages".to_string()],
        |catalog| {
            assert_eq!(
                (catalog.ids()[1].as_str(), catalog.own(1).id.as_str()),
                ("bench/1", "bench/5")
            );
            let built = pool_with(
                &catalog,
                "pool",
                &directory,
                &hooks,
                &transient,
                &|sessions| unread(&mut sessions[1], "stress_0.show: corrupted"),
            );
            Ok(built.read_as("pool", catalog))
        },
        |_| None,
        &PlacedChildren::default(),
    );
    assert_eq!(
        found.err(),
        Some(Fault::Readback(
            "bench/5: session s1: stress_0.show: corrupted".to_string()
        ))
    );
}

/// A stored entry whose simulation failed, as its session records it, is
/// read as failed at each condition that it stands for, its group's later
/// logical entries naming its reading, in ngspice's words, where the
/// readings once held one failure of the pool's part; the walk goes on, so
/// that every other entry is read as it was, and a check that reads the DC
/// states alone reads no activity's failure. A check that reads it fails
/// its action, a RuntimeError of its state and condition, which no class of
/// the readings' failures holds (proposals/done/looks.md, step 11).
#[test]
fn a_failed_stored_entry_is_read_failed_at_each_condition_that_it_stands_for() {
    use signoff_readings::{PoolPart, holding};
    use stages_testing::Failing;

    let given = given(None);
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let words = "doAnalyses: TRAN:  Timestep too small; time = 1.25e-08";
    let read = |failing: bool| -> Vec<Vec<u8>> {
        let scratch = Scratch::new(if failing {
            "failed_entry"
        } else {
            "whole_entry"
        });
        let directory = scratch.0.join("results");
        let found = written(
            &given,
            Some(&hooks as &dyn signoff_measure::hooks::HooksSource),
            &tech,
            &checks,
            |catalog| {
                // The first activity's stored entry, a group's own.
                let first = (0..catalog.ids().len())
                    .find(|&k| matches!(catalog.own(k).measure, Measure::Period(_)))
                    .expect("an activity");
                let built = pool_with(
                    &catalog,
                    "pool",
                    &directory,
                    &hooks,
                    &transient,
                    &|sessions| {
                        if failing {
                            sessions[first].failed = vec![Failing::aborted(0, words)];
                        }
                    },
                );
                Ok(built.read_as("pool", catalog))
            },
            |_| None,
            &PlacedChildren::default(),
        )
        .expect("the readings");
        unkinded_all(&found)
    };
    let (failed, whole) = (read(true), read(false));
    let pool = |bytes: &[u8]| PoolReadings::decode_from_slice(bytes).expect("the readings");
    let electromigration = pool(&failed[1]);
    assert_eq!(electromigration.failure, "");
    assert_eq!(electromigration.error, "");
    let currents = &electromigration.currents;
    let failed_at: Vec<(usize, &str)> = (0..currents.len())
        .filter(|&k| {
            matches!(
                holding(currents, k).expect("its values").measured,
                Some(Measured::Failed(_))
            )
        })
        .map(|k| (k, currents[k].state.as_str()))
        .collect();
    // The group's five conditions, each its passive corner, the activity's
    // own first.
    assert_eq!(failed_at.len(), 5, "{failed_at:?}");
    assert!(failed_at.iter().all(|(_, state)| *state == "cycling"));
    let (own, _) = failed_at[0];
    let session = match &currents[own].measured {
        Some(Measured::Failed(found)) => found
            .strip_suffix(&format!(": {words}"))
            .expect("ngspice's words")
            .to_string(),
        other => panic!("{other:?}"),
    };
    assert!(session.starts_with("session s"), "{session}");
    assert!(
        failed_at[1..]
            .iter()
            .all(|(k, _)| currents[*k].measured == Some(Measured::SameAs(own as u32)))
    );
    // Every other reading is as it was.
    let kept = pool(&whole[1]);
    assert_eq!(currents.len(), kept.currents.len());
    for (k, (found, was)) in currents.iter().zip(&kept.currents).enumerate() {
        if !failed_at.iter().any(|(at, _)| *at == k) {
            assert_eq!(found, was, "reading {k}");
        }
    }
    // The checks that read the DC states alone read no activity's failure.
    let poly = READERS
        .iter()
        .position(|(name, _)| *name == "poly_currents")
        .expect("the poly current check");
    assert_eq!(failed[poly], whole[poly]);
    // A check that reads it fails, in its words.
    let raised = signoff_readings::currents(PoolPart::of(&electromigration))
        .expect_err("a reading of a failed simulation");
    assert_eq!(raised.class, Class::RuntimeError);
    assert_eq!(
        raised.words,
        format!(
            "cycling at {}: its simulation failed: {session}: {words}",
            currents[own].condition
        )
    );
    // So does one that reads its voltages.
    let voltages = READERS
        .iter()
        .position(|(name, _)| *name == "voltages")
        .expect("the voltage check");
    let raised = signoff_readings::voltages(PoolPart::of(&pool(&failed[voltages])))
        .expect_err("a reading of a failed simulation");
    assert_eq!(raised.class, Class::RuntimeError);
}

/// Replaces channel_readings_test.py's `CommandLineTest` and
/// `MalformedChannelsTest`: what fails to read the pool of channels, its
/// manifest not given, or another pool's, is the hot carrier check's
/// failure alone, whose readings of the electromigration check's pool stay.
#[test]
fn the_channels_failure_is_the_hot_carrier_checks_alone() {
    let given = given(Some(1));
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let scratch = Scratch::new("channels");
    let whole =
        readings_of(&given, Some(&hooks), &scratch, true, "channels").expect("the readings");
    for (channels, identity, words) in [
        (
            false,
            "channels",
            "the hot carrier check reads the channels of its own pool, which isn't given \
             (--channel-manifest)",
        ),
        (
            true,
            "another",
            "prepared measurements belong to another circuit or population",
        ),
    ] {
        let again = Scratch::new("channels_failed");
        let found =
            readings_of(&given, Some(&hooks), &again, channels, identity).expect("the readings");
        for k in [0, 1, 2, 4, 5, 6, 7, 8] {
            assert_eq!(found[k], whole[k]);
        }
        let carried = HotCarriersReadings::decode_from_slice(&found[3]).expect("the hot carriers'");
        let kept = HotCarriersReadings::decode_from_slice(&whole[3]).expect("the hot carriers'");
        assert_eq!(
            (
                &carried.failure_type,
                &carried.failure,
                carried.channels.len()
            ),
            (&"ValueError".to_string(), &words.to_string(), 0)
        );
        assert_eq!(
            carried,
            HotCarriersReadings {
                pool: kept.pool.clone(),
                failure_type: "ValueError".to_string(),
                failure: words.to_string(),
                ..Default::default()
            }
        );
    }
}

/// An activity at a condition twice in the pool of channels, which its
/// readings refuse where it comes (`channels`), is the hot carrier check's
/// failure alone, a ChannelsError in its words, whose readings of the
/// electromigration check's pool stay, every other check's file the same
/// bytes (channel_readings_test.py's `test_a_channels_error`, of the
/// readings' writer).
#[test]
fn an_activity_twice_is_the_hot_carrier_checks_alone() {
    let owned = given(Some(1));
    let given = &owned;
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let whole = readings_of(given, Some(&hooks), &Scratch::new("once"), true, "channels")
        .expect("the readings");
    let (condition,) =
        match &conditions(given, Some(&hooks), || given.tech()).expect("the conditions")[..] {
            [condition] => (condition.clone(),),
            found => panic!("one condition: {found:?}"),
        };
    let scratch = Scratch::new("twice");
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let directory = scratch.0.join("results");
    let channel_directory = scratch.0.join("channel_results");
    let found = written(
        given,
        Some(&hooks as &dyn signoff_measure::hooks::HooksSource),
        &tech,
        &checks,
        |catalog| Ok(pool_of(&catalog, "pool", &directory, &hooks).read_as("pool", catalog)),
        |catalog| -> ChannelPool<'_> {
            let entries = catalog.logical;
            let mut twice = entries.clone();
            twice.extend(entries.iter().map(|entry| Entry {
                id: format!("{}_again", entry.id),
                ..entry.clone()
            }));
            let twice = Pooled::apart(twice);
            let built = pool_of(&twice, "channels", &channel_directory, &hooks);
            Some(Box::new(move || Ok(built.read_as("channels", twice))))
        },
        &placed_children(&[("XB", "//t:b", "b"), ("XA", "//t:a", "a")]),
    )
    .expect("the readings");
    let found: Vec<Vec<u8>> = unkinded_all(&found);
    for k in [0, 1, 2, 4, 5, 6, 7, 8] {
        assert_eq!(found[k], whole[k], "{}'s file", READERS[k].0);
    }
    let kept = HotCarriersReadings::decode_from_slice(&whole[3]).expect("the hot carriers'");
    assert_eq!(
        HotCarriersReadings::decode_from_slice(&found[3]).expect("the hot carriers'"),
        HotCarriersReadings {
            pool: kept.pool,
            failure_type: "ChannelsError".to_string(),
            failure: format!("cycling at {} is simulated twice", condition.described),
            ..Default::default()
        }
    );
}

/// The program's files of the mirror's pools on gf180mcuD, at the first
/// condition of its use, of the hooks `hooks()`: the pool's files, each
/// pool's last plan and its results (`pool_of`), its declarations'
/// instances XA and XB of the fields `amplifier` and `quiet`, whose
/// children are of one generator and one parameters, and each check's file
/// to write; the program's arguments of them, which a case modifies.
struct Program {
    scratch: Scratch,
    given: Given,
    argv: Vec<String>,
    hooks: fn() -> Fixed,
}

/// What the program's run gave: the usage's words, or what failed the
/// action, or nothing.
type Ran = Result<Result<(), Fault>, String>;

/// The mirror's hooks of the program's pools: a DC state and an activity.
fn hooks() -> Fixed {
    Fixed::of(&["rest"], &["cycling"])
}

impl Program {
    fn new(name: &str) -> Program {
        Program::of(name, hooks, &|_| {}, &|_| {})
    }

    /// The program's files of the mirror's pools of the hooks `hooks`, its
    /// pool's sessions as `pool` changes them and its pool of channels' as
    /// `channels` does.
    fn of(
        name: &str,
        hooks: fn() -> Fixed,
        pool: &dyn Fn(&mut [Session]),
        channels: &dyn Fn(&mut [Session]),
    ) -> Program {
        let scratch = Scratch::new(name);
        let at = |file: &str| scratch.0.join(file);
        let paths = Paths {
            block: "//t:mirror".to_string(),
            pdk: "gf180mcuD".to_string(),
            descriptor: runfile_path("GF180MCUD_DESCRIPTOR"),
            facts: runfile_path("GF180MCUD_FACTS"),
            circuit: at("circuit.binpb"),
            spec: None,
            parameters: at("parameters.binpb"),
            requirements: None,
            answers: runfile_path("GF180MCUD_POOL_ANSWERS"),
            max_conditions: Some(1),
        };
        std::fs::write(&paths.circuit, mirror().encode_to_vec()).expect("the circuit");
        std::fs::write(&paths.parameters, b"").expect("the parameters");
        let given = Given::read(&paths).expect("the pool's files");
        let planning = hooks();
        let found = conditions(&given, Some(&planning), || given.tech()).expect("the conditions");
        let pooled = Pooled::apart(catalog(Some(&planning), &found));
        let manifest = pool_with(
            &pooled,
            &given.identity(Kind::ELECTROMIGRATION, &pooled),
            &at("results"),
            &planning,
            &transient,
            pool,
        )
        .arguments(&at("manifest.binpb"), "simulation");
        let pooled = Pooled::apart(crate::channels_plan::catalog(Some(&planning), &found));
        let channel_manifest = pool_with(
            &pooled,
            &given.identity(Kind::CHANNELS, &pooled),
            &at("channel_results"),
            &planning,
            &transient,
            channels,
        )
        .arguments(&at("channels.binpb"), "channel");
        let declarations = Declarations {
            parts: vec![placed("XA", "amplifier"), placed("XB", "quiet")],
            ..Default::default()
        };
        std::fs::write(at("declarations.binpb"), declarations.encode_to_vec())
            .expect("the declarations");
        for field in ["amplifier", "quiet"] {
            std::fs::write(at(&format!("{field}.binpb")), [0x08, 0x01]).expect("its parameters");
            // Two files of one identity, which the program compares by
            // their bytes.
            std::fs::write(at(&format!("{field}_identity.binpb")), b"\x0a\x02\x0a\x00")
                .expect("its generator's identity");
        }
        std::fs::create_dir_all(at("out")).expect("the readings' directory");
        let path = |file: &str| at(file).display().to_string();
        let mut argv = vec![
            "--block=//t:mirror".to_string(),
            "--pdk=gf180mcuD".to_string(),
            format!("--descriptor={}", paths.descriptor.display()),
            format!("--facts={}", paths.facts.display()),
            format!("--circuit={}", path("circuit.binpb")),
            format!("--parameters-file={}", path("parameters.binpb")),
            format!("--pool-answers={}", paths.answers.display()),
            "--max-conditions=1".to_string(),
            format!("--declarations={}", path("declarations.binpb")),
            format!(
                "--child=amplifier|//t:amplifier|{}|{}",
                path("amplifier_identity.binpb"),
                path("amplifier.binpb")
            ),
            format!(
                "--child=quiet|//t:amplifier_quiet|{}|{}",
                path("quiet_identity.binpb"),
                path("quiet.binpb")
            ),
        ];
        argv.extend(manifest);
        argv.extend(channel_manifest);
        for (check, _) in READERS {
            argv.push(format!(
                "--readings={check}={}",
                path(&format!("out/{check}.binpb"))
            ));
        }
        Program {
            scratch,
            given,
            argv,
            hooks,
        }
    }

    fn at(&self, file: &str) -> std::path::PathBuf {
        self.scratch.0.join(file)
    }

    /// Its manifest at `file`, of the identity `identity`.
    fn rebind(&self, file: &str, identity: &str) {
        let path = self.at(file);
        let mut plan =
            Preparation::decode_from_slice(&std::fs::read(&path).expect("it")).expect("a plan");
        plan.identity = identity.to_string();
        std::fs::write(&path, plan.encode_to_vec()).expect("the plan");
    }

    /// The program's run, of the hooks given by hand, and each check's file
    /// that it wrote, in `READERS`' order, none where it wrote none.
    fn run(&self) -> (Ran, Vec<Option<Vec<u8>>>) {
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        let ran = unsafe {
            run(&self.argv, |_| {
                Ok(Some(
                    Box::new((self.hooks)()) as Box<dyn signoff_measure::hooks::HooksSource>
                ))
            })
        };
        let files = READERS
            .iter()
            .map(|(check, _)| {
                std::fs::read(self.at(&format!("out/{check}.binpb")))
                    .ok()
                    .map(|bytes| unkinded(check, bytes))
            })
            .collect();
        (ran, files)
    }

    /// Each check's file of a run that passed.
    fn written(&self) -> Vec<Vec<u8>> {
        let (ran, files) = self.run();
        assert_eq!(ran, Ok(Ok(())));
        files
            .into_iter()
            .map(|file| file.expect("each check's file"))
            .collect()
    }
}

/// `bytes`, a check's file as the readings program writes it, without its
/// `kind` field (`PoolReadings.kind` = field 12, before any trailing field 13
/// `child_fields` entries; of the hot carrier check `HotCarriersReadings.kind`
/// = field 5 at the end), verifying ascending field-number wire order and
/// holding `kind` to `check`.
fn unkinded(check: &str, bytes: Vec<u8>) -> Vec<u8> {
    let number = if check == "hot_carriers" { 5 } else { 12 };
    let mut kind = Vec::new();
    upb_maps::delimited(number, check.as_bytes(), &mut kind);
    if check == "hot_carriers" {
        assert!(
            bytes.ends_with(&kind),
            "{check}'s file ends with its kind, field {number}"
        );
        return bytes[..bytes.len() - kind.len()].to_vec();
    }
    let read_varint = |slice: &[u8], at: &mut usize| -> u64 {
        let (mut value, mut shift) = (0u64, 0u32);
        loop {
            let byte = slice[*at];
            *at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    };
    let mut at = 0;
    let mut kind_range: Option<(usize, usize)> = None;
    let mut prev_field = 0u64;
    while at < bytes.len() {
        let start = at;
        let tag = read_varint(&bytes, &mut at);
        let field = tag >> 3;
        let wire = tag & 7;
        match wire {
            0 => {
                let _ = read_varint(&bytes, &mut at);
            }
            1 => at += 8,
            2 => {
                let len = usize::try_from(read_varint(&bytes, &mut at)).expect("length");
                at += len;
            }
            5 => at += 4,
            other => panic!("unexpected wire type {other} in {check}"),
        }
        assert!(
            field >= prev_field,
            "{check}'s fields must be in ascending order (saw {field} after {prev_field})"
        );
        prev_field = field;
        if field == u64::from(number) {
            assert!(
                kind_range.is_none(),
                "{check}'s file contains field {number} twice"
            );
            assert_eq!(
                &bytes[start..at],
                kind.as_slice(),
                "{check}'s field {number} must hold its kind"
            );
            kind_range = Some((start, at));
        } else if kind_range.is_some() {
            assert_eq!(
                field, 13,
                "only field 13 (child_fields) may follow kind in {check}, saw {field}"
            );
        }
    }
    let (start, end) = kind_range.unwrap_or_else(|| {
        panic!("{check}'s file is missing its kind, field {number}");
    });
    let mut out = Vec::with_capacity(bytes.len() - (end - start));
    out.extend_from_slice(&bytes[..start]);
    out.extend_from_slice(&bytes[end..]);
    out
}

/// Each of `found`, the checks' readings in `READERS`' order, as its file
/// holds it, without its kind (`unkinded`).
fn unkinded_all(found: &[Written]) -> Vec<Vec<u8>> {
    assert_eq!(found.len(), READERS.len(), "a file of each check");
    found
        .iter()
        .zip(READERS)
        .map(|(written, (check, _))| unkinded(check, written.encode()))
        .collect()
}

/// The bytes of a message's first field, its tag, its length and its
/// value, of a length-delimited field of a tag of one byte.
fn first_field(bytes: &[u8]) -> &[u8] {
    let (mut length, mut at, mut shift) = (0usize, 1, 0);
    loop {
        let byte = bytes[at];
        length |= usize::from(byte & 0x7f) << shift;
        at += 1;
        shift += 7;
        if byte & 0x80 == 0 {
            break;
        }
    }
    &bytes[..at + length]
}

/// The numbers of a plan's top-level fields, each length-delimited, of a
/// tag of one byte, in their order.
fn numbers(mut bytes: &[u8]) -> Vec<u8> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        assert_eq!(bytes[0] & 7, 2, "a length-delimited field");
        found.push(bytes[0] >> 3);
        bytes = &bytes[first_field(bytes).len()..];
    }
    found
}

/// The identity of the pool of `kind` that is planned of `given`, as it was
/// before a pool's entries were grouped: of its files alone, with no
/// grouping's version and no catalog.
fn ungrouped(given: &Given, kind: Kind) -> String {
    signoff_measure::identity::digest(&PoolIdentity {
        kind: buffa::EnumValue::from(kind),
        block: given.block.clone(),
        pdk: given.pdk_bytes.clone(),
        circuit: given.circuit_bytes.clone(),
        spec: given.spec.as_ref().map(|(_, bytes)| bytes.clone()),
        parameters: given.parameters.clone(),
        requirements: given.requirements.clone(),
        answers: Some(given.answers_bytes.clone()),
        ..Default::default()
    })
}

/// Of the program's pools, of `given`, catalogs of the same stored entries'
/// names as theirs, of other logical entries: the electromigration check's
/// and the channels', each its first logical entry at another condition.
fn another_catalog(given: &Given) -> (Pooled, Pooled) {
    let hooks = hooks();
    let found = conditions(given, Some(&hooks), || given.tech()).expect("the conditions");
    let mut other = Pooled::apart(catalog(Some(&hooks), &found));
    let mut channels = Pooled::apart(crate::channels_plan::catalog(Some(&hooks), &found));
    for pooled in [&mut other, &mut channels] {
        pooled.logical[0].condition.passive_corner = "ll".to_string();
    }
    (other, channels)
}

/// Its manifest at `file`, of `program`'s, present but of no identity:
/// its bytes of no field 1.
fn unbound(program: &Program, file: &str) {
    program.rebind(file, "");
    let bytes = std::fs::read(program.at(file)).expect("the manifest");
    let found = numbers(&bytes);
    assert!(!found.is_empty() && !found.contains(&1), "{found:?}");
}

/// Replaces channel_readings_test.py's `CommandLineTest`, of the program
/// on its files, as the action runs it: each check's file the library's,
/// the children of XA and XB the first's of their generator and parameters,
/// `--child`'s order. On a modified copy: a pool of channels whose manifest
/// doesn't parse, whose result doesn't, that isn't given, or of another
/// pool, or of no identity, is the hot carrier check's failure alone, its
/// readings of the pool kept and every other file the same bytes; the
/// pool's own manifest of another pool, or of no identity, each reading
/// check's failure, each file the same bytes either way; a manifest that isn't
/// there, or a pool's that doesn't parse, fails the action, as protobuf's
/// and the system's errors failed the Python's; a child's argument not of
/// its parts, the usage's.
#[test]
fn the_programs_files_and_what_fails_them() {
    let good = Program::new("program");
    let found = good.written();
    let own = placed_children(&[
        ("XA", "//t:amplifier", "amplifier"),
        ("XB", "//t:amplifier_quiet", "quiet"),
    ]);
    let library = Scratch::new("program_library");
    assert_eq!(
        found,
        readings_with(
            &good.given,
            Some(&hooks()),
            &library,
            true,
            "channels",
            &own
        )
        .expect("the library's readings")
    );
    let decoded_children = |bytes: &[u8]| -> PlacedChildren {
        let decoded = PoolReadings::decode_from_slice(bytes).expect("pool readings");
        PlacedChildren {
            targets: decoded.children.into_iter().collect(),
            fields: decoded.child_fields.into_iter().collect(),
        }
    };
    assert_eq!(decoded_children(&found[0]), PlacedChildren::default());
    for k in [1, 2, 4, 5, 6, 7, 8] {
        assert_eq!(decoded_children(&found[k]), own, "{}", READERS[k].0);
    }
    let hot_pool = HotCarriersReadings::decode_from_slice(&found[3])
        .expect("hot carriers")
        .pool
        .as_option()
        .cloned()
        .expect("hot carriers pool");
    assert_eq!(
        PlacedChildren {
            targets: hot_pool.children.into_iter().collect(),
            fields: hot_pool.child_fields.into_iter().collect(),
        },
        own
    );

    // The hot carrier check's failure alone: its file the pool's part, then
    // its failure, every other file the same.
    let hot_failed = |program: &Program, class: &str, words: &str| {
        let files = program.written();
        for k in [0, 1, 2, 4, 5, 6, 7, 8] {
            assert_eq!(files[k], found[k], "{}'s file", READERS[k].0);
        }
        // Its failure's words, field 3, then their class, 4.
        let mut expected = first_field(&found[3]).to_vec();
        upb_maps::delimited(3, words.as_bytes(), &mut expected);
        upb_maps::delimited(4, class.as_bytes(), &mut expected);
        assert_eq!(files[3], expected, "{class}: {words}");
        let kept = HotCarriersReadings::decode_from_slice(&found[3]).expect("the hot carriers'");
        assert_eq!(
            HotCarriersReadings::decode_from_slice(&files[3]).expect("the hot carriers'"),
            HotCarriersReadings {
                pool: kept.pool,
                failure_type: class.to_string(),
                failure: words.to_string(),
                ..Default::default()
            }
        );
    };
    let corrupt = Program::new("corrupt_channels");
    std::fs::write(corrupt.at("channels.binpb"), b"\xff").expect("a manifest");
    hot_failed(
        &corrupt,
        "DecodeError",
        "Error parsing message with type 'ledare.spec.Preparation'",
    );
    let unparsed = Program::new("corrupt_channel_result");
    std::fs::write(
        unparsed.at("channel_results/ordinary_results_0/s0/session.binpb"),
        b"\xff\xff",
    )
    .expect("a result");
    hot_failed(
        &unparsed,
        "DecodeError",
        "Error parsing message with type 'ledare.sim.SessionResult'",
    );
    // A result that parses, of a plot that doesn't: a RawFileError, which
    // the readings record by its class, in the plot's reader's words, which
    // name no path.
    let malformed = Program::new("malformed_channel_plot");
    std::fs::write(
        malformed.at("channel_results/ordinary_results_0/s0/0_0_tran.arrow"),
        b"malformed plot",
    )
    .expect("a plot");
    hot_failed(
        &malformed,
        "RawFileError",
        "0_0_tran.arrow of s0 doesn't read as a plot: the file is 14 bytes, too short for an \
         Arrow file: cut short?",
    );
    let mut ungiven = Program::new("no_channels");
    ungiven
        .argv
        .retain(|argument| !argument.starts_with("--channel-manifest="));
    hot_failed(
        &ungiven,
        "ValueError",
        "the hot carrier check reads the channels of its own pool, which isn't given \
         (--channel-manifest)",
    );
    let another = Program::new("another_channels");
    another.rebind("channels.binpb", "another");
    hot_failed(
        &another,
        "ValueError",
        "prepared measurements belong to another circuit or population",
    );
    let unidentified = Program::new("unidentified_channels");
    unbound(&unidentified, "channels.binpb");
    hot_failed(
        &unidentified,
        "ValueError",
        "prepared measurements belong to another circuit or population",
    );

    // A DC state's result that doesn't parse: each reading check's failure,
    // the hot carrier check's pool's part's among them, which then reads no
    // channels, so that a pool of channels that would fail too changes no
    // file.
    let dc_failed = Program::new("dc_failed");
    std::fs::write(
        dc_failed.at("results/ordinary_results_0/s0/session.binpb"),
        b"\xff\xff",
    )
    .expect("a result");
    let dc_files = dc_failed.written();
    let both = Program::new("dc_and_channels_failed");
    std::fs::write(
        both.at("results/ordinary_results_0/s0/session.binpb"),
        b"\xff\xff",
    )
    .expect("a result");
    std::fs::write(both.at("channels.binpb"), b"\xff").expect("a manifest");
    assert_eq!(both.written(), dc_files);
    let carried = HotCarriersReadings::decode_from_slice(&dc_files[3]).expect("the hot carriers'");
    let part = carried.pool.as_option().cloned().expect("its pool's part");
    assert_eq!(
        (
            carried.failure_type.as_str(),
            part.failure_type.as_str(),
            part.failure.as_str(),
            carried.channels.len(),
        ),
        (
            "",
            "DecodeError",
            "Error parsing message with type 'ledare.sim.SessionResult'",
            0
        )
    );

    // The pool's own manifest of another pool: each reading check's
    // failure, its part's readings none; the hot carrier check reads no
    // channels. One of no identity: each file the same bytes.
    let other = Program::new("another_pool");
    other.rebind("manifest.binpb", "another");
    let files = other.written();
    let unidentified = Program::new("unidentified_pool");
    unbound(&unidentified, "manifest.binpb");
    assert_eq!(unidentified.written(), files);
    let words = "prepared measurements belong to another circuit or population";
    let failed = |bytes: &[u8]| PoolReadings {
        currents: Vec::new(),
        voltages: Vec::new(),
        failure_type: "ValueError".to_string(),
        failure: words.to_string(),
        ..PoolReadings::decode_from_slice(bytes).expect("the readings")
    };
    for k in [0, 1, 2, 4, 5, 6, 7, 8] {
        assert_eq!(
            PoolReadings::decode_from_slice(&files[k]).expect("the readings"),
            failed(&found[k]),
            "{}'s file",
            READERS[k].0
        );
    }
    let kept = HotCarriersReadings::decode_from_slice(&found[3]).expect("the hot carriers'");
    assert_eq!(
        HotCarriersReadings::decode_from_slice(&files[3]).expect("the hot carriers'"),
        HotCarriersReadings {
            pool: MessageField::some(PoolReadings {
                currents: Vec::new(),
                voltages: Vec::new(),
                failure_type: "ValueError".to_string(),
                failure: words.to_string(),
                ..kept.pool.as_option().cloned().expect("its pool's part")
            }),
            ..Default::default()
        }
    );

    // The last stage's plan is bound to the catalog that made it: one made
    // the old way, of the pool's identity before its entries were grouped,
    // or of another logical catalog of the same stored entries' names, is
    // another pool's, each file the same bytes; and so of the pool of
    // channels, the hot carrier check's failure alone.
    let old = Program::new("old_way");
    old.rebind(
        "manifest.binpb",
        &ungrouped(&old.given, Kind::ELECTROMIGRATION),
    );
    assert_eq!(old.written(), files);
    let relabelled = Program::new("another_catalog");
    let (other, channels) = another_catalog(&relabelled.given);
    relabelled.rebind(
        "manifest.binpb",
        &relabelled.given.identity(Kind::ELECTROMIGRATION, &other),
    );
    assert_eq!(relabelled.written(), files);
    let old_channels = Program::new("old_way_channels");
    old_channels.rebind(
        "channels.binpb",
        &ungrouped(&old_channels.given, Kind::CHANNELS),
    );
    hot_failed(&old_channels, "ValueError", words);
    let other_channels = Program::new("another_channels_catalog");
    other_channels.rebind(
        "channels.binpb",
        &other_channels.given.identity(Kind::CHANNELS, &channels),
    );
    hot_failed(&other_channels, "ValueError", words);

    // What fails the action, and writes no file.
    let missing = Program::new("missing_channels");
    std::fs::remove_file(missing.at("channels.binpb")).expect("the manifest");
    let (ran, files) = missing.run();
    let Ok(Err(Fault::Io(words))) = ran else {
        panic!("a manifest that isn't there: {ran:?}");
    };
    let named = format!("{}: ", missing.at("channels.binpb").display());
    assert!(words.starts_with(&named), "{words}");
    assert_eq!(files, vec![None; 9]);
    let unread = Program::new("corrupt_pool");
    std::fs::write(unread.at("manifest.binpb"), b"\xff").expect("a manifest");
    let (ran, files) = unread.run();
    assert_eq!(
        ran,
        Ok(Err(Fault::Raised(Raised::new(
            Class::DecodeError,
            "Error parsing message with type 'ledare.spec.Preparation'"
        ))))
    );
    assert_eq!(files, vec![None; 9]);

    // `--child`'s order does not change each instance's exact declared target or field.
    let mut swapped = Program::new("swapped_children");
    let (a, b) = (9, 10);
    assert!(swapped.argv[a].starts_with("--child=amplifier|"));
    swapped.argv.swap(a, b);
    let files = swapped.written();
    assert_eq!(decoded_children(&files[1]), own);
    assert_eq!(files, found);

    let mut usage = Program::new("usage");
    usage
        .argv
        .push("--child=amplifier=//t:amplifier".to_string());
    assert_eq!(
        usage.run().0,
        Err("argument --child: \"amplifier=//t:amplifier\" isn't \
             <field>|<target>|<identity>|<path>"
            .to_string())
    );
}

/// Every entry name in `directory`, sorted.
fn entry_names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(directory)
        .expect("the directory")
        .map(|entry| {
            entry
                .expect("a directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}

/// Writes `written`, the checks' readings in `READERS`' order, to files
/// inside `directory` using `Written::write_to` and reads those files back,
/// each without its kind (`unkinded`), exercising the file-to-file streaming
/// path.
fn streamed_bytes(written: &[Written], directory: &Path) -> Vec<Vec<u8>> {
    std::fs::create_dir_all(directory).expect("the output directory");
    assert_eq!(written.len(), READERS.len(), "a file of each check");
    written
        .iter()
        .zip(READERS)
        .enumerate()
        .map(|(k, (file, (check, _)))| {
            let path = directory.join(format!("check_{k}.binpb"));
            let mut out = std::io::BufWriter::with_capacity(
                spool::COPY_BUFFER_BYTES,
                std::fs::File::create(&path).expect("create output"),
            );
            file.write_to(&mut out).expect("stream output");
            std::io::Write::flush(&mut out).expect("flush output");
            drop(out);
            unkinded(check, std::fs::read(&path).expect("read output"))
        })
        .collect()
}

/// A spooled `Sequence` holds no record bytes in memory after each push,
/// leaves no named file in the spool directory, streams the exact same
/// `Reading` bytes as an in-memory sequence across multiple buffers, and
/// discards its spool on a reading failure.
#[test]
fn spooled_sequence_holds_no_record_bytes_in_memory() {
    let scratch = Scratch::new("spooled_sequence");
    let spool = Spool::new(scratch.0.clone());
    let mut spooled = Sequence::of(Some(&spool), "currents", 0);
    let mut memory = Sequence::default();

    let held_at = ("rest".to_string(), "tt, 125 °C, vdd 3.3 V".to_string());
    let held_measured = || {
        Measured::Held(Box::new(Held {
            devices: vec![HeldDevice {
                name: "M1".to_string(),
                terminals: vec!["d".to_string(), "s".to_string()],
                values: vec![1e-5, -1e-5],
                ..Default::default()
            }],
            ..Default::default()
        }))
    };
    spooled
        .push(0, &held_at, &Ok(()), 6, |_| held_measured())
        .expect("push held");
    memory
        .push(0, &held_at, &Ok(()), 6, |_| held_measured())
        .expect("push held");
    assert_eq!(spool.created_count(), 1);
    assert_eq!(spooled.in_memory_bytes(), 0);
    assert!(memory.in_memory_bytes() > 0);
    // Anonymous spool leaves no entry on disk even while open.
    assert!(entry_names(&scratch.0).is_empty());

    // Push a cycled reading larger than `COPY_BUFFER_BYTES` followed by a
    // second cycled reading.
    let samples = spool::COPY_BUFFER_BYTES / 8 + 1234;
    let large_at = ("cycling".to_string(), "tt, 125 °C, vdd 3.3 V".to_string());
    let large_measured = |offset: f64| {
        Measured::Cycled(Box::new(Cycled {
            times: (0..samples).map(|i| i as f64 * 1e-12).collect(),
            devices: vec![CycledDevice {
                name: "M1".to_string(),
                terminals: vec![CycledTerminal {
                    name: "d".to_string(),
                    values: (0..samples).map(|i| offset + i as f64 * 1e-9).collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))
    };
    for (name, offset) in [("cycling", 0.0), ("second", 1.0)] {
        let at = (name.to_string(), large_at.1.clone());
        spooled
            .push(0, &at, &Ok(()), 6, |_| large_measured(offset))
            .expect("push cycled");
        memory
            .push(0, &at, &Ok(()), 6, |_| large_measured(offset))
            .expect("push cycled");
        assert_eq!(spooled.in_memory_bytes(), 0);
        assert!(entry_names(&scratch.0).is_empty());
    }

    spooled.share();
    memory.share();
    assert_eq!(spooled.in_memory_bytes(), 0);
    let spooled_piece = spooled.read().expect("spooled piece");
    let memory_piece = memory.read().expect("memory piece");
    assert!(spooled_piece.is_spooled());
    assert!(!memory_piece.is_spooled());
    assert!(spooled_piece.len() > spool::COPY_BUFFER_BYTES as u64);
    assert_eq!(spooled_piece.len(), memory_piece.len());
    let mut spooled_bytes = Vec::new();
    let mut memory_bytes = Vec::new();
    spooled_piece
        .copy_to(&mut spooled_bytes)
        .expect("stream spooled");
    memory_piece
        .copy_to(&mut memory_bytes)
        .expect("stream memory");
    assert_eq!(spooled_bytes, memory_bytes);

    // A reading failure after an earlier push discards the spool and keeps
    // zero bytes in memory.
    let mut failing = Sequence::of(Some(&spool), "cycled_voltages", 0);
    failing
        .push(0, &held_at, &Ok(()), 7, |_| held_measured())
        .expect("push ok");
    assert_eq!(failing.in_memory_bytes(), 0);
    let error = Fault::Raised(Raised::new(Class::ValueError, "missing result"));
    failing
        .push(0, &large_at, &Err(error.clone()), 7, |_: &()| {
            held_measured()
        })
        .expect("push err");
    assert_eq!(failing.in_memory_bytes(), 0);
    failing.share();
    assert_eq!(failing.read().err(), Some(error));
}

/// Files written through the spool are byte-identical to the in-memory
/// encoding across every case: the whole pool (including the hot carrier
/// check's length-prefixed wrapper), a failed reading in either pool, an
/// entry twice at one condition in either pool, and an unread pool; no named
/// spool file ever appears in the spool directory, and unread pools create
/// zero spools.
#[test]
fn spooled_readings_match_in_memory_byte_for_byte() {
    let owned = given(Some(1));
    let given = &owned;
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let children = placed_children(&[("XB", "//t:b", "b"), ("XA", "//t:a", "a")]);

    // 1. Whole pool with DC state, activity, channels, and children.
    {
        let hooks = Fixed::of(&["rest"], &["cycling"]);
        let scratch = Scratch::new("spool_whole");
        let results = scratch.0.join("results");
        let ch_results = scratch.0.join("channel_results");
        let spool_dir = scratch.0.join("spool");
        std::fs::create_dir_all(&spool_dir).expect("spool dir");
        let spool = Spool::new(spool_dir.clone());
        let expected = readings_with(
            given,
            Some(&hooks),
            &Scratch::new("mem_whole"),
            true,
            "channels",
            &children,
        )
        .expect("in-memory readings");
        let collision_name = spool.probe_name(0, "currents");
        let spooled = write_readings(
            Target {
                given,
                hooks: Some(&hooks),
                tech: &tech,
                checks: &checks,
                children: &children,
                spool: Some(&spool),
            },
            |catalog| Ok(pool_of(&catalog, "pool", &results, &hooks).read_as("pool", catalog)),
            |catalog| -> ChannelPool<'_> {
                let built = pool_of(&catalog, "channels", &ch_results, &hooks);
                Some(Box::new(move || Ok(built.read_as("channels", catalog))))
            },
        )
        .expect("spooled readings");
        // Three anonymous spools created (currents, cycled_voltages, channels),
        // with zero named entries on disk.
        assert_eq!(spool.created_count(), 3);
        assert!(entry_names(&spool_dir).is_empty());
        // Writing an output directly to the exact filename the `currents`
        // spool briefly occupied does not truncate the live spool, and
        // dropping `spooled` does not remove the output.
        let collision_path = spool_dir.join(&collision_name);
        {
            let mut out = std::fs::File::create(&collision_path).expect("create colliding");
            spooled[1]
                .write_to(&mut out)
                .expect("stream electromigration to colliding path");
        }
        let actual = streamed_bytes(&spooled, &scratch.0.join("out"));
        assert_eq!(actual, expected);
        // `Written::encode` also produces identical bytes.
        assert_eq!(unkinded_all(&spooled), expected);
        drop(spooled);
        assert_eq!(
            unkinded(
                READERS[1].0,
                std::fs::read(&collision_path).expect("colliding output survives drop")
            ),
            expected[1]
        );
    }

    // 2. Failed reading in the EM pool (activity fails after DC state already
    // spooled into `currents`) and missing result on entry 0.
    for remove in ["s0", "s1"] {
        let hooks = Fixed::of(&["rest"], &["cycling"]);
        let run_case = |use_spool: bool, label: &str| -> Vec<Vec<u8>> {
            let scratch = Scratch::new(label);
            let results = scratch.0.join("results");
            let spool_dir = scratch.0.join("spool");
            std::fs::create_dir_all(&spool_dir).expect("spool dir");
            let spool = Spool::new(spool_dir.clone());
            let found = write_readings(
                Target {
                    given,
                    hooks: Some(&hooks),
                    tech: &tech,
                    checks: &checks,
                    children: &children,
                    spool: use_spool.then_some(&spool),
                },
                |catalog| {
                    let built = pool_of(&catalog, "pool", &results, &hooks);
                    std::fs::remove_dir_all(ordinary(&results).join(remove))
                        .expect("remove result");
                    Ok(built.read_as("pool", catalog))
                },
                |_| None,
            )
            .expect("readings");
            assert!(entry_names(&spool_dir).is_empty());
            streamed_bytes(&found, &scratch.0.join("out"))
        };
        assert_eq!(
            run_case(true, &format!("spool_fail_{remove}")),
            run_case(false, &format!("mem_fail_{remove}")),
            "failed reading removing {remove}"
        );
    }

    // 3. Entry twice at one condition: activity twice in EM pool (after
    // spooling) and activity twice in channels pool.
    for duplicate_channels in [false, true] {
        let hooks = Fixed::of(&["rest"], &["cycling"]);
        let run_case = |use_spool: bool, label: &str| -> Vec<Vec<u8>> {
            let scratch = Scratch::new(label);
            let results = scratch.0.join("results");
            let ch_results = scratch.0.join("channel_results");
            let spool_dir = scratch.0.join("spool");
            std::fs::create_dir_all(&spool_dir).expect("spool dir");
            let spool = Spool::new(spool_dir.clone());
            let found = write_readings(
                Target {
                    given,
                    hooks: Some(&hooks),
                    tech: &tech,
                    checks: &checks,
                    children: &children,
                    spool: use_spool.then_some(&spool),
                },
                |catalog| {
                    let mut entries = catalog.logical;
                    if !duplicate_channels {
                        let extra = Entry {
                            id: format!("{}_again", entries[1].id),
                            ..entries[1].clone()
                        };
                        entries.push(extra);
                    }
                    let catalog = Pooled::apart(entries);
                    Ok(pool_of(&catalog, "pool", &results, &hooks).read_as("pool", catalog))
                },
                |catalog| -> ChannelPool<'_> {
                    let mut entries = catalog.logical;
                    if duplicate_channels {
                        let extra = Entry {
                            id: format!("{}_again", entries[0].id),
                            ..entries[0].clone()
                        };
                        entries.push(extra);
                    }
                    let catalog = Pooled::apart(entries);
                    let built = pool_of(&catalog, "channels", &ch_results, &hooks);
                    Some(Box::new(move || Ok(built.read_as("channels", catalog))))
                },
            )
            .expect("readings");
            assert!(entry_names(&spool_dir).is_empty());
            streamed_bytes(&found, &scratch.0.join("out"))
        };
        assert_eq!(
            run_case(true, &format!("spool_twice_{duplicate_channels}")),
            run_case(false, &format!("mem_twice_{duplicate_channels}")),
            "duplicate entry (channels={duplicate_channels})"
        );
    }

    // 4. Failed channels pool with a clean EM pool (hot carrier check keeps
    // its length-prefixed pool part and records the channels failure).
    {
        let hooks = Fixed::of(&["rest"], &["cycling"]);
        let scratch = Scratch::new("spool_ch_fail");
        let results = scratch.0.join("results");
        let spool_dir = scratch.0.join("spool");
        std::fs::create_dir_all(&spool_dir).expect("spool dir");
        let spool = Spool::new(spool_dir.clone());
        let expected = readings_with(
            given,
            Some(&hooks),
            &Scratch::new("mem_ch_fail"),
            false,
            "channels",
            &children,
        )
        .expect("in-memory readings");
        let spooled = write_readings(
            Target {
                given,
                hooks: Some(&hooks),
                tech: &tech,
                checks: &checks,
                children: &children,
                spool: Some(&spool),
            },
            |catalog| Ok(pool_of(&catalog, "pool", &results, &hooks).read_as("pool", catalog)),
            |_| None,
        )
        .expect("spooled readings");
        assert!(entry_names(&spool_dir).is_empty());
        assert_eq!(streamed_bytes(&spooled, &scratch.0.join("out")), expected);
    }

    // 5. Unread pool (no spec): creates zero spools and matches in-memory.
    {
        let scratch = Scratch::new("spool_no_spec");
        let spool_dir = scratch.0.join("spool");
        std::fs::create_dir_all(&spool_dir).expect("spool dir");
        let spool = Spool::new(spool_dir.clone());
        let expected =
            readings_of(given, None, &Scratch::new("mem_no_spec"), true, "channels").expect("mem");
        let spooled = write_readings(
            Target {
                given,
                hooks: None,
                tech: &tech,
                checks: &checks,
                children: &children,
                spool: Some(&spool),
            },
            |_| panic!("pool not read"),
            |_| panic!("channels not read"),
        )
        .expect("spooled");
        assert_eq!(spool.created_count(), 0);
        assert!(entry_names(&spool_dir).is_empty());
        assert_eq!(streamed_bytes(&spooled, &scratch.0.join("out")), expected);
    }
}

/// Goes through `run`'s own path (`run_with` and `run`) to verify that:
/// - the three waveform sequences (`currents`, `cycled_voltages`, `channels`)
///   are file-backed (`is_spooled`) while DC-only sequences (`held_currents`,
///   `held_voltages`) and surrounding pieces stay in memory (failing if `run`
///   stops spooling);
/// - anonymous spools leave no named file in the output directory even while
///   live;
/// - spools are created lazily only for sequences a requested check reads, so
///   a missing channel manifest wins over a missing output directory when no
///   EM sequence needs spooling, while requesting a spooled sequence into a
///   missing output directory fails when creating the spool file;
/// - failing mid-EM, mid-channels, or during output writing leaves no spool
///   files on disk.
#[test]
fn run_spools_large_sequences_anonymously() {
    // 1. Observe every check's `Written` pieces directly through `run`'s path.
    let observed_prog = Program::new("spool_run_observe");
    let out_dir = observed_prog.at("out");
    let mut seen: BTreeMap<String, (Vec<bool>, Option<bool>)> = BTreeMap::new();
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let ran = unsafe {
        run_with(
            &observed_prog.argv,
            |_| {
                Ok(Some(
                    Box::new(hooks()) as Box<dyn signoff_measure::hooks::HooksSource>
                ))
            },
            |check, written| {
                // While `written` holds open anonymous spool handles, no named
                // spool files exist in `out/`.
                assert!(
                    entry_names(&out_dir)
                        .iter()
                        .all(|name| name.ends_with(".binpb")),
                    "unexpected entries in out/ while writing {check}: {:?}",
                    entry_names(&out_dir)
                );
                assert!(!written.base.is_spooled(), "{check} base");
                assert!(!written.children.is_spooled(), "{check} children");
                assert!(!written.child_fields.is_spooled(), "{check} child_fields");
                assert!(!written.part.tail.is_spooled(), "{check} tail");
                let head: Vec<bool> = written
                    .part
                    .head
                    .iter()
                    .map(|piece| piece.is_spooled())
                    .collect();
                let channels = written.channels.as_ref().map(|piece| piece.is_spooled());
                seen.insert(check.to_string(), (head, channels));
            },
        )
    };
    assert_eq!(ran, Ok(Ok(())));
    assert_eq!(seen.len(), READERS.len());
    // `head[0]` is always `read = true` (in memory).
    for check in [
        "electromigration",
        "preferred_resistor_currents",
        "resistor_currents",
    ] {
        // `[read (mem), currents (spooled)]`
        assert_eq!(seen[check], (vec![false, true], None), "{check}");
    }
    for check in ["diode_bias", "high_voltage_wells", "voltages"] {
        // `[read (mem), held_voltages (mem), cycled_voltages (spooled)]`
        assert_eq!(seen[check], (vec![false, false, true], None), "{check}");
    }
    for check in ["narrow_poly", "poly_currents"] {
        // `[read (mem), held_currents (mem)]`
        assert_eq!(seen[check], (vec![false, false], None), "{check}");
    }
    // `hot_carriers`: `[read (mem), held_currents (mem), held_voltages (mem)]`
    // plus spooled `channels`.
    assert_eq!(
        seen["hot_carriers"],
        (vec![false, false, false], Some(true)),
        "hot_carriers"
    );

    // 2. Direct `pub fn run` writes only the nine declared outputs.
    let good = Program::new("spool_run_ok");
    let _ = good.written();
    let mut expected_names: Vec<String> = READERS
        .iter()
        .map(|(check, _)| format!("{check}.binpb"))
        .collect();
    expected_names.sort();
    assert_eq!(entry_names(&good.at("out")), expected_names);

    // 3. Lazy spool creation & unused sequences: requesting `hot_carriers`
    // alone with a missing channel manifest and a non-existent output
    // directory reports the missing channel manifest (never touching disk for
    // unused EM spools or for channels before the manifest is read).
    let mut lazy = Program::new("spool_run_lazy_manifest");
    std::fs::remove_file(lazy.at("channels.binpb")).expect("remove channel manifest");
    lazy.argv.retain(|arg| !arg.starts_with("--readings="));
    let missing_out = lazy.at("no_such_out/hot_carriers.binpb");
    lazy.argv
        .push(format!("--readings=hot_carriers={}", missing_out.display()));
    let (ran, _) = lazy.run();
    let Ok(Err(Fault::Io(words))) = ran else {
        panic!("expected missing channel manifest Io error, got {ran:?}");
    };
    let expected_prefix = format!("{}: ", lazy.at("channels.binpb").display());
    assert!(words.starts_with(&expected_prefix), "{words}");

    // Conversely, requesting `electromigration` into a non-existent output
    // directory fails when `pub fn run` tries to create the anonymous currents
    // spool file (naming `.ledare_spool.`, not `electromigration.binpb`).
    let mut bad_dir = Program::new("spool_run_bad_dir");
    bad_dir.argv.retain(|arg| !arg.starts_with("--readings="));
    let bad_em = bad_dir.at("no_such_out/electromigration.binpb");
    bad_dir
        .argv
        .push(format!("--readings=electromigration={}", bad_em.display()));
    let (ran, _) = bad_dir.run();
    let Ok(Err(Fault::Io(words))) = ran else {
        panic!("expected spool dir Io error, got {ran:?}");
    };
    assert!(
        words.contains(&bad_dir.at("no_such_out").display().to_string()),
        "{words}"
    );
    assert!(words.contains(".ledare_spool."), "{words}");

    // 4. Failure mid-EM-pool after entry 0 already spooled to `currents`:
    // entry 1 (`cycling`) reads back what its solve program couldn't read,
    // failing the action and leaving `out/` empty.
    let fail_em = Program::of(
        "spool_run_fail_em",
        hooks,
        &|sessions| unread(&mut sessions[1], "stress_0.show: corrupted"),
        &|_| {},
    );
    let (ran, files) = fail_em.run();
    assert!(matches!(ran, Ok(Err(Fault::Readback(_)))), "{ran:?}");
    assert_eq!(files, vec![None; 9]);
    assert!(entry_names(&fail_em.at("out")).is_empty());

    // 5. Failure mid-channels-pool after EM spools and a first channel entry
    // have been spooled: `out/` stays empty.
    let fail_ch = Program::of(
        "spool_run_fail_ch",
        || Fixed::of(&["rest"], &["cycling", "switching"]),
        &|_| {},
        &|sessions| unread(&mut sessions[1], "stress_0.show: corrupted"),
    );
    let (ran, _) = fail_ch.run();
    assert!(matches!(ran, Ok(Err(Fault::Readback(_)))), "{ran:?}");
    assert!(entry_names(&fail_ch.at("out")).is_empty());

    // 6. Failure while writing the second declared output file leaves no
    // spool files in `out/`.
    let mut fail_write = Program::new("spool_run_fail_write");
    let bad_path = fail_write.at("out/no_such_dir/electromigration.binpb");
    let second = fail_write
        .argv
        .iter_mut()
        .find(|arg| arg.starts_with("--readings=electromigration="))
        .expect("electromigration flag");
    *second = format!("--readings=electromigration={}", bad_path.display());
    let (ran, _) = fail_write.run();
    assert!(matches!(ran, Ok(Err(Fault::Io(_)))), "{ran:?}");
    assert_eq!(
        entry_names(&fail_write.at("out")),
        vec!["diode_bias.binpb".to_string()]
    );
}

#[cfg(feature = "memory_test")]
#[path = "pool_readings_memory_tests.rs"]
mod memory;
