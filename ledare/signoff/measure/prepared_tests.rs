// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! prepared.rs's tests, of measurements given by hand (`Fake`), whose
//! simulations are operating points of signoff_measure's current mirror
//! fed in its testbench, on gf180mcuD, their stages written as the PDK's
//! programs would write them (stages_testing.rs): what a pool's results
//! couldn't give; a session's read-back held to what its netlist states; a
//! plan held to its pool; a stage's plan and its simulations, the
//! first and a later one, and each refusal by its words; the last stage's
//! refusal; and, on sky130A, a Monte Carlo population's simulations, which
//! the ngspice simulator's compile program groups into sessions of its
//! seeds.

use std::cell::RefCell;
use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, Simulated, WorkflowState,
};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::condition_proto;
use signoff_readings::{Class, Condition, Raised};
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulatorConfig;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_decode::results::Unread;
use spec_decode::stages::Stages;
use stages_testing::{Failing, Plot, Pool, Session as Made, problems};

use super::{
    Fault, Measurement, Next, Simulation, Stage, Start, check_read_back, failure_of, last_stage,
    plan_stage, unread, validate, write_simulations,
};
use crate::stage_testing::{Scratch, runfile};
use crate::testing::{bench, dc, fed, mirror, package, vsource};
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

/// A pool of no stage, of a plan that simulated nothing.
fn no_stages() -> Stages {
    // SAFETY: no directory, which nothing writes.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// The mirror's operating point, `v(iin)` 0.7 V and `v(iout)` 1.65 V.
fn mirror_point() -> Plot {
    Plot::real("op", &[("v(iin)", &[0.7]), ("v(iout)", &[1.65])])
}

/// A pool of one stage of one simulation, the mirror's operating point at
/// 27 °C (`at`), simulated in `session`, in `scratch`'s directory `name`.
fn pool_of(scratch: &Scratch, name: &str, session: Made) -> Pool {
    let simulation = at(27.0);
    let mut pool = Pool::new(&scratch.0.join(name));
    let mut file = super::Simulations::new(&[]);
    file.add("a", 0, &simulation);
    pool.stage(file.file(), vec![session]);
    pool
}

/// Replaces preparation_test.py's `check_read_back` cases, of a session of
/// the pool: one that reads nothing back passes; one whose read-back
/// couldn't be read, or found that its simulator simulated otherwise than
/// its netlist states, is refused naming the invocation and the session, by
/// its member's key, in the runner's words.
#[test]
fn a_sessions_read_back_held_to_the_estimate() {
    let scratch = Scratch::new("read_back_held");
    let held = |name: &str, session: Made| {
        let pool = pool_of(&scratch, name, session);
        let stages = pool.stages();
        let simulated = stages.simulated(0, 0).expect("placed");
        let session = stages
            .session(simulated.member, false)
            .expect("its session");
        check_read_back(&simulated, &session, "bench/0")
    };
    assert_eq!(held("unread", Made::of(vec![mirror_point()])), Ok(()));
    assert_eq!(
        held(
            "held",
            Made {
                whole: Some(Default::default()),
                seeded: Some(Default::default()),
                ..Made::of(vec![mirror_point()])
            }
        ),
        Ok(())
    );
    assert_eq!(
        held(
            "unreadable",
            Made {
                whole: Some(Default::default()),
                seeded: Some(result_rust_proto::ledare::sim::Record {
                    unread: "stress_0.show: no instance".to_string(),
                    ..Default::default()
                }),
                ..Made::of(vec![mirror_point()])
            }
        ),
        Err(Fault::Readback(
            "bench/0: session k0_0: stress_0.show: no instance".to_string()
        ))
    );
    assert_eq!(
        held(
            "otherwise",
            Made {
                whole: Some(problems(&["ngspice built 0 BSIM4 instances"])),
                seeded: Some(problems(&["seed 0: m.x0"])),
                ..Made::of(vec![mirror_point()])
            }
        ),
        Err(Fault::Readback(
            "bench/0: session k0_0: ngspice didn't simulate Ledare's estimate of each finger's \
             stress as its netlist states it: ngspice built 0 BSIM4 instances (and 1 more)"
                .to_string()
        ))
    );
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

/// A stage of `fake` of the pool "pool" after `previous`, whose
/// simulations `read` places, of `stages` stages, its number 0 of the first
/// and 1 of one after a previous plan.
fn planned(
    fake: &Fake,
    previous: Option<&Preparation>,
    read: &Stages,
    stages: u32,
) -> Result<Stage, Fault> {
    plan_stage(
        fake,
        "pool",
        &[],
        previous,
        read,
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
    let stage = planned(&fake, None, &no_stages(), 2).expect("the stage");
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

/// The invocation `a` after its first stage, at `stages`, of one
/// simulation, the stage's first.
fn waiting(stages: u32) -> PreparedInvocation {
    PreparedInvocation {
        id: "a".to_string(),
        state: MessageField::some(state(b"s0")),
        history: vec![simulated(0, &[0])],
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

/// A pool of the mirror's operating point, its first stage's one
/// simulation's, as `waiting`'s invocation simulated it, its session of
/// `session`, in `scratch`'s directory `name`.
fn point_in(scratch: &Scratch, name: &str, session: Made) -> Stages {
    pool_of(scratch, name, session).stages()
}

/// A stage after the first, of a previous plan: the workflow advanced from
/// its state and its last stage's analyses, as its history places them, its
/// history given the stage; a complete invocation copied; and a workflow
/// done, complete, its state the last, of no simulation.
#[test]
fn a_later_stage_keeps_what_the_earlier_ones_did() {
    let scratch = Scratch::new("later_stage");
    let results = point_in(&scratch, "results", Made::of(vec![mirror_point()]));
    let complete = PreparedInvocation {
        history: vec![simulated(0, &[9])],
        ..bare("b", true)
    };
    let previous = Preparation {
        identity: "pool".to_string(),
        invocations: vec![complete.clone(), waiting(1)],
        ..Default::default()
    };
    let stepped = || {
        two(Ok(Next::Step {
            simulations: vec![at(27.0)],
            state: b"s1".to_vec(),
        }))
    };
    let fake = stepped();
    let stage = planned(&fake, Some(&previous), &results, 2).expect("the stage");
    let advanced = fake.advanced.into_inner();
    assert_eq!(advanced.len(), 1);
    assert_eq!(
        (advanced[0].0.as_str(), &advanced[0].1),
        ("a", &state(b"s0"))
    );
    let [session] = advanced[0].2.as_slice() else {
        panic!("one session");
    };
    assert_eq!(session[0].names(), ["v(iin)", "v(iout)"]);
    assert_eq!(session[0].scalar_v("iin", &[]), Ok(0.7));
    assert_eq!(session[0].scalar_v("iout", &[]), Ok(1.65));
    let advanced = PreparedInvocation {
        state: MessageField::some(state(b"s1")),
        stages: 2,
        history: vec![simulated(0, &[0]), simulated(1, &[0])],
        ..waiting(1)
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
        &results,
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
                ..waiting(1)
            },
            complete,
        ]
    );
}

/// An entry of several stages whose stage's simulation failed, as its
/// session records it, is marked failed and complete, its history and its
/// state kept, and isn't advanced, as the runner ends a call; the pool's
/// last stage accepts it and still refuses an entry that isn't finished;
/// and a later stage copies it as it was (proposals/done/looks.md, step 11).
#[test]
fn an_entry_whose_stage_failed_is_marked_failed_and_not_advanced() {
    let scratch = Scratch::new("failed_stage");
    let words = "doAnalyses: OP:  Iteration limit reached; gmin stepping failed";
    let failing = point_in(
        &scratch,
        "failing",
        Made {
            failed: vec![Failing::aborted(0, words)],
            ..Made::of(vec![mirror_point()])
        },
    );
    assert_eq!(
        failure_of(&waiting(1), &failing),
        Ok(Some(format!("session k0_0: {words}")))
    );
    let complete = PreparedInvocation {
        history: vec![simulated(0, &[9])],
        ..bare("b", true)
    };
    let previous = Preparation {
        identity: "pool".to_string(),
        invocations: vec![complete.clone(), waiting(1)],
        ..Default::default()
    };
    let stepped = || {
        two(Ok(Next::Step {
            simulations: vec![at(27.0)],
            state: b"s1".to_vec(),
        }))
    };
    let fake = stepped();
    let stage = planned(&fake, Some(&previous), &failing, 2).expect("the stage");
    assert!(
        fake.advanced.borrow().is_empty(),
        "its measurement isn't asked"
    );
    let failed = PreparedInvocation {
        failed: true,
        complete: true,
        ..waiting(1)
    };
    assert_eq!(stage.plan.invocations, [failed.clone(), complete.clone()]);
    assert_eq!(stage.simulations, StageSimulations::default());
    assert_eq!(last_stage(&stage, "exceeded"), Ok(()));
    // Of a stage that completed, the entry advances, and the last stage
    // refuses it, unfinished.
    let completed = point_in(&scratch, "completed", Made::of(vec![mirror_point()]));
    assert_eq!(failure_of(&waiting(1), &completed), Ok(None));
    let unfinished = planned(&stepped(), Some(&previous), &completed, 2).expect("the stage");
    assert!(last_stage(&unfinished, "exceeded").is_err());
    // A later stage copies the entry that ended failed as it was.
    let later = planned(&stepped(), Some(&stage.plan), &failing, 2).expect("the stage");
    assert_eq!(later.plan.invocations, [failed, complete]);
}

/// What preparation.py's `plan_stage` refused, in its words: a pool of no
/// stage; a measurement of more stages than the pool has; a previous plan
/// of another pool, or of other measurements; a measurement that would
/// plan past its stages; and a step of no simulation, first or later. What
/// a measurement raised, a result missing, and a read-back that doesn't
/// hold, each as it was raised. A simulation that doesn't compile is the
/// PDK's compile program's to refuse.
#[test]
fn a_stage_refuses_what_its_pool_cant_plan() {
    let scratch = Scratch::new("refusals");
    let results = point_in(&scratch, "results", Made::of(vec![mirror_point()]));
    let refused = |words: &str| Err(Fault::Raised(Raised::new(Class::ValueError, words)));
    let stepped = || {
        two(Ok(Next::Step {
            simulations: vec![at(27.0)],
            state: b"s1".to_vec(),
        }))
    };
    let plan = |fake: &Fake, previous: Option<&Preparation>, stages: u32| {
        planned(fake, previous, &results, stages).map(|_| ())
    };
    assert_eq!(plan(&stepped(), None, 0), refused("invalid stage capacity"));
    assert_eq!(
        plan(&stepped(), None, 1),
        refused("a requires 2 stages; BUILD allocates 1")
    );
    let of = |invocations: Vec<PreparedInvocation>| Preparation {
        identity: "pool".to_string(),
        invocations,
        ..Default::default()
    };
    let other = Preparation {
        identity: "other".to_string(),
        ..of(vec![bare("b", true), waiting(1)])
    };
    assert_eq!(
        plan(&stepped(), Some(&other), 2),
        refused("prepared measurements belong to another circuit or population")
    );
    assert_eq!(
        plan(&stepped(), Some(&of(vec![bare("b", true)])), 2),
        refused("prepared measurements have incomplete or duplicate invocation coverage")
    );
    let spent = of(vec![bare("b", true), waiting(2)]);
    assert_eq!(
        plan(&stepped(), Some(&spent), 2),
        refused("a exceeded its 2 stage budget")
    );
    let empty = two(Ok(Next::Step {
        simulations: Vec::new(),
        state: b"s1".to_vec(),
    }));
    let waited = of(vec![bare("b", true), waiting(1)]);
    assert_eq!(
        plan(&empty, Some(&waited), 2),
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
        plan(&once(Ok(Start::Once(Vec::new()))), None, 1),
        refused("a: a measurement step must request simulations")
    );
    let raised = Fault::Reported("the check's words".to_string());
    assert_eq!(
        plan(&once(Err(raised.clone())), None, 1),
        Err(raised.clone())
    );
    assert_eq!(
        plan(&two(Err(raised.clone())), Some(&waited), 2),
        Err(raised)
    );
    // Its result missing, as `data_of` reads it.
    let mut absent = pool_of(&scratch, "absent", Made::of(vec![mirror_point()]));
    absent.compiled_mut()[0].members[0].session = "d9".to_string();
    assert_eq!(
        planned(&stepped(), Some(&waited), &absent.stages(), 2).map(|_| ()),
        refused("missing simulation result k0_0")
    );
    // A session whose read-back found its netlist simulated otherwise: the
    // read-back's, as it was raised, naming the invocation and the session.
    let shown = point_in(
        &scratch,
        "shown",
        Made {
            whole: Some(Default::default()),
            seeded: Some(problems(&["seed 0: m.x0"])),
            ..Made::of(vec![mirror_point()])
        },
    );
    assert_eq!(
        planned(&stepped(), Some(&waited), &shown, 2).map(|_| ()),
        Err(Fault::Readback(
            "a: session k0_0: ngspice didn't simulate Ledare's estimate of each finger's stress \
             as its netlist states it: seed 0: m.x0"
                .to_string()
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
    let stage = plan_stage(&fake, "pool", &[], None, &no_stages(), 1, 0).expect("the stage");
    assert_eq!(stage.simulations.simulations.len(), 14);
    let simulation = SimulatorConfig::decode_from_slice(&runfile("SKY130A_SIMULATION"))
        .expect("the configuration");
    assert_eq!(simulation.monte_carlo_session, 8);
    let config = batch_compile::PdkConfig {
        pdk: Pdk::decode_from_slice(&runfile("SKY130A_DESCRIPTOR")).expect("the descriptor"),
        simulation,
        cards: CardFormat::decode_from_slice(&runfile("SKY130A_SPICE_CARD_FORMAT"))
            .expect("the cards' facts"),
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
                (
                    located.seed,
                    index,
                    member.set.clone(),
                    member.seeds.clone(),
                ),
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
        let seeds: Vec<u32> = if k <= 8 {
            (1..=8).collect()
        } else {
            (9..=16).collect()
        };
        let index = in_order[(k + 1) as usize].1;
        (k, index, "mismatch".to_string(), seeds)
    };
    expected.extend((1..=12).map(chunk));
    assert_eq!(in_order, expected);
    // Samples 1 to 8 one member and 9 to 12 another.
    assert_eq!(in_order[2].1, in_order[9].1);
    assert_ne!(in_order[9].1, in_order[10].1);
}
