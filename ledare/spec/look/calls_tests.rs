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

use buffa::MessageField;
use buffa_descriptor::DescriptorPool;
use index_rust_proto::ledare::sim::{Compiled, Located, Member};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_format::model::{Bench, Instance, Look, Reference};
use spec_format::{FileDescriptorSet, Formulas, MeasurementType, read_look, read_spec};
use spec_report_rust_proto::ledare::pex;
use spec_runner::BlockUnderTest;
use spec_runner::compile::{Analysis, Simulation, WiringAblation, analysis};
use spec_wiring_cases::{Case, Given};

use crate::calls::{Chosen, Read, chosen_calls};
use crate::columns::{Columns, Scalars, typed_alone};
use crate::round::{Round, held, listing, sessions};
use crate::terms::{Axis, Window};
use crate::tests::{messages, pdk};
use crate::{Fault, Lowered, Pool};
use spec_fixtures::conditions::Mask;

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
    chosen_of(look, extracted, |_, chosen| with(chosen))
}

/// A column's scalar names in these tests: none.
struct NoScalars;

impl Scalars for NoScalars {
    fn in_place(&self, _: &mut quantity::evaluator::Expr<quantity_from_python::Location>) {}

    fn value(&self, path: &[String]) -> Result<quantity::evaluator::Value, String> {
        Err(format!("nothing is named {} here", path.join(".")))
    }
}

/// `columns` typed alone, of complex vectors where `complex`, as the look's
/// check types them of a call's first round.
fn typed(
    columns: &Columns,
    _: &spec_fixtures::conditions::Condition,
    complex: bool,
) -> Result<(), String> {
    let alone = typed_alone(&columns.terms, complex);
    columns.evaluate(&alone, 0, &NoScalars, "look").map(|_| ())
}

/// The faults that `round` shows of `look`'s queries, a window `window`.
fn held_by(look: &str, round: &StageSimulations, window: Option<Window>) -> Vec<String> {
    chosen_of(look, false, |read, chosen| {
        messages(held(
            read,
            chosen,
            &Round::of(round),
            |_, _| Ok(window),
            |_, _| false,
            typed,
        ))
    })
    .0
}

/// As `chosen_with`, of `with` that reads the look too.
fn chosen_of<T>(
    look: &str,
    extracted: bool,
    with: impl FnOnce(&Look, &[Chosen]) -> T,
) -> (T, Vec<String>) {
    chosen_in(look, extracted, &Bench::default(), |read, chosen, _| {
        with(read, chosen)
    })
}

/// `look` lowered of `bench`, on a block without wiring.
fn lowered(look: &Look, bench: &Bench) -> (Lowered, Vec<Fault>) {
    let given = Given {
        block: &BlockUnderTest::default(),
        types: &[],
        pool: &DescriptorPool::new(FileDescriptorSet::default()).expect("a pool"),
    };
    Lowered::of(look, bench, &given, "look")
}

/// As `chosen_of`, of `bench`, which `with` is given as it is lowered too.
fn chosen_in<T>(
    look: &str,
    extracted: bool,
    bench: &Bench,
    with: impl FnOnce(&Look, &[Chosen], &Bench) -> T,
) -> (T, Vec<String>) {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let look: Look = read_look(look).expect("the look reads");
    let (lowered, refused) = lowered(&look, bench);
    assert!(refused.is_empty(), "{refused:?}");
    let read = Read {
        spec: &spec,
        bench,
        formulas: &formulas,
        spec_file: "spec",
        own: lowered.own(),
    };
    let (chosen, faults) = chosen_calls(&look, read, &pdk(), extracted, &Pool::default());
    (with(&look, &chosen, &lowered.bench), messages(faults))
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
    held_by(&look, round, window)
}

