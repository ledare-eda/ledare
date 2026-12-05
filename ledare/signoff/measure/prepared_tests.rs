// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! prepared.rs's tests, of measurements given by hand (`Fake`), whose
//! simulations are operating points of signoff_measure's current mirror
//! fed in its testbench, compiled on gf180mcuD: what a pool's results
//! couldn't give; the coefficients of the stress by cell, and a session's
//! read-back held to them; a plan held to its pool; a stage's plan and its
//! requests, the first and a later one, and each refusal by its words; the
//! last stage's refusal; and, on sky130A, a Monte Carlo population's
//! sessions of its seeds.

use std::cell::RefCell;
use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{ClassStress, DiffusionStress, EstimatePart};
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession, StressedModule,
    StressedSession, WorkflowState,
};
use quantity_rust_proto::ledare::Quantity;
use session_buffa_proto::ledare::sim::SessionRequest;
use sha2::{Digest, Sha256};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::condition_proto;
use signoff_readings::{Class, Condition, Raised};
use sim_compile::process::Process;
use simulation_rust_proto::ledare::Simulation as SimulatorConfig;
use spec_decode::results::{Results, SessionFiles, Unread};
use spec_runner::readback::Coefficients;

use super::{
    Cells, Fault, Measurement, Next, Simulation, Stage, Start, cells, check_read_back, last_stage,
    plan_stage, unread, validate, write_requests,
};
use crate::stage_testing::{Scratch, gf180, gf180_process, operating_point, runfile, write_result};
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

/// The SHA-256 of `bytes`, in hex, a request's digest.
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A stage of `fake` of the pool "pool" on gf180mcuD after `previous`,
/// reading its results in `results`, of `stages` stages.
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
        &gf180_process(),
        previous,
        &mut results,
        cells,
        stages,
    )
}

/// The first stage's plan of a measurement complete at once and one of a
/// workflow: each invocation's sessions, by its simulations, in their
/// order, its state the workflow's, and the invocations by their ids; one
/// request of each digest, the SHA-256 of its encoding, one simulation of
/// two measurements requested once (preparation.py's `plan_stage`).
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
    let digests: Vec<&String> = stage.requests.keys().collect();
    assert_eq!(digests.len(), 2);
    for (digest, bytes) in &stage.requests {
        assert_eq!(&sha256(bytes), digest);
        SessionRequest::decode_from_slice(bytes).expect("a request");
    }
    let first = &stage.plan.invocations;
    let (warm, hot) = (&first[0].sessions[0], &first[0].sessions[1]);
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    id: "a".to_string(),
                    state: MessageField::some(state(b"s0")),
                    sessions: vec![
                        session(&warm.digest, warm.shared),
                        session(&hot.digest, hot.shared),
                    ],
                    stages: 1,
                    ..Default::default()
                },
                PreparedInvocation {
                    id: "b".to_string(),
                    complete: true,
                    sessions: vec![session(&warm.digest, warm.shared)],
                    stages: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    );
    let mut both = vec![warm.digest.clone(), hot.digest.clone()];
    both.sort();
    assert_eq!(stage.requests.keys().cloned().collect::<Vec<_>>(), both);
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
    let new = stage.plan.invocations[0].sessions[0].clone();
    assert_eq!(stage.requests.keys().collect::<Vec<_>>(), [&new.digest]);
    assert_eq!(
        stage.plan,
        Preparation {
            identity: "pool".to_string(),
            invocations: vec![
                PreparedInvocation {
                    state: MessageField::some(state(b"s1")),
                    sessions: vec![session(&new.digest, new.shared)],
                    stages: 2,
                    ..waiting("d0", 1, false)
                },
                complete.clone(),
            ],
            seen_requests: vec!["d0".to_string(), "z".to_string()],
            seen_mismatch_requests: vec!["m".to_string()],
            combined: vec![combined],
            ..Default::default()
        }
    );

    // Its request one that a stage before requested, of its models: not
    // written again; one of the other models': written.
    let seen = Preparation {
        seen_requests: vec![new.digest.clone()],
        ..previous.clone()
    };
    let again = planned(
        &stepped(),
        Some(&seen),
        std::slice::from_ref(&results),
        &Cells(None),
        2,
    )
    .expect("the stage");
    assert_eq!(again.requests, BTreeMap::new());
    assert_eq!(again.plan.seen_requests, std::slice::from_ref(&new.digest));
    let other = Preparation {
        seen_requests: Vec::new(),
        seen_mismatch_requests: vec![new.digest.clone()],
        ..previous.clone()
    };
    let written = planned(
        &stepped(),
        Some(&other),
        std::slice::from_ref(&results),
        &Cells(None),
        2,
    )
    .expect("the stage");
    assert_eq!(written.requests.keys().collect::<Vec<_>>(), [&new.digest]);

    // Done: its state the last, complete, its sessions the last stage's.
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
    assert_eq!(done.requests, BTreeMap::new());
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
/// a measurement raised, the deck compiler refused, a result missing, and a
/// read-back of no coefficients or that doesn't hold, each as it was
/// raised.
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
    let unextracted = Simulation {
        fixture: compile::Fixture::default(),
        ..at(27.0)
    };
    assert_eq!(
        plan(&once(Ok(Start::Once(vec![unextracted]))), None, &none, 1),
        Err(Fault::Simulation(
            "a fixture without its testbench".to_string()
        ))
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

/// Each request written by its digest, the directory made; one that the
/// machine can't write, its OSError, naming the path.
#[test]
fn requests_written_by_their_digests() {
    let scratch = Scratch::new("write_requests");
    let directory = scratch.0.join("requests_0");
    let requests: BTreeMap<String, Vec<u8>> = [("d1", b"one".to_vec()), ("d2", b"two".to_vec())]
        .into_iter()
        .map(|(digest, bytes)| (digest.to_string(), bytes))
        .collect();
    assert_eq!(write_requests(&requests, &directory), Ok(()));
    let mut found: Vec<(String, Vec<u8>)> = std::fs::read_dir(&directory)
        .expect("the requests")
        .map(|entry| {
            let path = entry.expect("a request").path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(String::from)
                .expect("its name");
            (name, std::fs::read(&path).expect("its bytes"))
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("d1.binpb".to_string(), b"one".to_vec()),
            ("d2.binpb".to_string(), b"two".to_vec())
        ]
    );
    let file = scratch.0.join("a_file");
    std::fs::write(&file, b"").expect("a file");
    let Err(Fault::Io(words)) = write_requests(&requests, &file) else {
        panic!("a directory that is a file");
    };
    assert!(
        words.starts_with(&format!("{}: ", file.display())),
        "{words}"
    );
}

/// The last stage's refusal, in the planner's words (plan.py's
/// `--simulation-final`): of a measurement not complete, and of a request
/// written; a complete plan that wrote none passes.
#[test]
fn the_last_stage_plans_nothing_more() {
    let scratch = Scratch::new("last_stage");
    let complete = Preparation {
        invocations: vec![bare("a", true)],
        ..Default::default()
    };
    assert_eq!(last_stage(&complete, &scratch.0, "more"), Ok(()));
    let open = Preparation {
        invocations: vec![PreparedInvocation::default()],
        ..Default::default()
    };
    let refused = Err(Fault::Raised(Raised::new(Class::ValueError, "more")));
    assert_eq!(last_stage(&open, &scratch.0, "more"), refused);
    std::fs::write(scratch.0.join("r.binpb"), b"").expect("a request");
    assert_eq!(last_stage(&complete, &scratch.0, "more"), refused);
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
    }
}

