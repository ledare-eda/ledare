// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! prepared.rs's tests, of measurements given by hand (`Fake`), whose
//! simulations are operating points of signoff_measure's current mirror
//! fed in its testbench, on gf180mcuD: what a pool's results couldn't give;
//! the coefficients of the stress by cell, and a session's read-back held to
//! them; a plan held to its pool; a stage's plan and its simulations, the
//! first and a later one, and each refusal by its words; the last stage's
//! refusal; and, on sky130A, a Monte Carlo population's simulations, which
//! the ngspice simulator's compile program groups into sessions of its
//! seeds.

use std::cell::RefCell;
use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{ClassStress, DiffusionStress, EstimatePart};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession, Simulated, StressedModule,
    StressedSession, WorkflowState,
};
use quantity_rust_proto::ledare::Quantity;
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::condition_proto;
use signoff_readings::{Class, Condition, Raised};
use simulation_rust_proto::ledare::Simulation as SimulatorConfig;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_decode::results::{Results, SessionFiles, Unread};
use spec_runner::readback::Coefficients;

use super::{
    Cells, Fault, Measurement, Next, Simulation, Stage, Start, cells, check_read_back, last_stage,
    plan_stage, unread, validate, write_simulations,
};
use crate::stage_testing::{Scratch, gf180, operating_point, runfile, write_result};
use crate::testing::{analysis, bench, dc, fed, mirror, package, vsource};
use compile_rust_proto::ledare::sim as compile;

/// What a pool's results couldn't give, as preparation.py's `Results`
/// raised it: a result missing or of another request a ValueError, one that
/// doesn't decode protobuf's DecodeError, and what the machine failed to
/// give an OSError.
#[test]
fn what_the_results_couldnt_give() {
    assert_eq!(
        unread(Unread::Data("missing simulation result d".to_string())),
        Fault::Raised(Raised::new(
            Class::ValueError,
            "missing simulation result d"
        ))
    );
    assert_eq!(
        unread(Unread::Data("result identity mismatch for d".to_string())),
        Fault::Raised(Raised::new(
            Class::ValueError,
            "result identity mismatch for d"
        ))
    );
    assert_eq!(
        unread(Unread::Data("r/d.binpb: invalid wire type".to_string())),
        Fault::Raised(Raised::new(
            Class::DecodeError,
            "Error parsing message with type 'ledare.sim.SessionResult'"
        ))
    );
    assert_eq!(
        unread(Unread::Io("r/d.binpb: too many open files".to_string())),
        Fault::Io("r/d.binpb: too many open files".to_string())
    );
}

