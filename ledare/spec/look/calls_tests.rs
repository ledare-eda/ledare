// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A test's query's calls as the planner makes them (calls.rs): chosen by
//! where, each branch of a sum by its own axes, by measure and by seeds,
//! each by its place in its test's full list of conditions, and of a subset
//! after layout the subset's alone; and what a first planning round shows
//! of a query's terms, its window and the kinds of analysis that its calls
//! run (round.rs).

use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_format::model::Bench;
use spec_format::{Formulas, read_look, read_spec};
use spec_runner::compile::{Analysis, Simulation, analysis};

use crate::Pool;
use crate::calls::{Read, chosen_calls};
use crate::round::{Round, held, listing};
use crate::terms::{Axis, Window};
use crate::tests::{messages, pdk};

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

/// Each call's id and seed of `look`'s queries, after layout where
/// `extracted`, and the faults.
fn calls_of(look: &str, extracted: bool) -> (Ids, Vec<String>) {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let bench = Bench::default();
    let look = read_look(look).expect("the look reads");
    let read = Read {
        spec: &spec,
        bench: &bench,
        formulas: &formulas,
        spec_file: "spec",
    };
    let (chosen, faults) = chosen_calls(&look, read, &pdk(), extracted, &Pool::default());
    let ids = chosen
        .iter()
        .map(|asked| {
            asked
                .calls
                .iter()
                .map(|call| (call.id.clone(), call.seed))
                .collect()
        })
        .collect();
    (ids, messages(faults))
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
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let bench = Bench::default();
    let look = read_look(&query(&format!(
        "where = temperatures(40), measure = \"nominal\", {keywords}"
    )))
    .expect("the look reads");
    let read = Read {
        spec: &spec,
        bench: &bench,
        formulas: &formulas,
        spec_file: "spec",
    };
    let (chosen, _) = chosen_calls(&look, read, &pdk(), false, &Pool::default());
    messages(held(&chosen, &Round::of(round), |_, _| Ok(window)))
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
    // reads, by a rule of its own (step 6), which the tables refuse until
    // then.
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

#[test]
fn the_plans_listing_gives_each_calls_id_conditions_and_first_stage() {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let bench = Bench::default();
    let look = read_look(&query("where = temperatures(40), seeds = [3]")).expect("the look reads");
    let read = Read {
        spec: &spec,
        bench: &bench,
        formulas: &formulas,
        spec_file: "spec",
    };
    let (chosen, _) = chosen_calls(&look, read, &pdk(), false, &Pool::default());
    let round = round_of(
        vec![analysis(analysis::Kind::Op(Default::default()))],
        &["DUT/tail"],
    );
    assert_eq!(
        listing(&chosen, &Round::of(&round), "schematic"),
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
