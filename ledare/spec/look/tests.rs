// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program's checks of what reads the block under test: a test's
//! query, against the tests that the pool that it reads runs, and its
//! `where`, matched against the test's conditions as the runner resolves
//! them on a PDK.

use pdk_rust_proto::ledare::{DeviceClass, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_format::{Formulas, read_look, read_spec};

use crate::{Fault, Pool, chosen};

pub(crate) fn messages(faults: Vec<Fault>) -> Vec<String> {
    faults.into_iter().map(|(_, message)| message).collect()
}

/// A PDK whose core devices' nominal supply is 1.8 V, which caps no supply.
pub(crate) fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: Quantity {
                value: Some(1.8),
                unit: Some("V".to_string()),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

const SPEC: &str = r#"pvt = corners("tt", "ss") * temperatures(27, 125)

spec(
    no_dc_state = "a fixture",
    no_activity = "a fixture",
    tests = {
        "corners": test(
            conditions = pvt,
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "plain": test(expect = [at_least(condition().vdd, q("0 V"), label = "vdd")]),
        "swept": test(
            conditions = sweep("vcm", q("0.4 V"), q("0.6 V")),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "narrowed": test(
            conditions = pvt,
            after_layout = after_layout(
                conditions = corners("tt") * temperatures(27),
                why = "the corners after layout at room temperature alone",
            ),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "extremes": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "area": test(expect = [at_most(layout().area, q("100 um^2"), label = "area")]),
        "offset": test(
            measures = [offsets := monte_carlo(bench().offset, samples = 5)],
            expect = [at_most(sigma(offsets.offset), q("1 mV"), label = "offset")],
        ),
    },
)
"#;

/// The faults of each query of a test, `test`, at `where`, a look's before
/// layout.
fn chosen_of(test: &str, written: &str) -> Vec<String> {
    chosen_after(test, written, false)
}

/// The faults of each query of a test, `test`, at `where`, a look's, after
/// layout where `extracted`, of a pool that runs each test.
fn chosen_after(test: &str, written: &str, extracted: bool) -> Vec<String> {
    chosen_in(test, Some(written), extracted, &Pool::default())
}

/// The faults of a query of a test, `test`, at `where` where it is given,
/// a look's, after layout where `extracted`, that reads `pool`.
fn chosen_in(test: &str, written: Option<&str>, extracted: bool, pool: &Pool) -> Vec<String> {
    chosen_with("", test, written, extracted, pool)
}

/// The faults of a query of a test, `test`, at `where` where it is given,
/// a look's whose formulas are `bound`, after layout where `extracted`,
/// that reads `pool`.
fn chosen_with(
    bound: &str,
    test: &str,
    written: Option<&str>,
    extracted: bool,
    pool: &Pool,
) -> Vec<String> {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let at = written.map_or(String::new(), |written| format!(", where = {written}"));
    let look = read_look(&format!(
        "{bound}look(queries = {{\"q\": query(test = \"{test}\"{at})}})\n"
    ))
    .expect("the look reads");
    messages(chosen(
        &look,
        &spec,
        &formulas,
        "spec",
        &pdk(),
        extracted,
        pool,
    ))
}

#[test]
fn a_query_of_a_test_that_run_only_leaves_out_says_so() {
    let marked = SPEC.replace("\"plain\": test(", "\"plain\": test(run_only = True, ");
    assert_ne!(marked, SPEC, "the spec has a test plain");
    let spec = read_spec(&marked).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let faults = |test: &str| {
        let look = read_look(&format!(
            "look(queries = {{\"q\": query(test = \"{test}\")}})\n"
        ))
        .expect("the look reads");
        messages(chosen(
            &look,
            &spec,
            &formulas,
            "spec",
            &pdk(),
            false,
            &Pool::default(),
        ))
    };
    assert_eq!(faults("plain"), Vec::<String>::new());
    assert_eq!(
        faults("corners"),
        [
            "query q reads test corners, which the block's checks don't run while its spec marks other tests run_only: mark it run_only too, or remove run_only"
        ]
    );
    // A where that chooses a condition that a mark's conditions leave out
    // says so, as of after_layout's subset; one that they keep is chosen.
    let marked = SPEC.replace(
        "\"corners\": test(",
        "\"corners\": test(run_only = corners(\"ss\"), ",
    );
    let spec = read_spec(&marked).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let chosen_at = |written: &str| {
        let look = read_look(&format!(
            "look(queries = {{\"q\": query(test = \"corners\", where = {written})}})\n"
        ))
        .expect("the look reads");
        messages(chosen(
            &look,
            &spec,
            &formulas,
            "spec",
            &pdk(),
            false,
            &Pool::default(),
        ))
    };
    assert_eq!(chosen_at("corners(\"ss\")"), Vec::<String>::new());
    assert_eq!(
        chosen_at("corners(\"tt\")"),
        [
            "query q's where chooses corner tt, at which test corners runs no call while the spec marks it run_only at corner ss"
        ]
    );
}

#[test]
fn a_tests_query_chooses_among_the_calls_that_its_conditions_resolve_to() {
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * temperatures(125)"),
        Vec::<String>::new()
    );
    // Of the axes that where names alone.
    assert_eq!(
        chosen_of("corners", "corners(\"ss\")"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("corners", "temperatures(27, 85)"),
        [
            "query q's where chooses 85 degC, at which test corners has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * supplies(1.1)"),
        [
            "query q's where chooses by supply, which test corners's conditions don't state, as where is matched against them: they state corner and temperature"
        ]
    );
    // A test of no conditions runs at one condition, the nominal one, which
    // any where misses, however many calls its populations give it there.
    assert_eq!(
        chosen_of("plain", "corners(\"tt\")"),
        [
            "query q's where chooses by corner, which test plain's conditions don't state, as where is matched against them: they state none, and it runs at one condition, the nominal one, which no where matches"
        ]
    );
    // An axis of the block's own, of a value in another unit.
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"600 mV\"))"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"0.5 V\"))"),
        [
            "query q's where chooses vcm 0.5 V, at which test swept has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
}

#[test]
fn each_branch_of_a_sum_chooses_by_the_axes_that_it_names() {
    // A test that runs at -40 and 125 degC alone, as the buffer's static
    // levels' test does: each branch of a sum is matched on its own axes,
    // so that the corner's branch reads no temperature, as the nominal
    // 27 degC that it resolves to, which no call runs at.
    let every = Pool::default();
    for written in [
        "corners(\"ss\")",
        "temperatures(125)",
        "corners(\"ss\") + temperatures(125)",
        "temperatures(125) + corners(\"ss\") * temperatures(-40)",
    ] {
        assert_eq!(
            chosen_in("extremes", Some(written), false, &every),
            Vec::<String>::new(),
            "{written}"
        );
    }
    // A branch that matches no call is refused, on its own axes.
    assert_eq!(
        chosen_in(
            "extremes",
            Some("corners(\"ff\") + temperatures(125)"),
            false,
            &every
        ),
        [
            "query q's where chooses corner ff, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    assert_eq!(
        chosen_in(
            "extremes",
            Some("corners(\"ss\") + temperatures(27)"),
            false,
            &every
        ),
        [
            "query q's where chooses 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    // A formula that adds products, a factor of a product, is distributed
    // over the product's other factors: each branch names a corner and a
    // temperature.
    let either = "either = corners(\"ss\") + corners(\"tt\")\n\n";
    assert_eq!(
        chosen_with(
            either,
            "extremes",
            Some("temperatures(-40) * either"),
            false,
            &every
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_with(
            either,
            "extremes",
            Some("temperatures(27) * either"),
            false,
            &every
        ),
        [
            "query q's where chooses corner ss, 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
            "query q's where chooses corner tt, 27 degC, at which test extremes has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
        ]
    );
}

#[test]
fn a_tests_query_after_layout_chooses_among_the_calls_that_its_check_after_layout_runs() {
    // Before layout, each of the test's conditions; after layout, the subset
    // that its after_layout runs, tt at 27 degC alone.
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(125)", false),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(125)", true),
        [
            "query q's where chooses corner tt, 125 degC, at which test narrowed runs no call after layout: its after_layout narrows its conditions there, to corner tt, 27 degC"
        ]
    );
    assert_eq!(
        chosen_after("narrowed", "corners(\"tt\") * temperatures(27)", true),
        Vec::<String>::new()
    );
    // A test that no after_layout narrows runs each condition after layout.
    assert_eq!(
        chosen_after("corners", "corners(\"ss\") * temperatures(125)", true),
        Vec::<String>::new()
    );
}

#[test]
fn a_tests_query_reads_a_test_that_its_pool_runs() {
    let every = Pool::default();
    for test in ["corners", "area", "offset"] {
        assert_eq!(chosen_in(test, None, false, &every), Vec::<String>::new());
    }
    // A pool whose target's tests name some alone, a sweep's variant's,
    // plans those alone, so that a query of another is refused, with a where
    // or without one.
    let some = Pool {
        tests: vec!["test_plain".to_string(), "test_swept".to_string()],
        ..Pool::default()
    };
    assert_eq!(chosen_in("plain", None, false, &some), Vec::<String>::new());
    let unplanned = [
        "query q reads test corners, which the block's pool doesn't plan: its target's tests name plain and swept alone",
    ];
    assert_eq!(chosen_in("corners", None, false, &some), unplanned);
    assert_eq!(
        chosen_in("corners", Some("corners(\"ss\")"), false, &some),
        unplanned
    );
    // Before layout, a block's pool leaves a test that needs the drawn
    // layout to its check after layout, where the block has one, and to no
    // check, where it has none.
    let before = Pool {
        defers_layout: true,
        layout: true,
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("area", None, false, &before),
        [
            "query q reads test area, which the block's pool before layout leaves to its check after layout, as it reads the drawn cell's size, layout().area or layout().width: read it after layout, with postlayout = True"
        ]
    );
    assert_eq!(
        chosen_in("corners", None, false, &before),
        Vec::<String>::new()
    );
    let layoutless = Pool {
        defers_layout: true,
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("area", None, false, &layoutless),
        [
            "query q reads test area, which no check of the block runs, as it reads the drawn cell's size, layout().area or layout().width, and it has no layout to draw"
        ]
    );
    // A test that measures a simulation that the block's unsimulated leaves
    // out no check runs.
    let unsimulated = Pool {
        unsimulated: vec!["monte_carlo".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("offset", None, false, &unsimulated),
        [
            "query q reads test offset, which the block's checks don't run, as it measures monte_carlo, which the block's unsimulated leaves out"
        ]
    );
    // A selection that the runner refuses the check refuses too.
    let unknown = Pool {
        tests: vec!["test_nothing".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("plain", None, false, &unknown),
        [
            "the block's pool names tests that its spec lacks, test_nothing: its tests are test_corners, test_plain, test_swept, test_narrowed, test_extremes, test_area, test_offset"
        ]
    );
    let leaves_none = Pool {
        tests: vec!["test_plain".to_string()],
        unsimulated: vec!["monte_carlo".to_string()],
        ..Pool::default()
    };
    assert_eq!(
        chosen_in("plain", None, false, &leaves_none),
        [
            "unsimulated names monte_carlo, but the spec has no test that measures monte_carlo(bench().<instance>, samples = n): remove it"
        ]
    );
}
