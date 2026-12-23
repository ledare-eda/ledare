// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! layout_pool.rs's tests: a planner's command line and its refusals, a
//! pool's identity of its inputs and its catalog, and how its logical
//! entries are grouped into stored ones.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{MessageField, MessageName};
use circuit::devices::PassiveKinds;
use circuit_rust_proto::ledare::{Device, Package, PdkCapacitor, PdkResistor, device, module};
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use preparation_rust_proto::ledare::spec::{PreparedInvocation, WorkflowState};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::condition_proto;
use signoff_measure::identity::PoolIdentity;
use signoff_measure::identity::pool_identity::Kind;
use signoff_prepared::{Fault, Measurement, Next, Simulation, Stage, Start, plan_stage};
use signoff_readings::{Class, Condition, Raised};
use spec_decode::stages::Stages;
use spec_fixtures::compile;
use spec_fixtures::conditions::ALL_PASSIVE_CORNERS;

use super::{
    Catalog, Entry, Flags, GROUPING, Measure, Measuring, Planning, Pooled, entries, stored_id,
};
use crate::em_plan::{self, Electromigration, conditions};
use crate::pools_testing::{
    Fixed, compiled, gf180_config_without, gf180_facts, gf180_without, given, lifetime,
};
use crate::testing::{fed, mirror};
use signoff_measure::transform::{Metering, held_devices};
use sim_compile::deck;

fn argv(given: &[&str]) -> Vec<String> {
    given.iter().map(|a| a.to_string()).collect()
}

/// A planner's command line, as simulation.bzl writes it, and what it
/// refuses in argparse's words: a flag it doesn't take, one given twice,
/// one that it needs missing, and a number that isn't one.
#[test]
fn a_planners_command_line() {
    let base = [
        "--block=//t:mirror",
        "--pdk=gf180mcuD",
        "--descriptor=d.binpb",
        "--facts=n.binpb",
        "--circuit=c.binpb",
        "--parameters-file=p.binpb",
        "--answers=a.binpb",
        "--simulation-plan-out=plan.binpb",
        "--simulation-simulations-out=simulations.binpb",
    ];
    let run = Planning::parse(&argv(&base), "answers", 2).expect("the run");
    assert_eq!(run.stages, 2);
    assert!(!run.last);
    assert_eq!(run.entries, None);
    assert_eq!(run.paths.spec, None);
    assert_eq!(run.paths.max_conditions, None);
    let mut more = base.to_vec();
    more.extend([
        "--spec-file=s.binpb",
        "--requirements-file=r.binpb",
        "--simulation-stage=2",
        "--simulation-stages=3",
        "--simulation-previous=stage_1_plan.binpb",
        "--simulation-compiled=compiled_0.binpb",
        "--simulation-compiled=compiled_1.binpb",
        "--simulation-simulations=simulations_0.binpb",
        "--simulation-simulations=simulations_1.binpb",
        "--simulation-results=ordinary=results_0",
        "--simulation-results=ordinary=results_1",
        "--simulation-results=mismatch=mismatch_0",
        "--max-conditions=2",
        "--simulation-final",
        "--simulation-entries-out=entries.binpb",
    ]);
    let run = Planning::parse(&argv(&more), "answers", 2).expect("the run");
    assert_eq!((run.stage, run.stages), (2, 3));
    assert!(run.last);
    let paths =
        |given: &[&str]| -> Vec<std::path::PathBuf> { given.iter().map(Into::into).collect() };
    assert_eq!(
        run.results,
        [
            ("ordinary".to_string(), "results_0".into()),
            ("ordinary".to_string(), "results_1".into()),
            ("mismatch".to_string(), "mismatch_0".into()),
        ]
    );
    assert_eq!(
        run.compiled,
        paths(&["compiled_0.binpb", "compiled_1.binpb"])
    );
    assert_eq!(
        run.stage_simulations,
        paths(&["simulations_0.binpb", "simulations_1.binpb"])
    );
    assert_eq!(run.paths.max_conditions, Some(2));
    assert_eq!(run.entries, Some("entries.binpb".into()));
    assert_eq!(run.paths.requirements, Some("r.binpb".into()));
    assert_eq!(run.paths.facts, std::path::PathBuf::from("n.binpb"));
    let refused = |extra: &[&str], answers: &str| {
        let mut given = base.to_vec();
        given.extend(extra);
        Planning::parse(&argv(&given), answers, 2).err()
    };
    assert_eq!(
        refused(&["--generator=m:f"], "answers"),
        Some("unrecognized arguments: --generator=m:f".to_string())
    );
    assert_eq!(
        refused(&["stray"], "answers"),
        Some("unrecognized arguments: stray".to_string())
    );
    // `--input-paths`, which simulation.bzl's `_pool` gave every planner
    // until step 8 of proposals/done/measurement_api.md, as any other.
    assert_eq!(
        refused(&["--input-paths"], "answers"),
        Some("unrecognized arguments: --input-paths".to_string())
    );
    assert_eq!(
        refused(&["--block=//t:other"], "answers"),
        Some("argument --block: given more than once".to_string())
    );
    assert_eq!(
        refused(&[], "pool-answers"),
        Some("unrecognized arguments: --answers=a.binpb".to_string())
    );
    assert_eq!(
        refused(&["--max-conditions=two"], "answers"),
        Some("argument --max-conditions: invalid int value: 'two'".to_string())
    );
    let without: Vec<&str> = base
        .iter()
        .copied()
        .filter(|a| !a.starts_with("--circuit"))
        .collect();
    assert_eq!(
        Planning::parse(&argv(&without), "answers", 2).err(),
        Some("the following arguments are required: --circuit".to_string())
    );
    assert_eq!(
        Flags::parse(&argv(&["--x"]), &[], &["x"]).map(|f| f.given("x")),
        Ok(true)
    );
}

