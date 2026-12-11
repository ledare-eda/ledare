// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A test's query's calls as the planner makes them (calls.rs): chosen by
//! where, each branch of a sum by its own axes, by measure and by seeds,
//! each by its place in its test's full list of conditions, and of a subset
//! after layout the subset's alone; a query's calls that simulates, every
//! condition of its conditions, as its own pool's planner names them; and
//! what a first planning round shows of a query's terms, its window and the
//! kinds of analysis that its calls run, and of the look's own pool's
//! sessions (round.rs).

use index_rust_proto::ledare::sim::{Compiled, Located, Member};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_format::model::{Bench, Look};
use spec_format::{Formulas, read_look, read_spec};
use spec_runner::compile::{Analysis, Simulation, analysis};

use crate::calls::{Chosen, Read, chosen_calls};
use crate::round::{Round, held, listing, sessions};
use crate::terms::{Axis, Window};
use crate::tests::{messages, pdk};
use crate::{Lowered, Pool};

const SPEC: &str = r#"spec(
    no_dc_state = "a fixture",
    no_activity = "a fixture",
    tests = {
        "levels": test(
            conditions = corners("tt", "ff", "ss", "fs", "sf") * temperatures(-40, 125) * supplies(0.9, 1.1),
            measures = [curve := bench().transfer_curve],
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "keyed": test(
            conditions = temperatures(-40, 40, 125),
            measures = [
                currents := monte_carlo(bench().current, samples = 5),
                nominal := bench().current,
            ],
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
            after_layout = after_layout(
                conditions = temperatures(125),
                why = "One temperature after layout.",
            ),
        ),
    },
)
"#;

/// Each call's id and seed of each query.
type Ids = Vec<Vec<(String, Option<u32>)>>;

/// What `with` gives of `look`'s queries' calls, chosen after layout where
/// `extracted`, of the tests' spec, an empty bench and its queries that
/// simulate as they are lowered; and the faults.
fn chosen_with<T>(
    look: &str,
    extracted: bool,
    with: impl FnOnce(&[Chosen]) -> T,
) -> (T, Vec<String>) {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let bench = Bench::default();
    let look: Look = read_look(look).expect("the look reads");
    let (lowered, refused) = Lowered::of(&look, "look");
    assert!(refused.is_empty(), "{refused:?}");
    let read = Read {
        spec: &spec,
        bench: &bench,
        formulas: &formulas,
        spec_file: "spec",
        own: lowered.own(),
    };
    let (chosen, faults) = chosen_calls(&look, read, &pdk(), extracted, &Pool::default());
    (with(&chosen), messages(faults))
}

/// Each call's id and seed of `look`'s queries, after layout where
/// `extracted`, and the faults.
fn calls_of(look: &str, extracted: bool) -> (Ids, Vec<String>) {
    chosen_with(look, extracted, |chosen| {
        chosen
            .iter()
            .map(|asked| {
                asked
                    .calls
                    .iter()
                    .map(|call| (call.id.clone(), call.seed))
                    .collect()
            })
            .collect()
    })
}

fn query(keywords: &str) -> String {
    format!("look(queries = {{\"q\": query(test = \"keyed\", {keywords})}})\n")
}

fn id(text: &str, seed: Option<u32>) -> (String, Option<u32>) {
    (text.to_string(), seed)
}

#[test]
fn a_query_chooses_its_calls_by_where_measure_and_seeds() {
    let (found, faults) = calls_of(
        &query("where = temperatures(40), measure = \"nominal\""),
        false,
    );
    assert_eq!(found, [vec![id("keyed/1/nominal/0", None)]]);
    assert!(faults.is_empty());
    // Sample k is seed k, and a call of no population is kept.
    let (found, faults) = calls_of(&query("where = temperatures(125), seeds = [2, 5]"), false);
    assert_eq!(
        found,
        [vec![
            id("keyed/2/currents/1", Some(2)),
            id("keyed/2/currents/4", Some(5)),
            id("keyed/2/nominal/0", None),
        ]]
    );
    assert!(faults.is_empty());
    let (_, faults) = calls_of(&query("seeds = [9]"), false);
    assert_eq!(
        faults,
        [
            "query q's seeds keep sample 9, which no population of its calls has: a seed that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    let (_, faults) = calls_of(&query("measure = \"nominal\", seeds = [1]"), false);
    assert_eq!(
        faults,
        [
            "query q's seeds keep samples of a Monte Carlo population, and test keyed's measures that it exports measure none"
        ]
    );
}