fn metres<F: From<Quantity>>(value: f64, unit: &str) -> F {
    F::from(Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

/// An estimate of the stress, `name`'s, of each class of `classes`, its
/// class and polarity, its coefficients 1, 2, 3, 4 and 5 um (V um).
fn stress(name: &str, classes: &[(&str, &str)]) -> EstimatePart {
    EstimatePart {
        name: name.to_string(),
        fills: Some(Fills::Stress(Box::new(DiffusionStress {
            classes: classes
                .iter()
                .map(|(class, polarity)| ClassStress {
                    device_class: class.to_string(),
                    polarity: polarity.to_string(),
                    kvth0: metres(1.0, "V*um"),
                    ku0: metres(2.0, "um"),
                    wkvth0: metres(3.0, "um"),
                    wku0: metres(4.0, "um"),
                    reference: metres(5.0, "um"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Replaces stress_estimates.py's `cells`' cases: each class's cell of its
/// polarity, its coefficients in V m and m; refused, in its words, a class
/// that the PDK lacks, a polarity of neither kind, a cell shifted twice and
/// a coefficient of another dimension, each of its Python class, as the
/// crate `estimates`' lookup refuses them (estimates_tests.rs holds its
/// words and order).
#[test]
fn the_coefficients_by_the_cells_that_they_shift() {
    let pdk = gf180();
    let coefficients = Coefficients {
        kvth0: 1e-6,
        ku0: 2e-6,
        wkvth0: 3e-6,
        wku0: 4e-6,
        reference: 5e-6,
    };
    let found = cells(&pdk, &[stress("s", &[("core", "nmos"), ("core", "pmos")])]).expect("cells");
    let expected: BTreeMap<String, Coefficients> =
        [("nfet_03v3", coefficients), ("pfet_03v3", coefficients)]
            .into_iter()
            .map(|(cell, c)| (cell.to_string(), c))
            .collect();
    assert_eq!(found, expected);
    assert_eq!(
        cells(&pdk, &[stress("s", &[("cores", "nmos")])])
            .err()
            .map(|r| r.class),
        Some(Class::PdkError)
    );
    assert_eq!(
        cells(&pdk, &[stress("s", &[("core", "both")])]),
        Err(Raised::new(
            Class::ValueError,
            "s: 'both' is no polarity, nmos or pmos"
        ))
    );
    assert_eq!(
        cells(
            &pdk,
            &[
                stress("a", &[("core", "nmos")]),
                stress("b", &[("core", "nmos")])
            ]
        ),
        Err(Raised::new(
            Class::ValueError,
            "b: nfet_03v3 is shifted twice"
        ))
    );
    let mut volts = stress("s", &[("core", "nmos")]);
    if let Some(Fills::Stress(given)) = &mut volts.fills {
        given.classes[0].ku0 = metres(2.0, "V");
    }
    assert_eq!(
        cells(&pdk, &[volts]).err().map(|r| r.class),
        Some(Class::QuantityError)
    );
    // A part of another estimate's kind shifts nothing, and given after a
    // stress part of its name, replaces its stress, as main's
    // stress_estimates.py's `coefficients` did (`{part.name: part.stress
    // for part in loaded}`); before it, the stress shifts its cell.
    assert_eq!(cells(&pdk, &[EstimatePart::default()]), Ok(BTreeMap::new()));
    let replaced = EstimatePart {
        name: "s".to_string(),
        ..Default::default()
    };
    assert_eq!(
        cells(&pdk, &[stress("s", &[("core", "nmos")]), replaced.clone()]),
        Ok(BTreeMap::new())
    );
    assert_eq!(
        cells(&pdk, &[replaced, stress("s", &[("core", "nmos")])]),
        Ok([("nfet_03v3".to_string(), coefficients)].into())
    );
}

/// Replaces preparation_test.py's `check_read_back` cases, of a session of
/// the pool: one that reads nothing back passes; one that does, where no
/// coefficients were given, fails the action; and one whose read-back
/// doesn't read, or that ngspice simulated otherwise, is refused naming the
/// invocation and the session, in the runner's readback.rs's words.
#[test]
fn a_sessions_read_back_held_to_the_estimate() {
    let session = PreparedSession {
        digest: "d".to_string(),
        read_back: "show".to_string(),
        mosfets: 1,
        ..Default::default()
    };
    let scratch = Scratch::new("read_back_held");
    let files = |name: &str, outputs: &[(&str, &[u8])]| {
        let directory = scratch.0.join(name);
        session_testing::write_session(&directory, "d", outputs);
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        unsafe { SessionFiles::open(&directory, "d") }.expect("the session's files")
    };
    let result = |shown: &str| {
        files(
            "shown",
            &[("0_0.raw", &[1, 2, 3]), ("stress_0.show", shown.as_bytes())],
        )
    };
    let none = Cells(Some(BTreeMap::new()));
    let unread = PreparedSession {
        read_back: String::new(),
        ..session.clone()
    };
    assert_eq!(
        check_read_back(&unread, &[], &result(""), &Cells(None), "bench/0"),
        Ok(())
    );
    assert_eq!(
        check_read_back(&session, &[], &result(""), &Cells(None), "bench/0"),
        Err(Fault::Io(
            "d read back what ngspice simulated, which no coefficients were given to check"
                .to_string()
        ))
    );
    let missing = files("missing", &[]);
    assert_eq!(
        check_read_back(&session, &[], &missing, &none, "bench/0"),
        Err(Fault::Readback(
            "bench/0: session d: the result has no stress_0.show".to_string()
        ))
    );
    // No instance, where the netlist writes one MOSFET: ngspice built
    // another circuit.
    let stressed = StressedSession {
        digest: "d".to_string(),
        modules: vec![StressedModule {
            module: "m".to_string(),
            scales: vec![1.0],
            ..Default::default()
        }],
        ..Default::default()
    };
    let Err(Fault::Readback(words)) =
        check_read_back(&session, &[stressed], &result(""), &none, "bench/0")
    else {
        panic!("a read-back of no instance");
    };
    assert!(words.starts_with("bench/0: session d: "), "{words}");
}

/// An invocation `id`, complete or not, of no session, after one stage.
fn bare(id: &str, complete: bool) -> PreparedInvocation {
    PreparedInvocation {
        id: id.to_string(),
        complete,
        stages: 1,
        ..Default::default()
    }
}

/// Replaces preparation_test.py's `Catalog.validate` cases: a plan of the
/// pool's identity and of each of its measurements once, its invocations by
/// their ids; refused, in its words, a plan of another pool, one that lacks
/// a measurement, has one of its own or one twice, and, where every one is
/// to be complete, one that isn't.
#[test]
fn a_plan_held_to_its_pool() {
    let ids = ["b".to_string(), "a".to_string()];
    let plan = |identity: &str, invocations: Vec<PreparedInvocation>| Preparation {
        identity: identity.to_string(),
        invocations,
        ..Default::default()
    };
    let refused = |words: &str| Err(Fault::Raised(Raised::new(Class::ValueError, words)));
    let both = plan("pool", vec![bare("a", true), bare("b", false)]);
    let found = validate(&both, "pool", &ids, false).expect("the plan");
    assert_eq!(found.keys().copied().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(found["b"], &bare("b", false));
    assert_eq!(
        validate(&both, "other", &ids, false).map(|_| ()),
        refused("prepared measurements belong to another circuit or population")
    );
    let coverage = "prepared measurements have incomplete or duplicate invocation coverage";
    for invocations in [
        vec![bare("a", true)],
        vec![bare("a", true), bare("b", true), bare("c", true)],
        vec![bare("a", true), bare("b", true), bare("b", true)],
        Vec::new(),
    ] {
        assert_eq!(
            validate(&plan("pool", invocations), "pool", &ids, false).map(|_| ()),
            refused(coverage)
        );
    }
    assert_eq!(
        validate(&both, "pool", &ids, true).map(|_| ()),
        refused("a multistage measurement exceeded its allocated stages")
    );
    let complete = plan("pool", vec![bare("b", true), bare("a", true)]);
    assert_eq!(
        validate(&complete, "pool", &ids, true).map(|f| f.len()),
        Ok(2)
    );
}

/// A measurement given by hand: its id, how many stages it may take, its
/// first stage, and what it does after each stage.
struct Scripted {
    id: &'static str,
    most: u32,
    start: Result<Start, Fault>,
    next: Result<Next, Fault>,
}

/// What an advance was given: the measurement's id, its state and its
/// sessions' analyses.
type Advanced = (String, WorkflowState, Vec<Vec<Analysis>>);

/// A pool's measurements given by hand, in their order, which keeps what
/// each advance was given.
struct Fake {
    measurements: Vec<Scripted>,
    advanced: RefCell<Vec<Advanced>>,
}

impl Fake {
    fn of(measurements: Vec<Scripted>) -> Fake {
        Fake {
            measurements,
            advanced: RefCell::new(Vec::new()),
        }
    }

    fn find(&self, id: &str) -> &Scripted {
        self.measurements
            .iter()
            .find(|m| m.id == id)
            .expect("a measurement of the pool's")
    }
}

impl Measurement for Fake {
    fn ids(&self) -> Vec<String> {
        self.measurements.iter().map(|m| m.id.to_string()).collect()
    }

    fn max_stages(&self, id: &str) -> u32 {
        self.find(id).most
    }

    fn type_name(&self) -> &str {
        "ledare.Fake"
    }

    fn start(&self, id: &str) -> Result<Start, Fault> {
        self.find(id).start.clone()
    }

    fn advance(
        &self,
        id: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        self.advanced
            .borrow_mut()
            .push((id.to_string(), state.clone(), sessions));
        self.find(id).next.clone()
    }
}

/// An operating point of the mirror fed in its testbench, at `celsius` at
/// the typical corners and the nominal supply.
fn at(celsius: f64) -> Simulation {
    Simulation {
        fixture: compile::Fixture {
            testbench: MessageField::some(fed(&mirror())),
            ..Default::default()
        },
        condition: condition_proto(&Condition {
            corner: "tt".to_string(),
            passive_corner: "tt".to_string(),
            temperature_c: celsius,
            supply_scale: 1.0,
            vdd: 3.3,
            described: String::new(),
        }),
        plan: compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        },
        deals: false,
    }
}

/// A workflow's state of the fake's, of `payload`.
fn state(payload: &[u8]) -> WorkflowState {
    WorkflowState {
        type_name: "ledare.Fake".to_string(),
        payload: payload.to_vec(),
        ..Default::default()
    }
}

/// A session of an operating point of the mirror, its deck's of `digest`,
/// which shares `shared` lines: its deck reads back the stress (`show`), of
/// its two MOSFETs, no finger of which has the stress.
fn session(digest: &str, shared: u32) -> PreparedSession {
    PreparedSession {
        digest: digest.to_string(),
        commands: vec!["option reltol=1e-6\nop".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        read_back: "show".to_string(),
        mosfets: 2,
        shared,
        ..Default::default()
    }
}

/// A stage of `fake` of the pool "pool" after `previous`, reading its
/// results in `results`, of `stages` stages, its number 0 of the first and
/// 1 of one after a previous plan.
fn planned(
    fake: &Fake,
    previous: Option<&Preparation>,
    results: &[std::path::PathBuf],
    cells: &Cells,
    stages: u32,
) -> Result<Stage, Fault> {
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(results.to_vec(), Vec::new(), &[]) };
    plan_stage(
        fake,
        "pool",
        &[],
        previous,
        &mut results,
        cells,
        stages,
        u32::from(previous.is_some()),
    )
}

/// `simulation`, at `position` of `invocation`'s, as a stage's file holds
/// it, its fixture the file's first.
fn filed(invocation: &str, position: u32, simulation: &Simulation) -> StageSimulation {
    StageSimulation {
        invocation: invocation.to_string(),
        position,
        fixture: 0,
        condition: MessageField::some(simulation.condition.clone()),
        simulation: MessageField::some(simulation.plan.clone()),
        ..Default::default()
    }
}

/// The history of one stage, `stage`, of its simulations at `positions`.
fn simulated(stage: u32, positions: &[u32]) -> Simulated {
    Simulated {
        stage,
        simulations: positions.to_vec(),
        ..Default::default()
    }
}

/// The first stage's plan of a measurement complete at once and one of a
/// workflow: each invocation's history, the stage and its simulations'
/// positions in the stage's file, its state the workflow's, and the
/// invocations by their ids; the stage's simulations in the invocations'
/// order, each its fixture once and its condition and analyses as its
/// measurement planned them (preparation.py's `plan_stage`).
#[test]
fn the_first_stage_plans_each_measurement() {
    let fake = Fake::of(vec![
        Scripted {
            id: "b",
            most: 1,
            start: Ok(Start::Once(vec![at(27.0)])),
            next: Err(Fault::Reported("never".to_string())),
        },
        Scripted {
            id: "a",
            most: 2,
            start: Ok(Start::Step {
                simulations: vec![at(27.0), at(85.0)],
                state: b"s0".to_vec(),
            }),
            next: Err(Fault::Reported("never".to_string())),
        },
    ]);
    let stage = planned(&fake, None, &[], &Cells(None), 2).expect("the stage");
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "a".to_string(),
                    state: MessageField::some(state(b"s0")),
                    stages: 1,
                    history: vec![simulated(0, &[0, 1])],
                    ..Default::default()
                },
                PreparedInvocation {
                    id: "b".to_string(),
                    complete: true,
                    stages: 1,
                    history: vec![simulated(0, &[2])],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    );
    assert_eq!(
        stage.simulations,
        StageSimulations {
            fixtures: vec![at(27.0).fixture],
            simulations: vec![
                filed("a", 0, &at(27.0)),
                filed("a", 1, &at(85.0)),
                filed("b", 0, &at(27.0)),
            ],
            ..Default::default()
        }
    );
    assert!(fake.advanced.borrow().is_empty());
}

/// The invocation `a` after its first stage, at `stages`, of one session,
/// `digest`'s, which reads back the stress where `read_back`, with a
/// session of the stress of its own.
fn waiting(digest: &str, stages: u32, read_back: bool) -> PreparedInvocation {
    PreparedInvocation {
        id: "a".to_string(),
        state: MessageField::some(state(b"s0")),
        sessions: vec![PreparedSession {
            digest: digest.to_string(),
            commands: vec!["op".to_string()],
            plot_prefixes: vec!["operating point".to_string()],
            read_back: if read_back { "show" } else { "" }.to_string(),
            mosfets: 2,
            ..Default::default()
        }],
        stressed: vec![StressedSession {
            digest: digest.to_string(),
            ..Default::default()
        }],
        stages,
        ..Default::default()
    }
}

/// The fake's measurements `b`, complete, and `a`, of two stages, which
/// after its first does `next`.
fn two(next: Result<Next, Fault>) -> Fake {
    Fake::of(vec![
        Scripted {
            id: "b",
            most: 1,
            start: Err(Fault::Reported("never".to_string())),
            next: Err(Fault::Reported("never".to_string())),
        },
        Scripted {
            id: "a",
            most: 2,
            start: Err(Fault::Reported("never".to_string())),
            next,
        },
    ])
}

/// The mirror's operating point, as `d0`'s result in `directory` holds it.
fn point_in(directory: &std::path::Path) {
    write_result(
        directory,
        "d0",
        &[(
            "0_0.raw",
            operating_point(&[("v(iin)", 0.7), ("v(iout)", 1.65)]),
        )],
    );
}

/// A stage after the first, of a previous plan that the merge wrote: the
/// workflow advanced from its state and its last stage's analyses, its
/// sessions replaced and its sessions of the stress kept; a complete
/// invocation copied; the seen requests, each once, sorted, and the
/// sessions of several kept; its request written unless a stage before
/// requested it, of its models; and a workflow done, complete, its state
/// the last, of no request.
#[test]
fn a_later_stage_keeps_what_the_earlier_ones_did() {
    let scratch = Scratch::new("later_stage");
    let results = scratch.0.join("results_0");
    point_in(&results);
    let complete = PreparedInvocation {
        sessions: vec![session("old", 0)],
        ..bare("b", true)
    };
    let combined = CombinedSession {
        digest: "c".to_string(),
        members: vec!["d0".to_string()],
        ..Default::default()
    };
    let previous = Preparation {
        identity: "pool".to_string(),
        invocations: vec![complete.clone(), waiting("d0", 1, false)],
        seen_requests: vec!["z".to_string(), "d0".to_string(), "z".to_string()],
        seen_mismatch_requests: vec!["m".to_string()],
        combined: vec![combined.clone()],
        ..Default::default()
    };
    let stepped = || {
        two(Ok(Next::Step {
            simulations: vec![at(27.0)],
            state: b"s1".to_vec(),
        }))
    };
    let fake = stepped();
    let stage = planned(
        &fake,
        Some(&previous),
        std::slice::from_ref(&results),
        &Cells(None),
        2,
    )
    .expect("the stage");
    assert_eq!(
        fake.advanced.into_inner(),
        [(
            "a".to_string(),
            state(b"s0"),
            vec![vec![analysis(
                "Operating Point",
                &[("v(iin)", &[0.7]), ("v(iout)", &[1.65])]
            )]]
        )]
    );
    let advanced = PreparedInvocation {
        state: MessageField::some(state(b"s1")),
        stages: 2,
        history: vec![simulated(1, &[0])],
        ..waiting("d0", 1, false)
    };
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![advanced, complete.clone()],
            ..Default::default()
        }
    );
    // The stage's simulations are the advancing measurement's alone.
    assert_eq!(
        stage.simulations.simulations,
        vec![filed("a", 0, &at(27.0))]
    );

    // Done: its state the last, complete, of no simulation.
    let done = planned(
        &two(Ok(Next::Done {
            state: b"s2".to_vec(),
        })),
        Some(&previous),
        std::slice::from_ref(&results),
        &Cells(None),
        2,
    )
    .expect("the stage");
    assert_eq!(done.simulations, StageSimulations::default());
    assert_eq!(
        done.plan.invocations,
        [
            PreparedInvocation {
                state: MessageField::some(state(b"s2")),
                complete: true,
                ..waiting("d0", 1, false)
            },
            complete,
        ]
    );
}

/// What preparation.py's `plan_stage` refused, in its words: a pool of no
/// stage; a measurement of more stages than the pool has; a previous plan
/// of another pool, or of other measurements; a measurement that would
/// plan past its stages; and a step of no simulation, first or later. What
/// a measurement raised, a result missing, and a read-back of no
/// coefficients or that doesn't hold, each as it was raised. A simulation
/// that doesn't compile is the PDK's compile program's to refuse.
#[test]
fn a_stage_refuses_what_its_pool_cant_plan() {
    let scratch = Scratch::new("refusals");
    let results = scratch.0.join("results_0");
    point_in(&results);
    let refused = |words: &str| Err(Fault::Raised(Raised::new(Class::ValueError, words)));
    let stepped = || {
        two(Ok(Next::Step {
            simulations: vec![at(27.0)],
            state: b"s1".to_vec(),
        }))
    };
    let plan = |fake: &Fake, previous: Option<&Preparation>, cells: &Cells, stages: u32| {
        planned(
            fake,
            previous,
            std::slice::from_ref(&results),
            cells,
            stages,
        )
        .map(|_| ())
    };
    let none = Cells(None);
    assert_eq!(
        plan(&stepped(), None, &none, 0),
        refused("invalid stage capacity")
    );
    assert_eq!(
        plan(&stepped(), None, &none, 1),
        refused("a requires 2 stages; BUILD allocates 1")
    );
    let of = |invocations: Vec<PreparedInvocation>| Preparation {
        identity: "pool".to_string(),
        invocations,
        ..Default::default()
    };
    let other = Preparation {
        identity: "other".to_string(),
        ..of(vec![bare("b", true), waiting("d0", 1, false)])
    };
    assert_eq!(
        plan(&stepped(), Some(&other), &none, 2),
        refused("prepared measurements belong to another circuit or population")
    );
    assert_eq!(
        plan(&stepped(), Some(&of(vec![bare("b", true)])), &none, 2),
        refused("prepared measurements have incomplete or duplicate invocation coverage")
    );
    let spent = of(vec![bare("b", true), waiting("d0", 2, false)]);
    assert_eq!(
        plan(&stepped(), Some(&spent), &none, 2),
        refused("a exceeded its 2 stage budget")
    );
    let empty = two(Ok(Next::Step {
        simulations: Vec::new(),
        state: b"s1".to_vec(),
    }));
    let waited = of(vec![bare("b", true), waiting("d0", 1, false)]);
    assert_eq!(
        plan(&empty, Some(&waited), &none, 2),
        refused("a: a measurement step must request simulations")
    );
    let once = |start: Result<Start, Fault>| {
        Fake::of(vec![Scripted {
            id: "a",
            most: 1,
            start,
            next: Err(Fault::Reported("never".to_string())),
        }])
    };
    assert_eq!(
        plan(&once(Ok(Start::Once(Vec::new()))), None, &none, 1),
        refused("a: a measurement step must request simulations")
    );
    let raised = Fault::Reported("the check's words".to_string());
    assert_eq!(
        plan(&once(Err(raised.clone())), None, &none, 1),
        Err(raised.clone())
    );
    assert_eq!(
        plan(&two(Err(raised.clone())), Some(&waited), &none, 2),
        Err(raised)
    );
    // Its result missing, as `data_of` reads it.
    let missing = of(vec![bare("b", true), waiting("d9", 1, false)]);
    assert_eq!(
        plan(&stepped(), Some(&missing), &none, 2),
        refused("missing simulation result d9")
    );
    // A session that reads back the stress: of no coefficients, the
    // action's fault; of a result that holds no read-back, the read-back's,
    // as it was raised, naming the invocation and the session.
    let shown = of(vec![bare("b", true), waiting("d0", 1, true)]);
    assert_eq!(
        plan(&stepped(), Some(&shown), &none, 2),
        Err(Fault::Io(
            "d0 read back what ngspice simulated, which no coefficients were given to check"
                .to_string()
        ))
    );
    assert_eq!(
        plan(&stepped(), Some(&shown), &Cells(Some(BTreeMap::new())), 2),
        Err(Fault::Readback(
            "a: session d0: the result has no stress_0.show".to_string()
        ))
    );
}

/// A stage's simulations written at their path; where the machine can't
/// write them, its OSError, naming the path.
#[test]
fn simulations_written_at_their_path() {
    let scratch = Scratch::new("write_simulations");
    let path = scratch.0.join("simulations_0.binpb");
    let simulations = StageSimulations {
        fixtures: vec![at(27.0).fixture],
        simulations: vec![filed("a", 0, &at(27.0))],
        ..Default::default()
    };
    assert_eq!(write_simulations(&simulations, &path), Ok(()));
    assert_eq!(
        std::fs::read(&path).expect("the file"),
        simulations.encode_to_vec()
    );
    let missing = scratch.0.join("no_directory").join("simulations_0.binpb");
    let Err(Fault::Io(words)) = write_simulations(&simulations, &missing) else {
        panic!("a path in no directory");
    };
    assert!(
        words.starts_with(&format!("{}: ", missing.display())),
        "{words}"
    );
}

/// The last stage's refusal, in the planner's words (plan.py's
/// `--simulation-final`): of a measurement not complete, and of a
/// simulation planned; a complete plan of none passes.
#[test]
fn the_last_stage_plans_nothing_more() {
    let complete = Stage {
        plan: Preparation {
            invocations: vec![bare("a", true)],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(last_stage(&complete, "more"), Ok(()));
    let open = Stage {
        plan: Preparation {
            invocations: vec![PreparedInvocation::default()],
            ..Default::default()
        },
        ..Default::default()
    };
    let refused = Err(Fault::Raised(Raised::new(Class::ValueError, "more")));
    assert_eq!(last_stage(&open, "more"), refused);
    let simulating = Stage {
        simulations: StageSimulations {
            simulations: vec![filed("a", 0, &at(27.0))],
            ..Default::default()
        },
        ..complete
    };
    assert_eq!(last_stage(&simulating, "more"), refused);
}

/// The ids of preparation_test.py's `_example`: two measurements alike at
/// the nominal condition, then sample k at bench/<k + 1>.
const POPULATION: [&str; 14] = [
    "bench/0", "bench/1", "bench/2", "bench/3", "bench/4", "bench/5", "bench/6", "bench/7",
    "bench/8", "bench/9", "bench/10", "bench/11", "bench/12", "bench/13",
];

/// An operating point of a testbench of one source, VALUE, of 1 V on the
/// net value (preparation_test.py's `ExampleBench`), at sky130A's nominal
/// condition, or at its Monte Carlo sample `sample`, which deals mismatch.
fn valued(sample: u32) -> Simulation {
    let mut condition = condition_proto(&Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        vdd: 1.8,
        described: String::new(),
    });
    condition.sample = sample;
    condition.mismatch = sample > 0;
    Simulation {
        fixture: compile::Fixture {
            testbench: MessageField::some(bench(
                "test",
                &package("none", Vec::new()),
                &["gnd", "value"],
                Vec::new(),
                vec![vsource("VALUE", "value", "gnd", dc(1.0))],
            )),
            ..Default::default()
        },
        condition,
        plan: compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        },
        deals: false,
    }
}

/// Replaces preparation_test.py's
/// `test_sky130_population_preserves_complete_seed_sessions`: two alike
/// measurements at sky130A's nominal condition and a population of twelve
/// Monte Carlo samples, planned in one stage, are what preparation.py's
/// catalog planned of them on main 1a0236c7b, recorded there (8c's merge
/// request says how), once the ngspice simulator's compile program groups
/// them: three members, the alike measurements' one, of no seed; samples 1
/// to 8 one member of seeds 1 to 8 and samples 9 to 12 one of seeds 9 to
/// 16, whole, each with the models that deal mismatch, as sky130A's
/// simulator's facts take sessions of eight (`SimulatorFacts.samples`).
#[test]
fn a_sky130_population_in_whole_sessions_of_its_seeds() {
    let fake = Fake::of(
        POPULATION
            .iter()
            .enumerate()
            .map(|(k, id)| Scripted {
                id,
                most: 1,
                start: Ok(Start::Once(vec![valued(k.saturating_sub(1) as u32)])),
                next: Err(Fault::Reported("never".to_string())),
            })
            .collect(),
    );
    let stage = plan_stage(
        &fake,
        "pool",
        &[],
        None,
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        &mut unsafe { Results::new(Vec::new(), Vec::new(), &[]) },
        &Cells(None),
        1,
        0,
    )
    .expect("the stage");
    assert_eq!(stage.simulations.simulations.len(), 14);
    let simulation =
        SimulatorConfig::decode_from_slice(&runfile("SKY130A_SIMULATION")).expect("the configuration");
    assert_eq!(simulation.monte_carlo_session, 8);
    let config = batch_compile::PdkConfig {
        pdk: Pdk::decode_from_slice(&runfile("SKY130A_DESCRIPTOR")).expect("the descriptor"),
        simulation,
        cell_devices: Default::default(),
        facts: None,
        estimates: Vec::new(),
    };
    let compiled = batch_compile::compile_stage(&config, &stage.simulations, 0, None)
        .expect("the stage compiles")
        .compiled;
    // Each simulation in the stage's order, the invocations' ids' order:
    // its seed, its member by its first appearance, its set and its
    // member's seeds.
    let mut members: Vec<u32> = Vec::new();
    let found: BTreeMap<String, (u32, usize, String, Vec<u32>)> = stage
        .simulations
        .simulations
        .iter()
        .zip(&compiled.simulations)
        .map(|(filed, located)| {
            if !members.contains(&located.member) {
                members.push(located.member);
            }
            let index = members
                .iter()
                .position(|member| *member == located.member)
                .expect("its member");
            let member = &compiled.members[located.member as usize];
            (
                filed.invocation.clone(),
                (located.seed, index, member.set.clone(), member.seeds.clone()),
            )
        })
        .collect();
    let in_order: Vec<(u32, usize, String, Vec<u32>)> =
        POPULATION.iter().map(|id| found[*id].clone()).collect();
    let mut expected = vec![
        (0, 0, "ordinary".to_string(), vec![0]),
        (0, 0, "ordinary".to_string(), vec![0]),
    ];
    let first = members.len();
    assert_eq!(first, 3);
    let chunk = |k: u32| -> (u32, usize, String, Vec<u32>) {
        let seeds: Vec<u32> = if k <= 8 { (1..=8).collect() } else { (9..=16).collect() };
        let index = in_order[(k + 1) as usize].1;
        (k, index, "mismatch".to_string(), seeds)
    };
    expected.extend((1..=12).map(chunk));
    assert_eq!(in_order, expected);
    // Samples 1 to 8 one member and 9 to 12 another.
    assert_eq!(in_order[2].1, in_order[9].1);
    assert_ne!(in_order[9].1, in_order[10].1);
}