/// A pool publishes its entries in its first round alone, which no previous
/// plan precedes: a planner given where to publish them at a later stage
/// refuses before it reads a file, as a round that is copied runs no planner
/// and would publish nothing; and a pool's measurements that publish
/// nothing of their entries, the hot carrier check's, refuse to.
#[test]
fn a_pool_publishes_its_entries_in_its_first_round_alone() {
    let given = [
        "--block=//t:mirror",
        "--pdk=gf180mcuD",
        "--descriptor=missing/d.binpb",
        "--facts=missing/n.binpb",
        "--circuit=missing/c.binpb",
        "--parameters-file=missing/p.binpb",
        "--answers=missing/a.binpb",
        "--simulation-plan-out=missing/plan.binpb",
        "--simulation-simulations-out=missing/simulations.binpb",
        "--simulation-entries-out=missing/entries.binpb",
        "--simulation-stage=1",
        "--simulation-previous=missing/stage_0_plan.binpb",
    ];
    let run = Planning::parse(&argv(&given), "answers", 2).expect("the run");
    // SAFETY: it reads no results.
    let refused = unsafe {
        super::planned(
            &run,
            Kind::ELECTROMIGRATION,
            DcTerminalsState::FULL_NAME,
            |_| unreachable!("no catalog of a refused run"),
            "exceeded",
        )
    };
    assert_eq!(
        refused,
        Err(Fault::Raised(Raised::new(
            Class::ValueError,
            "a pool publishes its entries in its first round, not at stage 1"
        )))
    );
    assert_eq!(
        em_plan::Electromigration {
            hooks: None,
            dut: (&mirror()).into(),
            metering: Metering::All,
        }
        .published(&Pooled::apart(Vec::new())),
        Ok(Default::default())
    );
}

/// The mirror's pool's logical entries, its DC state "rest" at each of
/// `conditions`, each a stored entry of its own.
fn apart(conditions: &[Condition]) -> Pooled {
    Pooled::apart(entries(
        conditions
            .iter()
            .map(|c| (c.clone(), vec![Measure::Terminals("rest".to_string())]))
            .collect(),
    ))
}

/// A condition of the mirror's use, at `passive_corner` and `vdd`.
fn at(passive_corner: &str, vdd: f64) -> Condition {
    Condition {
        corner: "typical".to_string(),
        passive_corner: passive_corner.to_string(),
        temperature_c: 125.0,
        supply_scale: vdd / 3.3,
        vdd,
        described: format!("{passive_corner} at {vdd}"),
    }
}

/// A pool's identity binds its every input: the pool's kind, its circuit
/// and its answers among them; and the catalog that its plan is of, the
/// grouping's version, how many of the use's conditions it plans
/// (`--max-conditions`), its logical entries in their order and the stored
/// entry of each, so that a plan of entries made the old way, or of another
/// logical catalog or other groups with the same stored entries' names, is
/// another pool's.
#[test]
fn a_pools_identity_of_its_inputs() {
    let mirror = given(None);
    let typical = [at("typical", 3.3), at("typical", 3.0)];
    let catalog = apart(&typical);
    let electromigration = mirror.identity(Kind::ELECTROMIGRATION, &catalog);
    assert_eq!(electromigration.len(), 64);
    assert_eq!(
        mirror.identity(Kind::ELECTROMIGRATION, &catalog),
        electromigration
    );
    assert_ne!(mirror.identity(Kind::SYMMETRY, &catalog), electromigration);
    let mut other = given(None);
    other.answers_bytes.push(0);
    assert_ne!(
        other.identity(Kind::ELECTROMIGRATION, &catalog),
        electromigration
    );
    let mut other = given(None);
    other.circuit_bytes.push(0);
    assert_ne!(
        other.identity(Kind::ELECTROMIGRATION, &catalog),
        electromigration
    );
    let mut other = given(None);
    other.block = "//t:other".to_string();
    assert_ne!(
        other.identity(Kind::ELECTROMIGRATION, &catalog),
        electromigration
    );
    // `--max-conditions`, which counts the use's conditions before they are
    // grouped, is of the identity.
    assert_ne!(
        given(Some(2)).identity(Kind::ELECTROMIGRATION, &catalog),
        electromigration
    );
    // So is the logical catalog, of the same stored entries' names: another
    // condition at the second stored entry, or the two in the other order.
    let changed = apart(&[at("typical", 3.3), at("fs", 3.0)]);
    assert_eq!(changed.ids(), catalog.ids());
    assert_ne!(
        mirror.identity(Kind::ELECTROMIGRATION, &changed),
        electromigration
    );
    let swapped = apart(&[at("typical", 3.0), at("typical", 3.3)]);
    assert_ne!(
        mirror.identity(Kind::ELECTROMIGRATION, &swapped),
        electromigration
    );
    // And the groups: of three logical entries whose stored ones are two
    // either way, the second or the third shares the first's.
    let three = [at("typical", 3.3), at("fs", 3.3), at("typical", 3.0)];
    let mut second = apart(&three);
    (second.of, second.stored) = (vec![0, 0, 1], vec![vec![0, 1], vec![2]]);
    let mut third = apart(&three);
    (third.of, third.stored) = (vec![0, 1, 0], vec![vec![0, 2], vec![1]]);
    assert_eq!(second.ids(), third.ids());
    assert_ne!(
        mirror.identity(Kind::ELECTROMIGRATION, &second),
        mirror.identity(Kind::ELECTROMIGRATION, &third)
    );
    // And the grouping's version: an identity of the same files and no
    // version, as the pools' identities were before the groups, is
    // another's.
    let before = signoff_measure::identity::digest(&PoolIdentity {
        kind: buffa::EnumValue::from(Kind::ELECTROMIGRATION),
        block: mirror.block.clone(),
        pdk: mirror.pdk_bytes.clone(),
        circuit: mirror.circuit_bytes.clone(),
        spec: None,
        parameters: mirror.parameters.clone(),
        requirements: None,
        answers: Some(mirror.answers_bytes.clone()),
        ..Default::default()
    });
    assert_ne!(mirror.identity(Kind::ELECTROMIGRATION, &apart(&[])), before);
    assert_eq!(GROUPING, 2);
}