/// The seeds that the deck of `request`, a request's bytes, simulates, by
/// its `setseed` lines, in their order.
fn seeds_of(request: &[u8]) -> Vec<u32> {
    let deck = SessionRequest::decode_from_slice(request)
        .expect("a request")
        .deck;
    deck.lines()
        .filter_map(|line| line.strip_prefix("setseed "))
        .map(|seed| seed.parse().expect("a seed"))
        .collect()
}

/// Replaces preparation_test.py's
/// `test_sky130_population_preserves_complete_seed_sessions`: two alike
/// measurements at sky130A's nominal condition and a population of twelve
/// Monte Carlo samples, planned in one stage, are what preparation.py's
/// catalog planned of them on main 1a0236c7b, recorded there (8c's merge
/// request says how): three requests, the alike measurements' one, of no
/// seed; each sample's session of its own seed, with the models that deal
/// mismatch, between 15 seams; samples 1 to 8 in a session of seeds 1 to 8
/// and samples 9 to 12 in one of seeds 9 to 16, whole, as sky130A's
/// simulator's configuration takes sessions of eight (`monte_carlo_session`).
#[test]
fn a_sky130_population_in_whole_sessions_of_its_seeds() {
    let sky130 = Process::new(
        Pdk::decode_from_slice(&runfile("SKY130A_DESCRIPTOR")).expect("the descriptor"),
        SimulatorConfig::decode_from_slice(&runfile("SKY130A_SIMULATION"))
            .expect("the simulator's configuration"),
    );
    assert_eq!(sky130.simulation.monte_carlo_session, 8);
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
        &sky130,
        None,
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        &mut unsafe { Results::new(Vec::new(), Vec::new(), &[]) },
        &Cells(None),
        1,
    )
    .expect("the stage");
    assert_eq!(stage.requests.len(), 3);
    let planned: BTreeMap<&str, &PreparedInvocation> = stage
        .plan
        .invocations
        .iter()
        .map(|invocation| (invocation.id.as_str(), invocation))
        .collect();
    // Each in the catalog's order: its seed, its session by its first
    // appearance, its models and its seams.
    let mut sessions: Vec<&str> = Vec::new();
    let found: Vec<(u32, usize, bool, usize)> = POPULATION
        .iter()
        .map(|id| {
            let [session] = &planned[id].sessions[..] else {
                panic!("{id}: one session");
            };
            if !sessions.contains(&session.digest.as_str()) {
                sessions.push(&session.digest);
            }
            let index = sessions
                .iter()
                .position(|digest| *digest == session.digest)
                .expect("its session");
            (
                session.seed,
                index,
                session.mismatch_models,
                session.seams.len(),
            )
        })
        .collect();
    let mut expected = vec![(0, 0, false, 0), (0, 0, false, 0)];
    expected.extend((1..=12).map(|k| (k, if k <= 8 { 1 } else { 2 }, true, 15)));
    assert_eq!(found, expected);
    assert_eq!(
        sessions
            .iter()
            .map(|digest| seeds_of(&stage.requests[*digest]))
            .collect::<Vec<_>>(),
        [
            Vec::new(),
            (1..=8).collect(),
            (9..=16).collect::<Vec<u32>>()
        ]
    );
}