#[test]
fn a_first_round_holds_a_querys_terms_window_and_kinds() {
    let tran = || analysis(analysis::Kind::Tran(Default::default()));
    let saved = round_of(vec![tran()], &["DUT/tail"]);
    assert!(
        held_of(
            "columns = [v(net(\"DUT/tail\")), v(net(\"a\"))]",
            &saved,
            None
        )
        .is_empty()
    );
    let unsaved = round_of(vec![tran()], &["DUT/mid"]);
    assert_eq!(
        held_of("columns = [v(net(\"DUT/tail\"))]", &unsaved, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes DUT/mid; a query that simulates saves it: query the test's measure with simulate"
        ]
    );
    // The voltage at a device's terminal is held to the simulation's
    // readings, its type's probes of it (proposals/done/names_and_terminals.md,
    // "In a look"), listed beside its probes where it reads none.
    let mut read = round_of(vec![tran()], &["DUT/mid"]);
    read.simulations[0]
        .simulation
        .get_or_insert_default()
        .readings = vec!["DUT/M1.g".to_string()];
    assert!(held_of("columns = [v(term(\"DUT/M1.g\"))]", &read, None).is_empty());
    assert_eq!(
        held_of("columns = [v(term(\"DUT/M1.d\"))]", &read, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/M1.d), the voltage at a device's terminal or an instance's port, which its simulation doesn't read, and which no probe or save of a net of that name is: its type probes DUT/mid, DUT/M1.g; a query that simulates saves it: query the test's measure with simulate"
        ]
    );
    // A type that probes a net named as M1's drain, `DUT/M1.d`, as the
    // StrongARM has one, through the raw compile interface, saves the net's
    // vector, which a query of the pin is never read of, and one of an
    // extracted net of that name is.
    let net = round_of(vec![tran()], &["DUT/M1.d"]);
    assert_eq!(
        held_of("columns = [v(term(\"DUT/M1.d\"))]", &net, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/M1.d), the voltage at a device's terminal or an instance's port, which its simulation doesn't read, and which no probe or save of a net of that name is: its type probes DUT/M1.d; a query that simulates saves it: query the test's measure with simulate"
        ]
    );
    assert!(held_of("columns = [v(extracted_net(\"DUT/M1.d\"))]", &net, None).is_empty());
    let noise = round_of(
        vec![analysis(analysis::Kind::Noise(Default::default()))],
        &[],
    );
    assert_eq!(
        held_of("columns = [v(net(\"a\"))]", &noise, None),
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
        held_of("columns = [v(net(\"a\"))]", &ac, Some(seconds)),
        [
            "query q: its window is in s, and call keyed/1/nominal/0 runs an ac analysis, whose axis isn't: narrow the query to the measures of one kind of analysis, usually with measure"
        ]
    );
    // An operating point is exported whole, whatever the window.
    let op = round_of(vec![analysis(analysis::Kind::Op(Default::default()))], &[]);
    assert!(held_of("columns = [v(net(\"a\"))]", &op, Some(seconds)).is_empty());
    // A column that refuses a complex value, of a call that runs an AC
    // analysis, whose vectors are complex (proposals/done/looks.md, step 13); of
    // an operating point, real, it checks.
    let biggest = "columns = [big := max(v(net(\"a\")), q(\"1 V\")), gain := abs(v(net(\"a\")) / q(\"1 V\"))]";
    assert_eq!(
        held_of(biggest, &ac, None),
        [
            "query q: call keyed/1/nominal/0 runs an AC analysis, whose vectors are complex, and a column refuses a complex value: look:1:109: max takes a real value, and V (at 1:113) is complex, as an AC plot's vectors are: take it of abs(x), its magnitude, phase(x), real(x) or imag(x); narrow the query to the measures of one kind of analysis, usually with measure"
        ]
    );
    assert!(held_of(biggest, &op, None).is_empty());
    assert!(
        held_of(
            "columns = [gain := abs(v(net(\"a\")) / q(\"1 V\"))]",
            &ac,
            None
        )
        .is_empty()
    );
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
            "columns = [v(net(\"DUT/tail\"))], keep_bias_point = True",
            &unsaved,
            None
        )
        .is_empty()
    );
    assert_eq!(
        held_of("columns = [v(net(\"DUT/tail\"))]", &unsaved, None),
        [
            "query q: call keyed/1/nominal/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates saves it: query the test's measure with simulate"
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
    chosen_of(&look, false, |read, chosen| {
        messages(held(
            read,
            chosen,
            &Round::of(round),
            |_, _| Ok(None),
            |_, _| search,
            typed,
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
            "columns = [v(net(\"DUT/tail\"))], named = [\"fine scan\"]",
            &round,
            false
        )
        .is_empty()
    );
    assert_eq!(
        held_named("columns = [v(net(\"DUT/tail\"))]", &round, false),
        [
            "query q: call keyed/1/nominal/0's simulation 1 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates saves it: query the test's measure with simulate"
        ]
    );
    assert_eq!(
        held_named(
            "columns = [v(net(\"DUT/tail\"))], named = [\"settled\"]",
            &round,
            false
        ),
        [
            "query q: call keyed/1/nominal/0's simulation 1 of stage 0 saves no v(DUT/tail): its type probes none; a query that simulates saves it: query the test's measure with simulate"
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
            .expect("a listing")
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
        |chosen| listing(chosen, &Round::of(&round), "schematic").expect("a listing"),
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
        let (lowered, refused) = lowered(&look, &Bench::default());
        assert!(lowered.spec.tests.is_empty());
        assert_eq!(messages(refused), [why]);
    }
}

#[test]
fn a_masked_populations_calls_are_simulated_with_its_mask() {
    // Each sample of a population that says which devices draw mismatch is
    // simulated with its mask, as the planner gives it, `only = []` as no
    // device's; its condition as written has none, and a population that
    // says nothing none either; and the plan's listing says it.
    let look = simulating(
        "simulate = [full := monte_carlo(bench().current, samples = 2), pair := monte_carlo(bench().current, samples = 2, only = [part(\"DUT/M2\"), part(\"DUT/M1\")]), matched := monte_carlo(bench().current, samples = 2, only = []), rest := monte_carlo(bench().current, samples = 2, without = [part(\"DUT/X1\")])], seeds = [2]",
    );
    let (found, faults) = chosen_with(&look, false, |chosen| {
        chosen[0]
            .calls
            .iter()
            .map(|call| {
                assert_eq!(call.written.mask, None, "{}", call.id);
                (call.id.clone(), call.simulated.mask.clone())
            })
            .collect::<Vec<_>>()
    });
    assert!(faults.is_empty(), "{faults:?}");
    let paths = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
    assert_eq!(
        found,
        [
            ("own/0/full/1".to_string(), None),
            (
                "own/0/pair/1".to_string(),
                Some(Mask::Only(paths(&["DUT/M1", "DUT/M2"])))
            ),
            ("own/0/matched/1".to_string(), Some(Mask::None)),
            (
                "own/0/rest/1".to_string(),
                Some(Mask::Without(paths(&["DUT/X1"])))
            ),
        ]
    );
    let (listed, _) = chosen_with(&look, false, |chosen| {
        listing(
            chosen,
            &Round::of(&StageSimulations::default()),
            "schematic",
        )
        .expect("a listing")
    });
    let simulated: Vec<&str> = listed
        .lines()
        .filter_map(|line| line.strip_prefix("    as simulated: "))
        .collect();
    assert_eq!(
        simulated,
        [
            "corner tt, passive corner tt, 27 degC, supply 1 of the nominal, sample 2",
            "corner tt, passive corner tt, 27 degC, supply 1 of the nominal, sample 2, mismatch of DUT/M1 DUT/M2 alone",
            "corner tt, passive corner tt, 27 degC, supply 1 of the nominal, sample 2, mismatch of no device",
            "corner tt, passive corner tt, 27 degC, supply 1 of the nominal, sample 2, mismatch of every device but DUT/X1",
        ]
    );
}

/// How far the wiring was reduced is said of the block that the cases are of,
/// the look's own pool's, whose sizes the spec's pool's doesn't have.
#[test]
fn an_ablations_wiring_is_its_own_pools_blocks() {
    let look = read_look(&simulating("simulate = [wiring_ablation(bench().current)]"))
        .expect("the look reads");
    let mut own = BlockUnderTest::default();
    let reduced = own
        .report
        .get_or_insert_default()
        .pex
        .get_or_insert_default();
    reduced.used = pex::Level::CAPACITANCE_ONLY.into();
    (reduced.extracted_nodes, reduced.simulated_nodes) = (564, 35);
    let given = Given {
        block: &own,
        types: &[],
        pool: &DescriptorPool::new(FileDescriptorSet::default()).expect("a pool"),
    };
    let (lowered, faults) = Lowered::of(&look, &Bench::default(), &given, "look");
    assert!(faults.is_empty(), "{:?}", messages(faults));
    assert_eq!(
        lowered.wiring.as_deref(),
        Some("extracted wiring reduced to capacitance alone, from 564 nodes to 35")
    );
}

/// A wiring ablation's calls and their listing, of the cases that
/// `spec_wiring_cases` makes of the pool's block under test.
#[test]
fn a_wiring_ablations_calls_are_its_cases_and_the_listing_names_them() {
    let look = read_look(&simulating(
        "simulate = [currents := wiring_ablation(bench().current), bench().current], conditions = temperatures(27, 125)",
    ))
    .expect("the look reads");
    // On the schematic, which has no wiring, one call at each condition.
    let (mut lowered, _) = lowered(&look, &Bench::default());
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let bench = Bench::default();
    let chosen_of = |lowered: &Lowered, with: &dyn Fn(&[Chosen]) -> String| {
        let read = Read {
            spec: &spec,
            bench: &bench,
            formulas: &formulas,
            spec_file: "spec",
            own: lowered.own(),
        };
        let (chosen, faults) = chosen_calls(&look, read, &pdk(), true, &Pool::default());
        assert!(faults.is_empty(), "{:?}", messages(faults));
        with(&chosen)
    };
    let ids = |chosen: &[Chosen]| {
        let ids: Vec<&str> = chosen[0].calls.iter().map(|call| &*call.id).collect();
        ids.join(" ")
    };
    assert_eq!(
        chosen_of(&lowered, &ids),
        "own/0/currents/0 own/0/current/0 own/1/currents/0 own/1/current/0"
    );
    let case = |name: &str, farads| Case {
        ablation: Some(WiringAblation {
            instance: "DUT".to_string(),
            case: name.to_string(),
            ..Default::default()
        }),
        farads,
    };
    let measured = lowered.cases.values_mut().next().expect("the ablation's");
    measured.cases.extend([
        case("no wiring", Some(41.6e-15)),
        case("C XC/tail|vdd", Some(2.5149e-15)),
        case("R out", None),
    ]);
    measured.kept = vec!["cm".to_string()];
    measured.one_sided = Some("top: M1 is paired with itself".to_string());
    assert_eq!(
        chosen_of(&lowered, &ids),
        "own/0/currents/0 own/0/currents/1 own/0/currents/2 own/0/currents/3 own/0/current/0 own/1/currents/0 own/1/currents/1 own/1/currents/2 own/1/currents/3 own/1/current/0"
    );
    let listed = chosen_of(&lowered, &|chosen| {
        listing(
            chosen,
            &Round::of(&StageSimulations::default()),
            "extracted",
        )
        .expect("a listing")
    });
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(
        lines[..8],
        [
            "query own: simulates in the look's own pool of the extracted netlist, 10 calls",
            "  the wiring of currents in 4 cases, each by its place at the end of its call's id, with the capacitance that it leaves out",
            "    each net is taken alone, without its mirror image, as the schematic's pairs contradict each other: top: M1 is paired with itself",
            "    every case keeps the resistance of cm, as a loop break cuts it",
            "    0 all wiring",
            "    1 no wiring, 41.6 fF",
            "    2 C XC/tail|vdd, 2.51 fF",
            "    3 R out",
        ]
    );
    let nominal = "corner tt, passive corner tt, 27 degC, supply 1 of the nominal";
    let simulated: Vec<&str> = (lines.iter())
        .filter_map(|line| line.strip_prefix("    as simulated: "))
        .take(5)
        .collect();
    assert_eq!(
        simulated,
        [
            nominal.to_string(),
            format!("{nominal}, no wiring"),
            format!("{nominal}, without C XC/tail|vdd"),
            format!("{nominal}, without R out"),
            nominal.to_string(),
        ]
    );
    // Each beside the case that its pool planned, and beside no other's.
    let mut round = own_round(&[], &[]);
    round.simulations[0].invocation = "own/1/currents/2".to_string();
    let mut planned = |case: Case| {
        let condition = round.simulations[0].condition.get_or_insert_default();
        condition.wiring_ablation = MessageField::from(case.ablation);
        chosen_of(&lowered, &|chosen| {
            listing(chosen, &Round::of(&round), "extracted").unwrap_or_else(|why| why)
        })
    };
    let same = planned(case("C XC/tail|vdd", None));
    assert!(same.starts_with("query own: simulates"), "{same}");
    assert_eq!(
        planned(case("R out", None)),
        "query own: call own/1/currents/2 is of the case C XC/tail|vdd, and its pool planned it as R out, whose figures it would show"
    );
    let mut other = case("C XC/tail|vdd", None);
    other.ablation.as_mut().expect("a case").instance = "X9".to_string();
    assert_eq!(
        planned(other),
        "query own: call own/1/currents/2 is of the case C XC/tail|vdd, and its pool planned it as C XC/tail|vdd of other nets, whose figures it would show"
    );
}

/// A first round of the call `own/0/current/0`, of one transient that
/// probes `probes` and saves `saves` of a look's.
fn own_round(probes: &[&str], saves: &[&str]) -> StageSimulations {
    let mut round = round_of(
        vec![analysis(analysis::Kind::Tran(Default::default()))],
        probes,
    );
    round.simulations[0].invocation = "own/0/current/0".to_string();
    round.simulations[0]
        .simulation
        .get_or_insert_default()
        .saves = saves.iter().map(|save| save.to_string()).collect();
    round
}

#[test]
fn a_query_that_simulates_reads_what_its_type_probes_or_the_look_saves() {
    let look = simulating("simulate = [bench().current], columns = [v(net(\"DUT/tail\"))]");
    // A round of another look, which saved none of it, which a build of the
    // look's own pool doesn't give.
    let held_faults = held_by(&look, &own_round(&[], &[]), None);
    assert_eq!(
        held_faults,
        [
            "query own: call own/0/current/0's simulation 0 of stage 0 saves no v(DUT/tail): its type probes none; the look's own pool saves each net inside the block that a query's columns read, so this pool was planned of another look: build the look's pool again"
        ]
    );
    // Its type's probe of it, or the look's save of it beside the probes.
    for (probes, saves) in [(&["DUT/tail"][..], &[][..]), (&[], &["DUT/tail"])] {
        let held_faults = held_by(&look, &own_round(probes, saves), None);
        assert!(held_faults.is_empty(), "{held_faults:?}");
    }
    // Of the bias point, the capture holds the net, which needs no save:
    // the round holds none of an analysis's rules of it.
    let bias = simulating(
        "simulate = [bench().current], columns = [v(net(\"DUT/tail\"))], keep_bias_point = True",
    );
    let held_faults = held_by(&bias, &own_round(&[], &[]), None);
    assert!(held_faults.is_empty(), "{held_faults:?}");
    // The listing says what the look saves beside the type's probes.
    let (listed, _) = chosen_with(&look, false, |chosen| {
        listing(
            chosen,
            &Round::of(&own_round(&["DUT/mid"], &["DUT/tail"])),
            "schematic",
        )
        .expect("a listing")
    });
    assert_eq!(
        listed,
        "query own: simulates in the look's own pool of the schematic netlist, 1 call
  call own/0/current/0
    as written: corner tt, passive corner tt, 27 degC, supply 1 of the nominal
    as simulated: corner tt, passive corner tt, 27 degC, supply 1 of the nominal
    seed: none
    stage 0: 1 simulation; a search's later stages are planned as it runs
      simulation 0: tran to unset in steps of unset; probes DUT/mid; the look saves DUT/tail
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

/// What a column reads of a call's condition in these tests: an axis of the
/// block's own, `condition()["level"]`, where the condition has a value of
/// it.
struct AxisOf<'c>(&'c spec_fixtures::conditions::Condition);

impl Scalars for AxisOf<'_> {
    fn in_place(&self, _: &mut quantity::evaluator::Expr<quantity_from_python::Location>) {}

    fn value(&self, path: &[String]) -> Result<quantity::evaluator::Value, String> {
        let axis = spec_format::axis_of(path)
            .ok_or_else(|| format!("nothing is named {} here", path.join(".")))?;
        self.0
            .values
            .iter()
            .find(|(name, _, _)| name == axis)
            .map(|(_, value, unit)| quantity::evaluator::Value::new(*value, unit))
            .ok_or_else(|| format!("the condition has no value of {axis}"))
    }
}

/// Columns evaluated at a call's condition through `AxisOf`.
struct Axes;

impl crate::columns::Evaluate for Axes {
    fn evaluate(
        &self,
        columns: &Columns,
        vectors: &std::collections::BTreeMap<String, quantity::evaluator::rows::Given>,
        rows: usize,
        condition: &spec_fixtures::conditions::Condition,
    ) -> Result<Vec<crate::columns::Computed>, String> {
        columns.evaluate(vectors, rows, &AxisOf(condition), "look")
    }

    fn scalars(
        &self,
        columns: &Columns,
        condition: &spec_fixtures::conditions::Condition,
    ) -> Result<crate::columns::Scalar, String> {
        columns.scalars(&AxisOf(condition), "look")
    }
}

#[test]
fn each_exported_call_is_held_to_the_axes_that_its_columns_read() {
    // Of a sum of conditions, the branch that sweeps no level has calls
    // whose condition has no value of it, which a column reads; the format's
    // check types it of the axes that the query sweeps (proposals/done/looks.md,
    // step 13).
    let look = simulating(
        "simulate = [bench().current], conditions = sweep(\"level\", q(\"1 V\"), q(\"2 V\")) + temperatures(40), columns = [shifted := v(net(\"a\")) - condition()[\"level\"]]",
    );
    let (faults, _) = chosen_of(&look, false, |read, chosen| {
        messages(crate::read_at_each_call(read, chosen, &Axes, (None, None)))
    });
    assert_eq!(
        faults,
        [
            "query own: at call own/2/current/0, its columns read what has no value at its condition: look:1:164: the condition has no value of level"
        ]
    );
    // Where every call sweeps it, none.
    let swept = simulating(
        "simulate = [bench().current], conditions = sweep(\"level\", q(\"1 V\"), q(\"2 V\")), columns = [shifted := v(net(\"a\")) - condition()[\"level\"]]",
    );
    let (faults, _) = chosen_of(&swept, false, |read, chosen| {
        messages(crate::read_at_each_call(read, chosen, &Axes, (None, None)))
    });
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_column_is_held_to_the_analyses_of_the_simulations_that_named_keeps() {
    // An AC analysis named "small signal" beside an operating point named
    // "bias": a column that refuses a complex value is held to the AC
    // analysis's complex vectors where the names keep it alone, and raises
    // nothing where they leave it out (proposals/done/looks.md, steps 10 and 13).
    let mut round = named_round(Some("small signal"), Some("bias"));
    round.simulations[0].simulation = Simulation {
        analyses: vec![analysis(analysis::Kind::Ac(Default::default()))],
        probes: vec!["DUT/tail".to_string()],
        ..Default::default()
    }
    .into();
    let biggest = "columns = [big := max(v(net(\"a\")), q(\"1 V\"))]";
    let faults = held_named(&format!("{biggest}, named = [\"bias\"]"), &round, false);
    assert!(faults.is_empty(), "{faults:?}");
    let faults = held_named(
        &format!("{biggest}, named = [\"small signal\"]"),
        &round,
        false,
    );
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(
        faults[0].contains(
            "runs an AC analysis, whose vectors are complex, and a column refuses a complex value"
        ),
        "{faults:?}"
    );
}

/// A first round of `calls`, each one transient named as given.
fn round_named(calls: &[(&str, &str)]) -> StageSimulations {
    StageSimulations {
        simulations: calls
            .iter()
            .map(|(id, name)| StageSimulation {
                invocation: id.to_string(),
                simulation: Simulation {
                    analyses: vec![analysis(analysis::Kind::Tran(Default::default()))],
                    ..Default::default()
                }
                .into(),
                name: name.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_call_that_named_keeps_nothing_of_is_held_to_no_column() {
    // The call at 40 degC has no level, which a column reads: where its
    // first round shows none of the names, it exports no plot, and is left
    // to the tables (proposals/done/looks.md, steps 10 and 13).
    let look = simulating(
        "simulate = [bench().current], conditions = sweep(\"level\", q(\"1 V\"), q(\"2 V\")) + temperatures(40), columns = [shifted := v(net(\"a\")) - condition()[\"level\"]], named = [\"swept\"]",
    );
    let held = |round: &StageSimulations| {
        chosen_of(&look, false, |read, chosen| {
            let round = Round::of(round);
            messages(crate::read_at_each_call(
                read,
                chosen,
                &Axes,
                (None, Some(&round)),
            ))
        })
        .0
    };
    let kept = round_named(&[
        ("own/0/current/0", "swept"),
        ("own/1/current/0", "swept"),
        ("own/2/current/0", "warm"),
    ]);
    assert_eq!(held(&kept), Vec::<String>::new());
    // Where the names keep its plot, it is held.
    let all = round_named(&[
        ("own/0/current/0", "swept"),
        ("own/1/current/0", "swept"),
        ("own/2/current/0", "swept"),
    ]);
    assert_eq!(held(&all).len(), 1, "{:?}", held(&all));
    // Where the round doesn't show the call, the tables hold it.
    assert_eq!(held(&StageSimulations::default()), Vec::<String>::new());
}

#[test]
fn a_window_is_evaluated_where_a_simulation_that_named_keeps_runs_its_axis() {
    // A transient named "rising" and an operating point named "settled":
    // a window that doesn't evaluate at the call's condition is refused
    // where the names keep the transient, and not where they keep the
    // operating point alone, whose plot is exported whole.
    let round = named_round(Some("rising"), Some("settled"));
    let windowed = |named: &str| {
        let look = query(&format!(
            "where = temperatures(40), measure = \"nominal\", columns = [v(net(\"a\"))], named = [\"{named}\"]"
        ));
        chosen_of(&look, false, |read, chosen| {
            messages(held(
                read,
                chosen,
                &Round::of(&round),
                |_, _| Err("its window starts at 7e-09 s after it stops at 2e-09 s".to_string()),
                |_, _| false,
                typed,
            ))
        })
        .0
    };
    assert_eq!(windowed("settled"), Vec::<String>::new());
    assert_eq!(
        windowed("rising"),
        [
            "query q: at call keyed/1/nominal/0, its window starts at 7e-09 s after it stops at 2e-09 s"
        ]
    );
}

/// A query that simulates holds `named` by its measures' instances of the
/// bench as it is lowered (`crate::searches`): of the bench's instance, one
/// that the look alters and one that it writes whole alike, of a type that
/// doesn't search, a name that no simulation of its first round has is
/// refused, as no later stage can have it.
#[test]
fn a_query_that_simulates_holds_named_by_its_lowered_instances() {
    let bench = Bench {
        measurements: vec![Instance {
            name: "current".to_string(),
            r#type: Reference {
                name: "operating_point".to_string(),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let kind = |search: bool| MeasurementType {
        name: "operating_point".to_string(),
        parameters: "test.parameters".to_string(),
        result: "test.result".to_string(),
        descriptors: FileDescriptorSet::default(),
        roles: Vec::new(),
        search,
        max_stages: if search { 2 } else { 1 },
    };
    let look = r#"
look(
    queries = {
        "direct": query(simulate = [bench().current], named = ["misspelled"]),
        "changed": query(
            simulate = [top := altered(bench().current, at = pvt(temperature = 40))],
            named = ["misspelled"],
        ),
        "whole": query(
            simulate = [own := operating_point(bench().biased, currents = [source("VA")])],
            named = ["misspelled"],
        ),
    },
)
"#;
    let mut round = round_of(vec![analysis(analysis::Kind::Op(Default::default()))], &[]);
    let first = round.simulations[0].clone();
    round.simulations = ["direct/0/current/0", "changed/0/top/0", "whole/0/own/0"]
        .into_iter()
        .map(|id| StageSimulation {
            invocation: id.to_string(),
            ..first.clone()
        })
        .collect();
    let refused = |search: bool| {
        chosen_in(look, false, &bench, |read, chosen, lowered| {
            let types = [kind(search)];
            messages(held(
                read,
                chosen,
                &Round::of(&round),
                |_, _| Ok(None),
                |asked, call| crate::searches(&bench, lowered, &types, asked, call),
                typed,
            ))
        })
        .0
    };
    let why = |query: &str| {
        format!(
            "query {query}: no simulation of its calls is named \"misspelled\": their types name none of their simulations, which are known by their place alone"
        )
    };
    assert_eq!(
        refused(false),
        [why("direct"), why("changed"), why("whole")]
    );
    // Of a type that searches, each is left to the tables, whose later
    // stages may have it.
    assert!(refused(true).is_empty());
}

#[test]
fn explicit_measurement_supply_in_look_calls_is_capped_to_pdk_limit() {
    use pdk_rust_proto::ledare::{
        MosfetVoltages, TerminalVoltages, VoltageFigure, VoltageFigures, Voltages, voltage_figure,
        voltages,
    };
    use quantity_rust_proto::ledare::Quantity;
    use spec_format::model::ConditionOverride;

    let mut capped_pdk = pdk();
    capped_pdk.signoff.get_or_insert_default().voltages = buffa::MessageField::some(Voltages {
        source: "the models".to_string(),
        answer: Some(voltages::Answer::Limits(Box::new(VoltageFigures {
            mosfets: vec![MosfetVoltages {
                device_class: "core".to_string(),
                nmos: buffa::MessageField::some(TerminalVoltages {
                    gate_source: buffa::MessageField::some(VoltageFigure {
                        figure: Some(voltage_figure::Figure::AtMost(Box::new(Quantity {
                            value: Some(1.95),
                            unit: Some("V".to_string()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let bench = Bench {
        measurements: vec![Instance {
            name: "current".to_string(),
            r#type: Reference {
                name: "operating_point".to_string(),
                ..Default::default()
            }
            .into(),
            at: buffa::MessageField::some(ConditionOverride {
                supply: Some(1.2),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let spec = read_spec(SPEC).expect("spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("formulas");
    let look = read_look(
        r#"
look(
    queries = {
        "from_test": query(test = "keyed", measure = "nominal"),
        "altered_above": query(
            simulate = [hi := altered(bench().current, at = pvt(supply = 1.3))],
        ),
        "altered_below": query(
            simulate = [lo := altered(bench().current, at = pvt(supply = 1.0))],
        ),
    },
)
"#,
    )
    .expect("look reads");
    let (lowered, refused) = lowered(&look, &bench);
    assert!(refused.is_empty(), "{refused:?}");
    let read = Read {
        spec: &spec,
        bench: &bench,
        formulas: &formulas,
        spec_file: "spec",
        own: lowered.own(),
    };
    let (chosen, faults) = chosen_calls(&look, read, &capped_pdk, false, &Pool::default());
    assert!(faults.is_empty(), "{faults:?}");
    let cap_scale = 1.95 / 1.8;
    let supply_of = |query_name: &str| {
        chosen
            .iter()
            .find(|c| c.query.name == query_name)
            .expect("query present")
            .calls[0]
            .simulated
            .supply_scale
    };
    assert_eq!(supply_of("from_test"), cap_scale);
    assert_eq!(supply_of("altered_above"), cap_scale);
    assert_eq!(supply_of("altered_below"), 1.0);
}