/// Every condition of the use of the mirror's spec `hooks` on gf180mcuD,
/// held to its limits: each MOSFET corner with each passive corner, the
/// typical ones first, at each supply that the use states.
fn use_of(hooks: &Fixed) -> Vec<Condition> {
    let given = given(None);
    conditions(&given, Some(hooks), || given.tech()).expect("the conditions")
}

/// `hooks`, its testbench placing a resistor of the PDK's beside the
/// mirror, from its supply to ground.
fn with_resistor(mut hooks: Fixed) -> Fixed {
    let top = hooks.bench.top.clone();
    for found in &mut hooks.bench.modules {
        if found.name != top {
            continue;
        }
        let Some(module::Body::Netlist(netlist)) = &mut found.body else {
            panic!("a testbench of a netlist");
        };
        netlist.devices.push(Device {
            name: "R1".to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "vdd".to_string(),
                b: "gnd".to_string(),
                body: "gnd".to_string(),
                cell: "ppolyf_u_1k".to_string(),
                device_class: "poly_high".to_string(),
                width_nm: 1000,
                length_nm: 10000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    hooks
}

/// `hooks`, its testbench placing a capacitor of the PDK's beside the
/// mirror, from its supply to ground.
fn with_capacitor(mut hooks: Fixed) -> Fixed {
    let top = hooks.bench.top.clone();
    for found in &mut hooks.bench.modules {
        if found.name != top {
            continue;
        }
        let Some(module::Body::Netlist(netlist)) = &mut found.body else {
            panic!("a testbench of a netlist");
        };
        netlist.devices.push(Device {
            name: "C1".to_string(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "vdd".to_string(),
                b: "gnd".to_string(),
                cell: "cap_mim_2f0fF".to_string(),
                width_nm: 10_000,
                length_nm: 10_000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    hooks
}

/// What of a condition its group keeps the same: all but its passive
/// corner.
fn kept(condition: &Condition) -> (String, u64, u64, u64) {
    (
        condition.corner.clone(),
        condition.temperature_c.to_bits(),
        condition.supply_scale.to_bits(),
        condition.vdd.to_bits(),
    )
}

/// A pool of a bench that places no PDK passive, at a use of five passive
/// corners, stores one entry for them: of the mirror's DC state and
/// activity at the use's 25 conditions, 50 logical entries in today's order
/// and 10 stored ones, densely named, each the first of its group in the
/// use's order, at the typical passive corner, its group's logical entries
/// at each passive corner, at its own corner, temperature and supply.
#[test]
fn a_bench_without_a_pdk_passive_stores_one_entry_of_its_passive_corners() {
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let at = use_of(&hooks);
    assert_eq!(at.len(), 25);
    let pooled = em_plan::pooled(Some(&hooks), &mirror(), &at, &gf180_facts());
    assert_eq!(pooled.logical, em_plan::catalog(Some(&hooks), &at));
    assert_eq!((pooled.logical.len(), pooled.stored.len()), (50, 10));
    assert_eq!(pooled.ids(), (0..10).map(stored_id).collect::<Vec<_>>());
    let owns: Vec<String> = (0..10).map(|k| pooled.own(k).id.clone()).collect();
    let expected: Vec<String> = (0..10)
        .map(|k| format!("bench/{}", 10 * (k / 2) + k % 2))
        .collect();
    assert_eq!(owns, expected);
    for (k, members) in pooled.stored.iter().enumerate() {
        let own = pooled.own(k);
        let passives: Vec<&str> = members
            .iter()
            .map(|&i| pooled.logical[i].condition.passive_corner.as_str())
            .collect();
        assert_eq!(passives, ALL_PASSIVE_CORNERS, "stored entry {k}");
        assert!(members.windows(2).all(|pair| pair[0] < pair[1]));
        for &i in members {
            let entry = &pooled.logical[i];
            assert_eq!((pooled.of[i], pooled.own_of(i)), (k, members[0]));
            assert_eq!(entry.measure, own.measure);
            assert_eq!(kept(&entry.condition), kept(&own.condition));
        }
    }
}

/// A bench placing only PDK resistors or only PDK capacitors on gf180mcuD
/// groups passive corners that share effective library sections (5 -> 3 per
/// MOSFET corner: {tt}, {ll, lh}, {hh, hl} for resistors; {tt}, {ll, hl},
/// {hh, lh} for capacitors). A bench placing both a resistor and a capacitor,
/// a module of SPICE cards, or a PDK without per-kind groups stores an entry
/// for each logical entry.
#[test]
fn a_bench_with_a_pdk_passive_stores_an_entry_each() {
    let at = use_of(&Fixed::of(&["rest"], &["cycling"]));
    // Resistor-only on gf180mcuD: 30 stored entries (3 per corner * 2 benches),
    // grouping {ll, lh} and {hh, hl}, leaving {tt} singleton.
    let res_hooks = with_resistor(Fixed::of(&["rest"], &["cycling"]));
    let res_pooled = em_plan::pooled(Some(&res_hooks), &mirror(), &at, &gf180_facts());
    assert_eq!(
        (res_pooled.logical.len(), res_pooled.stored.len()),
        (50, 30)
    );
    let res_groups: BTreeSet<Vec<&str>> = res_pooled
        .stored
        .iter()
        .map(|members| {
            members
                .iter()
                .map(|&i| res_pooled.logical[i].condition.passive_corner.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        res_groups,
        BTreeSet::from([vec!["tt"], vec!["ll", "lh"], vec!["hh", "hl"]])
    );
    // Single DC state or single activity collapses 25 -> 15.
    for (states, activities) in [(&["rest"][..], &[][..]), (&[], &["cycling"])] {
        let hooks = with_resistor(Fixed::of(states, activities));
        let pooled = em_plan::pooled(Some(&hooks), &mirror(), &at, &gf180_facts());
        assert_eq!(pooled.stored.len(), 15, "{states:?} {activities:?}");
    }

    // Capacitor-only on gf180mcuD: 30 stored entries, grouping {ll, hl} and {hh, lh}.
    let cap_hooks = with_capacitor(Fixed::of(&["rest"], &["cycling"]));
    let cap_pooled = em_plan::pooled(Some(&cap_hooks), &mirror(), &at, &gf180_facts());
    assert_eq!(
        (cap_pooled.logical.len(), cap_pooled.stored.len()),
        (50, 30)
    );
    let cap_groups: BTreeSet<Vec<&str>> = cap_pooled
        .stored
        .iter()
        .map(|members| {
            members
                .iter()
                .map(|&i| cap_pooled.logical[i].condition.passive_corner.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        cap_groups,
        BTreeSet::from([vec!["tt"], vec!["ll", "hl"], vec!["hh", "lh"]])
    );

    // Both resistor and capacitor -> all 50 apart.
    let both_hooks = with_capacitor(with_resistor(Fixed::of(&["rest"], &["cycling"])));
    let both_pooled = em_plan::pooled(Some(&both_hooks), &mirror(), &at, &gf180_facts());
    assert_eq!(
        both_pooled,
        Pooled::apart(em_plan::catalog(Some(&both_hooks), &at))
    );

    // A module of SPICE cards instantiated in the testbench -> all 50 apart.
    let mut cards_hooks = Fixed::of(&["rest"], &["cycling"]);
    let top = cards_hooks.bench.top.clone();
    for m in &mut cards_hooks.bench.modules {
        if m.name == top
            && let Some(module::Body::Netlist(netlist)) = &mut m.body
        {
            netlist
                .instances
                .push(circuit_rust_proto::ledare::Instance {
                    name: "XEXT".to_string(),
                    module: "extracted_leaf".to_string(),
                    ..Default::default()
                });
        }
    }
    cards_hooks
        .bench
        .modules
        .push(circuit_rust_proto::ledare::Module {
            name: "extracted_leaf".to_string(),
            body: Some(module::Body::Cards(Box::default())),
            ..Default::default()
        });
    let cards_pooled = em_plan::pooled(Some(&cards_hooks), &mirror(), &at, &gf180_facts());
    assert_eq!(
        cards_pooled,
        Pooled::apart(em_plan::catalog(Some(&cards_hooks), &at))
    );

    // A PDK without per-kind groups (like sky130A) keeps resistor-only apart.
    let mut ungrouped_facts = gf180_facts();
    for corner in &mut ungrouped_facts.corners {
        corner.resistor_only_groups.clear();
        corner.capacitor_only_groups.clear();
    }
    let sky_like = em_plan::pooled(Some(&res_hooks), &mirror(), &at, &ungrouped_facts);
    assert_eq!(
        sky_like,
        Pooled::apart(em_plan::catalog(Some(&res_hooks), &at))
    );
}

/// Conditions that differ in their supply store an entry each, even where
/// their decks are the same, as the mirror's fixed sources make them: of a
/// use at three supplies, 150 logical entries and 30 stored ones, each
/// group at one supply; the first stored entries at two supplies compile to
/// one session.
#[test]
fn conditions_of_other_supplies_store_an_entry_each() {
    let mut hooks = Fixed::of(&["rest"], &["cycling"]);
    hooks.lifetime = Ok(lifetime(125.0, &[0.9, 1.0, 1.1]));
    let at = use_of(&hooks);
    assert_eq!(at.len(), 75);
    let dut = mirror();
    let pooled = em_plan::pooled(Some(&hooks), &dut, &at, &gf180_facts());
    assert_eq!((pooled.logical.len(), pooled.stored.len()), (150, 30));
    for members in &pooled.stored {
        let supplies: BTreeSet<u64> = members
            .iter()
            .map(|&i| pooled.logical[i].condition.supply_scale.to_bits())
            .collect();
        assert_eq!((members.len(), supplies.len()), (5, 1));
    }
    // The DC state's first two stored entries, at 0.9 and 1.0 of the
    // supply, compile to one session.
    let (first, second) = (pooled.own(0).clone(), pooled.own(2).clone());
    assert_eq!(first.measure, second.measure);
    assert_ne!(first.condition.supply_scale, second.condition.supply_scale);
    let both = Pooled::apart(vec![first, second]);
    let stage = first_stage(&both, hooks).expect("the stage");
    assert_eq!(stage.simulations.simulations.len(), 2);
    let output = compiled(&stage.simulations, gf180_config_without(&[]), gf180_facts())
        .expect("the stage compiled");
    let located = &output.compiled.simulations;
    assert_eq!(located.len(), 2);
    assert_eq!(located[0].member, located[1].member);
    assert_eq!(output.compiled.members.len(), 1);
}

/// A pool's planning of no stage before.
fn no_stages() -> Stages {
    // SAFETY: no results directory, so nothing to read.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// The first stage of `catalog`, of the mirror's spec `hooks`.
fn first_stage(catalog: &Pooled, hooks: Fixed) -> Result<Stage, Fault> {
    let dut = mirror();
    let measured = Electromigration {
        hooks: Some(Box::new(hooks)),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    plan_stage(
        &Catalog::new(catalog, &measured, DcTerminalsState::FULL_NAME),
        "pool",
        &[],
        None,
        &no_stages(),
        2,
        0,
    )
}

/// Why gf180mcuD's compile program, of its facts and its configuration
/// without the passive corners `missing` beside its MOSFET corner "tt",
/// refuses the first stage of `catalog`, of the mirror's spec `hooks`: of
/// each simulation that it refuses, its stored entry's own logical entry's
/// position and its words; none where it compiles the stage.
fn refused(catalog: &Pooled, hooks: Fixed, missing: &[&str]) -> BTreeSet<(usize, String)> {
    let stage = first_stage(catalog, hooks).expect("the first stage");
    match compiled(
        &stage.simulations,
        gf180_config_without(missing),
        gf180_without(missing),
    ) {
        Ok(_) => BTreeSet::new(),
        Err(batch_compile::BatchError::Compile(refusals)) => refusals
            .iter()
            .map(|found| {
                let (id, rest) = found.split_once(" simulation ").expect("its invocation");
                let (_, words) = rest.split_once(": ").expect("its words");
                let k: usize = id
                    .strip_prefix("bench/")
                    .and_then(|k| k.parse().ok())
                    .expect("a stored entry's id");
                (catalog.stored[k][0], words.to_string())
            })
            .collect(),
        Err(other) => panic!("the compile program's refusal of the stage: {other:?}"),
    }
}

/// Grouping reports nothing: where the PDK lacks a passive corner of a
/// group's conditions, gf180mcuD without "ll", or without "tt" and "ll",
/// beside its MOSFET corner "tt", that corner's logical entries form no
/// group, each its own stored entry, as each was, and its compile program
/// refuses the simulations of the same logical entries as it refuses of
/// them apart, in the same words, those of each entry whose condition the
/// PDK lacks: "ll" first at the second condition, "tt" at the first. The
/// other corners' entries group.
#[test]
fn grouping_reports_nothing_where_the_pdk_lacks_a_passive_corner() {
    let hooks = || Fixed::of(&["rest"], &["cycling"]);
    let at = use_of(&hooks());
    let dut = mirror();
    for (missing, first) in [(&["ll"][..], "ll"), (&["tt", "ll"], "tt")] {
        let pdk = gf180_without(missing);
        let grouped = em_plan::pooled(Some(&hooks()), &dut, &at, &pdk);
        let typical: Vec<usize> = (0..10).collect();
        let apart: Vec<Vec<usize>> = typical.iter().map(|&index| vec![index]).collect();
        assert_eq!(&grouped.stored[..10], &apart[..], "{missing:?}");
        assert_eq!(grouped.stored.len(), 10 + 4 * 2, "{missing:?}");
        let found = refused(&grouped, hooks(), missing);
        let before = refused(&Pooled::apart(grouped.logical.clone()), hooks(), missing);
        assert_eq!(found, before, "{missing:?}");
        let Some((_, words)) = found.first() else {
            panic!("the compile program's refusal of {missing:?}");
        };
        assert!(
            words.starts_with(&format!(
                "gf180mcuD has no passive corner '{first}' with its corner tt; it has "
            )),
            "{words}"
        );
        assert!(
            found
                .iter()
                .all(|(_, words)| missing.iter().any(|corner| words
                    .starts_with(&format!("gf180mcuD has no passive corner '{corner}'")))),
            "{found:?}"
        );
    }
    // A condition of a passive corner that no PDK has forms no group of its
    // corner either, and the compile program refuses it in the same words
    // as apart.
    let mut odd = at.clone();
    odd[1].passive_corner = "xx".to_string();
    let pdk = gf180_facts();
    let grouped = em_plan::pooled(Some(&hooks()), &dut, &odd, &pdk);
    assert_eq!(grouped.stored.len(), 10 + 4 * 2);
    let found = refused(&grouped, hooks(), &[]);
    assert_eq!(
        found,
        refused(&Pooled::apart(grouped.logical.clone()), hooks(), &[])
    );
    assert!(
        !found.is_empty()
            && found
                .iter()
                .all(|(_, words)| words.contains("no passive corner 'xx'")),
        "{found:?}"
    );
    // Even when every condition in the use is held to the PDK, a corner that
    // lacks `"tt"` cannot substitute typical passive sections, so its entries
    // form no group and each fails at compile time in the same words as apart.
    let no_tt_use: Vec<Condition> = at
        .iter()
        .filter(|c| c.corner == "tt" && c.passive_corner != "tt")
        .cloned()
        .collect();
    assert_eq!(no_tt_use.len(), 4);
    let no_tt_pdk = gf180_without(&["tt"]);
    let no_tt_grouped = em_plan::pooled(Some(&hooks()), &dut, &no_tt_use, &no_tt_pdk);
    assert_eq!(
        no_tt_grouped,
        Pooled::apart(em_plan::catalog(Some(&hooks()), &no_tt_use))
    );
    let no_tt_res = with_resistor(hooks());
    let no_tt_res_grouped = em_plan::pooled(Some(&no_tt_res), &dut, &no_tt_use, &no_tt_pdk);
    assert_eq!(
        no_tt_res_grouped,
        Pooled::apart(em_plan::catalog(Some(&no_tt_res), &no_tt_use))
    );
}

/// A pool's measurement that submits the package `bench` at its entry's
/// condition, in one stage or, of a DC state, in two.
struct Submitting(Package);

impl Submitting {
    fn simulations(&self, entry: &Entry) -> Vec<Simulation> {
        vec![Simulation {
            fixture: compile::Fixture {
                testbench: MessageField::some(self.0.clone()),
                ..Default::default()
            },
            condition: condition_proto(&entry.condition),
            plan: compile::Simulation::default(),
            deals: false,
        }]
    }
}

impl Measuring for Submitting {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault> {
        Ok(Start::Step {
            simulations: self.simulations(entry),
            state: Vec::new(),
        })
    }

    fn advance(
        &self,
        entry: &Entry,
        _: &WorkflowState,
        _: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        Ok(Next::Step {
            simulations: self.simulations(entry),
            state: Vec::new(),
        })
    }
}

/// A stage of a group's stored entry that would submit a package that
/// places a PDK passive is refused, the first and a later one alike, in
/// words that name its own logical entry, as its conditions would then
/// simulate apart; a stored entry of one logical entry submits it.
#[test]
fn a_groups_stage_that_places_a_pdk_passive_is_refused() {
    let hooks = Fixed::of(&["rest"], &[]);
    let at = use_of(&hooks);
    let logical = em_plan::catalog(Some(&hooks), &at[..2]);
    let grouped = Pooled {
        logical: logical.clone(),
        of: vec![0, 0],
        stored: vec![vec![0, 1]],
        kinds: vec![PassiveKinds::NONE],
    };
    let placing = Submitting(with_resistor(Fixed::of(&["rest"], &[])).bench);
    let catalog = Catalog::new(&grouped, &placing, "");
    let words = "bench/0: a stage of its group places a PDK passive kind its group doesn't allow, \
                 so that its conditions, which differ only in their passive corner, would simulate \
                 apart";
    assert_eq!(
        catalog.start("bench/0"),
        Err(Fault::Raised(Raised::new(Class::ValueError, words)))
    );
    assert_eq!(
        catalog.advance("bench/0", &WorkflowState::default(), Vec::new()),
        Err(Fault::Raised(Raised::new(Class::ValueError, words)))
    );
    let apart = Pooled::apart(logical.clone());
    assert!(Catalog::new(&apart, &placing, "").start("bench/1").is_ok());
    let free = Submitting(hooks.bench.clone());
    assert!(Catalog::new(&grouped, &free, "").start("bench/0").is_ok());

    // A resistor-only group allows passive-free and resistor-only stages,
    // and refuses a stage that introduces a PDK capacitor.
    let res_grouped = Pooled {
        logical,
        of: vec![0, 0],
        stored: vec![vec![0, 1]],
        kinds: vec![PassiveKinds {
            resistors: true,
            capacitors: false,
        }],
    };
    assert!(
        Catalog::new(&res_grouped, &free, "")
            .start("bench/0")
            .is_ok()
    );
    assert!(
        Catalog::new(&res_grouped, &placing, "")
            .start("bench/0")
            .is_ok()
    );
    let placing_cap = Submitting(with_capacitor(Fixed::of(&["rest"], &[])).bench);
    assert_eq!(
        Catalog::new(&res_grouped, &placing_cap, "").advance(
            "bench/0",
            &WorkflowState::default(),
            Vec::new()
        ),
        Err(Fault::Raised(Raised::new(Class::ValueError, words)))
    );
}

/// What the compile program and the readings rely on of a group: its
/// logical entries, each planned apart, compile to its stored entry's
/// members, the same request and what it reads back of the stress, of the
/// DC state's first stage and the activity's one; and the stored entries'
/// members are every member of the logical entries'.
#[test]
fn a_groups_logical_entries_compile_to_its_stored_entrys_sessions() {
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let at = use_of(&hooks);
    let dut = mirror();
    let pdk = gf180_facts();
    let pooled = em_plan::pooled(Some(&hooks), &dut, &at, &pdk);
    let apart = Pooled::apart(pooled.logical.clone());
    let stage = first_stage(&apart, hooks).expect("the stage");
    let output = compiled(&stage.simulations, gf180_config_without(&[]), gf180_facts())
        .expect("the stage compiled");
    let members = |invocation: &PreparedInvocation| -> Vec<String> {
        invocation
            .history
            .last()
            .expect("its stage")
            .simulations
            .iter()
            .map(|&at| {
                let located = &output.compiled.simulations[at as usize];
                output.compiled.members[located.member as usize].key.clone()
            })
            .collect()
    };
    let by_id: BTreeMap<&str, _> = stage
        .plan
        .invocations
        .iter()
        .map(|found| (found.id.as_str(), found))
        .collect();
    let of = |index: usize| by_id[stored_id(index).as_str()];
    let mut stored = BTreeSet::new();
    for group in &pooled.stored {
        let own = of(group[0]);
        stored.extend(members(own));
        for &index in &group[1..] {
            let found = of(index);
            assert_eq!(
                (members(found), &found.state),
                (members(own), &own.state),
                "{}",
                pooled.logical[index].id
            );
        }
    }
    let every: BTreeSet<String> = output
        .compiled
        .members
        .iter()
        .map(|member| member.key.clone())
        .collect();
    assert_eq!(stored, every);
    assert_eq!(every.len(), 10);

    // Same invariant for resistor-only and capacitor-only benches on gf180mcuD:
    // each grouped stored entry's logical entries compile to identical session
    // members (30 unique members across 50 logical entries).
    for kind_hooks in [
        with_resistor(Fixed::of(&["rest"], &["cycling"])),
        with_capacitor(Fixed::of(&["rest"], &["cycling"])),
    ] {
        let kind_pooled = em_plan::pooled(Some(&kind_hooks), &dut, &at, &pdk);
        let kind_apart = Pooled::apart(kind_pooled.logical.clone());
        let kind_stage = first_stage(&kind_apart, kind_hooks).expect("the stage");
        let kind_output = compiled(
            &kind_stage.simulations,
            gf180_config_without(&[]),
            gf180_facts(),
        )
        .expect("the stage compiled");
        let kind_members = |invocation: &PreparedInvocation| -> Vec<String> {
            invocation
                .history
                .last()
                .expect("its stage")
                .simulations
                .iter()
                .map(|&at| {
                    let located = &kind_output.compiled.simulations[at as usize];
                    kind_output.compiled.members[located.member as usize]
                        .key
                        .clone()
                })
                .collect()
        };
        let kind_by_id: BTreeMap<&str, _> = kind_stage
            .plan
            .invocations
            .iter()
            .map(|found| (found.id.as_str(), found))
            .collect();
        let kind_of = |index: usize| kind_by_id[stored_id(index).as_str()];
        let mut kind_stored = BTreeSet::new();
        for group in &kind_pooled.stored {
            let own = kind_of(group[0]);
            kind_stored.extend(kind_members(own));
            for &index in &group[1..] {
                let found = kind_of(index);
                assert_eq!(
                    (kind_members(found), &found.state),
                    (kind_members(own), &own.state),
                    "{}",
                    kind_pooled.logical[index].id
                );
            }
        }
        let kind_every: BTreeSet<String> = kind_output
            .compiled
            .members
            .iter()
            .map(|member| member.key.clone())
            .collect();
        assert_eq!(kind_stored, kind_every);
        assert_eq!(kind_every.len(), 30);
    }
}

/// Every stage's plan is bound to the catalog that made it: a stage after
/// a plan made the old way, of the pool's identity before its entries were
/// grouped, or of another logical catalog of the same stored entries'
/// names, of the mirror's grouped pool, is refused where it binds that
/// plan, as another pool's; after its own, it plans its second stage.
#[test]
fn a_plan_of_another_catalog_is_refused_at_every_stage() {
    let hooks = Fixed::of(&["rest"], &[]);
    let at = use_of(&hooks);
    let dut = mirror();
    let given = given(None);
    let pooled = em_plan::pooled(Some(&hooks), &dut, &at, &given.facts);
    let mut other = pooled.clone();
    other.logical[1].condition.passive_corner = "lh".to_string();
    assert_eq!(other.ids(), pooled.ids());
    let ungrouped = signoff_measure::identity::digest(&PoolIdentity {
        kind: buffa::EnumValue::from(Kind::ELECTROMIGRATION),
        block: given.block.clone(),
        pdk: given.pdk_bytes.clone(),
        circuit: given.circuit_bytes.clone(),
        spec: None,
        parameters: given.parameters.clone(),
        requirements: None,
        answers: Some(given.answers_bytes.clone()),
        ..Default::default()
    });
    let identity = given.identity(Kind::ELECTROMIGRATION, &pooled);
    let measured = Electromigration {
        hooks: Some(Box::new(hooks)),
        dut: (&dut).into(),
        metering: Metering::All,
    };
    let catalog = Catalog::new(&pooled, &measured, DcTerminalsState::FULL_NAME);
    let stage =
        |identity: &str, previous: Option<&preparation_rust_proto::ledare::spec::Preparation>| {
            plan_stage(
                &catalog,
                identity,
                &[],
                previous,
                &no_stages(),
                2,
                u32::from(previous.is_some()),
            )
        };
    for made in [ungrouped, given.identity(Kind::ELECTROMIGRATION, &other)] {
        assert_ne!(made, identity);
        let first = stage(&made, None).expect("its first stage").plan;
        assert_eq!(
            stage(&identity, Some(&first)).err(),
            Some(Fault::Raised(Raised::new(
                Class::ValueError,
                "prepared measurements belong to another circuit or population"
            )))
        );
    }
    // After its own, it binds the plan and reads its first stage through
    // its index, which isn't given: a stage that doesn't read, in the
    // words of the decoder that the readers replaced.
    let first = stage(&identity, None).expect("its first stage").plan;
    assert_eq!(first.invocations.len(), 5);
    assert_eq!(
        stage(&identity, Some(&first)).err(),
        Some(Fault::Raised(Raised::new(
            Class::DecodeError,
            "Error parsing message with type 'ledare.sim.SessionResult'"
        )))
    );
}

/// What a group relies on of a DC state's second stage, whose package the
/// grouping can't build before the first stage's results: the devices that
/// `held_devices` places are copies of the block's, each held by ideal
/// sources, so that its package places a PDK passive only where the first
/// stage's testbench does, by the deck compiler's own test: of the mirror,
/// neither; of the mirror with a resistor of the PDK's, both; and of a
/// testbench that places one beside the block, the testbench alone.
#[test]
fn a_dc_states_second_stage_places_a_pdk_passive_only_where_its_first_does() {
    let point = crate::testing::analysis(
        "op",
        &[
            ("v(iin)", &[0.75]),
            ("v(iout)", &[1.65]),
            ("v(vdd)", &[3.3]),
        ],
    );
    let placed = |dut: &Package, bench: &Package| {
        let held = held_devices(bench, dut, &point).expect("the held devices");
        (
            deck::pdk_passive_kinds(bench),
            deck::pdk_passive_kinds(&held),
        )
    };
    let dut = mirror();
    assert_eq!(
        placed(&dut, &fed(&dut)),
        (PassiveKinds::NONE, PassiveKinds::NONE)
    );
    let mut resistive = mirror();
    let Some(module::Body::Netlist(netlist)) = &mut resistive.modules[0].body else {
        panic!("the mirror's netlist");
    };
    netlist.devices.push(Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "iout".to_string(),
            b: "vss".to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 10000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    });
    let res_only = PassiveKinds {
        resistors: true,
        capacitors: false,
    };
    assert_eq!(placed(&resistive, &fed(&resistive)), (res_only, res_only));
    let beside = with_resistor(Fixed::of(&["rest"], &[])).bench;
    assert_eq!(placed(&dut, &beside), (res_only, PassiveKinds::NONE));
}

/// `--circuit-only` is parsed by `Planning::parse` and included in
/// `Given::identity`, so a layout pool plan and a circuit-only pool plan never
/// share an identity.
#[test]
fn circuit_only_flag_distinguishes_pool_identity() {
    let base: Vec<String> = [
        "--block=//t:mirror",
        "--pdk=gf180mcuD",
        "--descriptor=d.binpb",
        "--facts=f.binpb",
        "--circuit=c.binpb",
        "--parameters-file=p.binpb",
        "--answers=a.binpb",
        "--simulation-plan-out=plan.binpb",
        "--simulation-simulations-out=sims.binpb",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert!(
        !Planning::parse(&base, "answers", 2)
            .expect("base")
            .paths
            .circuit_only
    );
    let mut with_flag = base;
    with_flag.push("--circuit-only".to_string());
    assert!(
        Planning::parse(&with_flag, "answers", 2)
            .expect("circuit-only")
            .paths
            .circuit_only
    );

    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let at = use_of(&hooks);
    let mut layout_given = given(Some(1));
    let pooled = em_plan::pooled(
        Some(&hooks),
        &layout_given.circuit,
        &at[..1],
        &layout_given.facts,
    );
    let layout_id = layout_given.identity(Kind::ELECTROMIGRATION, &pooled);
    layout_given.circuit_only = true;
    let circuit_id = layout_given.identity(Kind::ELECTROMIGRATION, &pooled);
    assert_ne!(layout_id, circuit_id);
}