#[test]
fn each_branch_of_a_sum_chooses_by_its_own_axes() {
    // The buffer's static levels' conditions: a corner's branch chooses at
    // each temperature and supply that the test runs, and a temperature's
    // at each corner and supply: 4 calls at ss and 10 at 125 degC, 2 of
    // them both, which none of the 20 calls' places repeats.
    let (found, faults) = calls_of(
        "look(queries = {\"q\": query(test = \"levels\", where = corners(\"ss\") + temperatures(125))})\n",
        false,
    );
    assert!(faults.is_empty(), "{faults:?}");
    let ids: Vec<&str> = found[0].iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "levels/2/curve/0",
            "levels/3/curve/0",
            "levels/6/curve/0",
            "levels/7/curve/0",
            "levels/8/curve/0",
            "levels/9/curve/0",
            "levels/10/curve/0",
            "levels/11/curve/0",
            "levels/14/curve/0",
            "levels/15/curve/0",
            "levels/18/curve/0",
            "levels/19/curve/0",
        ]
    );
}

#[test]
fn after_layout_a_query_reads_the_subset_each_call_by_its_place_in_the_full_list() {
    let (found, _) = calls_of(&query("measure = \"nominal\""), true);
    assert_eq!(found, [vec![id("keyed/2/nominal/0", None)]]);
    let (found, _) = calls_of(&query("measure = \"nominal\""), false);
    assert_eq!(found[0].len(), 3);
}

/// An analysis of `kind`.
fn analysis(kind: analysis::Kind) -> Analysis {
    Analysis {
        kind: Some(kind),
        ..Default::default()
    }
}

/// A first round of the call `keyed/1/nominal/0`, of one simulation of
/// `analyses` and `probes`.
fn round_of(analyses: Vec<Analysis>, probes: &[&str]) -> StageSimulations {
    StageSimulations {
        simulations: vec![StageSimulation {
            invocation: "keyed/1/nominal/0".to_string(),
            simulation: Simulation {
                analyses,
                probes: probes.iter().map(|probe| probe.to_string()).collect(),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The faults that `round` shows of a query of `keywords` of the call
/// `keyed/1/nominal/0`, its window `window`.
fn held_of(keywords: &str, round: &StageSimulations, window: Option<Window>) -> Vec<String> {
    let look = query(&format!(
        "where = temperatures(40), measure = \"nominal\", {keywords}"
    ));
    chosen_with(&look, false, |chosen| {
        messages(held(
            chosen,
            &Round::of(round),
            |_, _| Ok(window),
            |_, _| false,
        ))
    })
    .0
}

#[test]
fn a_first_round_holds_a_querys_terms_window_and_kinds() {
    let tran = || analysis(analysis::Kind::Tran(Default::default()));
    let saved = round_of(vec![tran()], &["DUT/tail"]);
    assert!(held_of("columns = [v(\"DUT/tail\"), v(\"a\")]", &saved, None).is_empty());
    let unsaved = round_of(vec![tran()], &["DUT/mid"]);
    assert_eq!(
        held_of("columns = [v(\"DUT/tail\")]", &unsaved, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes DUT/mid; a query that simulates can save it (proposals/looks.md, step 9)"
        ]
    );
    let noise = round_of(
        vec![analysis(analysis::Kind::Noise(Default::default()))],
        &[],
    );
    assert_eq!(
        held_of("columns = [v(\"a\")]", &noise, None),
        [
            "query q: it states columns, and call keyed/1/nominal/0 runs noise alone, whose spectra and totals hold no vector that a term names: state no columns, which gives its calls and figures"
        ]
    );
    assert!(held_of("columns = []", &noise, None).is_empty());
    let ac = round_of(vec![analysis(analysis::Kind::Ac(Default::default()))], &[]);
    let seconds = Window {
        start: 0.0,
        stop: 1e-9,
        axis: Axis::Time,
    };
    assert_eq!(
        held_of("columns = [v(\"a\")]", &ac, Some(seconds)),
        [
            "query q: its window is in s, and call keyed/1/nominal/0 runs an ac analysis, whose axis isn't: narrow the query to the measures of one kind of analysis, usually with measure"
        ]
    );
    // An operating point is exported whole, whatever the window.
    let op = round_of(vec![analysis(analysis::Kind::Op(Default::default()))], &[]);
    assert!(held_of("columns = [v(\"a\")]", &op, Some(seconds)).is_empty());
}

#[test]
fn a_first_round_holds_nothing_of_a_query_of_the_bias_point() {
    // The StrongARM's decisions at ss and 125 degC, as the review found it:
    // a transient that probes no DUT/tail, whose operating point the query
    // reads, by a rule of its own, which the tables hold (step 6).
    let tran = analysis(analysis::Kind::Tran(Default::default()));
    let unsaved = round_of(vec![tran], &[]);
    assert!(
        held_of(
            "columns = [v(\"DUT/tail\")], keep_bias_point = True",
            &unsaved,
            None
        )
        .is_empty()
    );
    assert_eq!(
        held_of("columns = [v(\"DUT/tail\")]", &unsaved, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates can save it (proposals/looks.md, step 9)"
        ]
    );
}

/// A first round of the call `keyed/1/nominal/0`, of a transient that
/// probes `DUT/tail`, named `tran`, and an operating point that probes
/// nothing, named `op`.
fn named_round(tran: Option<&str>, op: Option<&str>) -> StageSimulations {
    let mut round = round_of(
        vec![analysis(analysis::Kind::Tran(Default::default()))],
        &["DUT/tail"],
    );
    let mut second = round.simulations[0].clone();
    second.simulation = Simulation {
        analyses: vec![analysis(analysis::Kind::Op(Default::default()))],
        ..Default::default()
    }
    .into();
    second.name = op.unwrap_or_default().to_string();
    round.simulations[0].name = tran.unwrap_or_default().to_string();
    round.simulations.push(second);
    round
}

/// The faults that `round` shows of a query of `keywords` of the call
/// `keyed/1/nominal/0`, of a type that searches where `search`.
fn held_named(keywords: &str, round: &StageSimulations, search: bool) -> Vec<String> {
    let look = query(&format!(
        "where = temperatures(40), measure = \"nominal\", {keywords}"
    ));
    chosen_with(&look, false, |chosen| {
        messages(held(
            chosen,
            &Round::of(round),
            |_, _| Ok(None),
            |_, _| search,
        ))
    })
    .0
}

#[test]
fn a_first_round_holds_a_querys_names_and_what_they_keep() {
    let round = named_round(Some("fine scan"), Some("settled"));
    // The names keep the transient, which saves the term, and leave out the
    // operating point, which doesn't.
    assert!(
        held_named(
            "columns = [v(\"DUT/tail\")], named = [\"fine scan\"]",
            &round,
            false
        )
        .is_empty()
    );
    assert_eq!(
        held_named("columns = [v(\"DUT/tail\")]", &round, false),
        [
            "query q: call keyed/1/nominal/0's simulation 1 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates can save it (proposals/looks.md, step 9)"
        ]
    );
    assert_eq!(
        held_named(
            "columns = [v(\"DUT/tail\")], named = [\"settled\"]",
            &round,
            false
        ),
        [
            "query q: call keyed/1/nominal/0's simulation 1 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates can save it (proposals/looks.md, step 9)"
        ]
    );
    // A name that no simulation has is refused where the first stage is
    // every stage, and left to the tables of a search, whose later stages
    // may have it.
    assert_eq!(
        held_named("named = [\"coarse scan\"]", &round, false),
        [
            "query q: no simulation of its calls is named \"coarse scan\": their types name \"fine scan\", \"settled\""
        ]
    );
    assert!(held_named("named = [\"coarse scan\"]", &round, true).is_empty());
    assert_eq!(
        held_named(
            "named = [\"coarse scan\", \"settled\", \"x\"]",
            &named_round(None, Some("settled")),
            false
        ),
        [
            "query q: no simulation of its calls is named any of \"coarse scan\", \"x\": their types name \"settled\""
        ]
    );
    assert_eq!(
        held_named("named = [\"x\"]", &named_round(None, None), false),
        [
            "query q: no simulation of its calls is named \"x\": their types name none of their simulations, which are known by their place alone"
        ]
    );
    // Of the bias point too, whose captures the names choose.
    assert_eq!(
        held_named(
            "keep_bias_point = True, named = [\"x\"]",
            &named_round(None, None),
            false
        ),
        [
            "query q: no simulation of its calls is named \"x\": their types name none of their simulations, which are known by their place alone"
        ]
    );
    // The plan's listing names each simulation that its type named.
    let (listed, _) = chosen_with(
        &query("where = temperatures(40), measure = \"nominal\""),
        false,
        |chosen| {
            listing(
                chosen,
                &Round::of(&named_round(Some("fine scan"), None)),
                "schematic",
            )
        },
    );
    assert!(
        listed.ends_with(
            "      simulation 0 named \"fine scan\": tran to unset in steps of unset; probes DUT/tail
      simulation 1: op; probes none
"
        ),
        "{listed}"
    );
}

#[test]
fn the_plans_listing_gives_each_calls_id_conditions_and_first_stage() {
    let round = round_of(
        vec![analysis(analysis::Kind::Op(Default::default()))],
        &["DUT/tail"],
    );
    let (listed, _) = chosen_with(
        &query("where = temperatures(40), seeds = [3]"),
        false,
        |chosen| listing(chosen, &Round::of(&round), "schematic"),
    );
    assert_eq!(
        listed,
        "query q: test keyed, the spec's pool of the schematic netlist, 2 calls
  call keyed/1/currents/2
    as written: corner tt, passive corner tt, 40 degC, supply 1 of the nominal
    as simulated: corner tt, passive corner tt, 40 degC, supply 1 of the nominal, sample 3
    seed: 3
    not planned in this round
  call keyed/1/nominal/0
    as written: corner tt, passive corner tt, 40 degC, supply 1 of the nominal
    as simulated: corner tt, passive corner tt, 40 degC, supply 1 of the nominal
    seed: none
    stage 0: 1 simulation; a search's later stages are planned as it runs
      simulation 0: op; probes DUT/tail
"
    );
}

/// A look of one query that simulates, `own`, of `keywords`.
fn simulating(keywords: &str) -> String {
    format!("look(queries = {{\"own\": query({keywords})}})\n")
}

#[test]
fn a_query_that_simulates_has_each_call_of_its_conditions_as_its_pool_names_it() {
    // Each condition of its conditions, by its place among them, each
    // measure by its label, and of a population each sample that its seeds
    // keep, after layout as before, as no after_layout narrows it.
    let look = simulating(
        "simulate = [bench().current, spread := monte_carlo(bench().current, samples = 3)], conditions = temperatures(-40, 125), seeds = [2]",
    );
    for extracted in [false, true] {
        let (found, faults) = calls_of(&look, extracted);
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(
            found,
            [vec![
                id("own/0/current/0", None),
                id("own/0/spread/1", Some(2)),
                id("own/1/current/0", None),
                id("own/1/spread/1", Some(2)),
            ]]
        );
    }
    // Without conditions, one call at the nominal condition, of its own
    // pool and the test that it is lowered to.
    let (found, _) = chosen_with(
        &simulating("simulate = [bench().current]"),
        false,
        |chosen| {
            chosen
                .iter()
                .map(|asked| (asked.own, asked.test.name.clone(), asked.calls.len()))
                .collect::<Vec<_>>()
        },
    );
    assert_eq!(found, [(true, "own".to_string(), 1)]);
    // Seeds that its populations don't have are refused as it is lowered,
    // in the words of a test's query's, before anything plans.
    for (keywords, why) in [
        (
            "simulate = [bench().current], seeds = [1]",
            "query own's seeds keep samples of a Monte Carlo population, and its measures measure none",
        ),
        (
            "simulate = [spread := monte_carlo(bench().current, samples = 3)], seeds = [4]",
            "query own's seeds keep sample 4, which no population of its calls has: a seed that matches no call is refused, so that a look can't come back empty by a misspelling",
        ),
    ] {
        let look = read_look(&simulating(keywords)).expect("the look reads");
        let (lowered, refused) = Lowered::of(&look, "look");
        assert!(lowered.spec.tests.is_empty());
        assert_eq!(messages(refused), [why]);
    }
}

/// A first round of the call `own/0/current/0`, of one transient that
/// probes `probes`.
fn own_round(probes: &[&str]) -> StageSimulations {
    let mut round = round_of(
        vec![analysis(analysis::Kind::Tran(Default::default()))],
        probes,
    );
    round.simulations[0].invocation = "own/0/current/0".to_string();
    round
}

#[test]
fn a_query_that_simulates_reads_what_its_type_saves_until_step_9() {
    let look = simulating("simulate = [bench().current], columns = [v(\"DUT/tail\")]");
    let (held_faults, _) = chosen_with(&look, false, |chosen| {
        messages(held(
            chosen,
            &Round::of(&own_round(&[])),
            |_, _| Ok(None),
            |_, _| false,
        ))
    });
    assert_eq!(
        held_faults,
        [
            "query own: call own/0/current/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes none; a look's save of a net that its type doesn't probe comes in step 9 of proposals/looks.md: read a net that its type probes, or the fixture's"
        ]
    );
    let (held_faults, _) = chosen_with(&look, false, |chosen| {
        messages(held(
            chosen,
            &Round::of(&own_round(&["DUT/tail"])),
            |_, _| Ok(None),
            |_, _| false,
        ))
    });
    assert!(held_faults.is_empty(), "{held_faults:?}");
    // Of the bias point, the capture holds the net, which needs no save:
    // the round holds none of an analysis's rules of it.
    let bias = simulating(
        "simulate = [bench().current], columns = [v(\"DUT/tail\")], keep_bias_point = True",
    );
    let (held_faults, _) = chosen_with(&bias, false, |chosen| {
        messages(held(
            chosen,
            &Round::of(&own_round(&[])),
            |_, _| Ok(None),
            |_, _| false,
        ))
    });
    assert!(held_faults.is_empty(), "{held_faults:?}");
    let (listed, _) = chosen_with(&look, false, |chosen| {
        listing(chosen, &Round::of(&own_round(&["DUT/tail"])), "schematic")
    });
    assert_eq!(
        listed,
        "query own: simulates in the look's own pool of the schematic netlist, 1 call
  call own/0/current/0
    as written: corner tt, passive corner tt, 27 degC, supply 1 of the nominal
    as simulated: corner tt, passive corner tt, 27 degC, supply 1 of the nominal
    seed: none
    stage 0: 1 simulation; a search's later stages are planned as it runs
      simulation 0: tran to unset in steps of unset; probes DUT/tail
"
    );
}

/// An index of one member a session, `(set, session)` each, and of a
/// simulation of each member in `located`'s order.
fn index_of(sessions: &[(&str, &str)], located: &[u32]) -> Compiled {
    Compiled {
        members: sessions
            .iter()
            .map(|(set, session)| Member {
                set: set.to_string(),
                session: session.to_string(),
                ..Default::default()
            })
            .collect(),
        simulations: located
            .iter()
            .map(|&member| Located {
                member,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_plans_listing_gives_each_own_session_and_whether_the_check_plans_it() {
    // Three simulations of two calls in two sessions, the first of which
    // the block's check plans too, in its ordinary set, and the second in
    // its mismatch set alone.
    let invocations = ["own/0/current/0", "own/0/current/0", "own/1/current/0"];
    let simulations = StageSimulations {
        simulations: invocations
            .iter()
            .map(|invocation| StageSimulation {
                invocation: invocation.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let own = index_of(&[("ordinary", "aa11"), ("ordinary", "bb22")], &[0, 0, 1]);
    let checked = index_of(&[("ordinary", "aa11"), ("mismatch", "bb22")], &[0, 1]);
    assert_eq!(
        sessions(&simulations, &own, &checked, "schematic").expect("listed"),
        "the look's own pool of the schematic netlist, stage 0: 2 sessions, 1 of them in the block's check's first round too, by its digest and set of models; a search's later stages are not yet planned
  session aa11 (ordinary), of call own/0/current/0: in the block's check's first round too
  session bb22 (ordinary), of call own/1/current/0: not in the block's check's first round
"
    );
    let short = index_of(&[("ordinary", "aa11")], &[0]);
    assert!(sessions(&simulations, &short, &checked, "schematic").is_err());
}
