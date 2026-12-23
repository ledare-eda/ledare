// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's reader's, printer's and checker's tests (proposals/done/looks.md,
//! step 3), on the bench and the spec of the reader's tests (tests.rs),
//! with an activity, an axis of the block's own that a formula of the
//! bench reads, and an instance that reads it. Each refusal is held to its
//! words and its place, `file:line:column: message`.

use reference_kinds::Kind;

use crate::diagnostic::{Diagnostic, File};
use crate::model::{NetGroup, References, WiringAblation, measure, monte_carlo, query, simulated};
use crate::references::{held, written};
use crate::tests::{BENCH, SPEC, replaced, schema};
use crate::{Inside, Sources, check_look, format, print_look, read_bench, read_look, read_spec};

/// The tests' bench, with a formula that reads an axis of the block's own,
/// `common_mode`, and an instance that reads it, `centred`, beside the
/// others, which read none.
fn bench() -> String {
    let bench = replaced(
        BENCH,
        "buffer = fixture(",
        "middle = condition()[\"common_mode\"]\n\nbuffer = fixture(",
    );
    replaced(
        &bench,
        "        \"settling\": settling(",
        "        \"centred\": operating_point(testbench(biased, level = middle), voltages = [net(\"out\")]),\n        \"settling\": settling(",
    )
}

/// The tests' spec, with an activity of the buffer and a test that sweeps
/// `common_mode`, which the bench's `centred` reads.
fn spec() -> String {
    let spec = replaced(
        SPEC,
        "    no_activity = \"biased at DC\",\n",
        "    activities = {\n        \"swinging\": activity(bench().buffer, stop = q(\"1 us\"), step = q(\"1 ns\"), period = q(\"100 ns\")),\n    },\n",
    );
    replaced(
        &spec,
        "        \"area\": test(",
        "        \"centred\": test(\n            conditions = sweep(\"common_mode\", q(\"0.4 V\"), q(\"0.6 V\")),\n            measures = [centred := bench().centred],\n            expect = [at_least(centred.voltages[\"out\"], q(\"0 V\"), label = \"out\")],\n        ),\n        \"area\": test(",
    )
}

/// A look of each kind of query, in its canonical text.
const LOOK: &str = r#"# A look of each kind of query.

slow = corners("ss") * temperatures(125)
start = q("100 ns")

look(
    queries = {
        "slow_levels": query(
            test = "response",
            where = slow,
            measure = "levels",
            columns = [v(net("out")), i(source("VDD")), v(net("DUT/X1/mid"))],
            keep_bias_point = True,
            doc = "The levels at ss and 125 degC, which the check simulated.",
        ),
        "swinging": query(
            activity = "swinging",
            where = corners("ff"),
            columns = [v(net("out")), i(term("DUT/M1.d"))],
            window = (start, 2 * start),
        ),
        "own": query(
            simulate = [
                bench().levels,
                monte_carlo(bench().offset, samples = 30),
                low := altered(bench().swing, testbench(level = q("0.4 V")), span = q("0.2 V")),
                inputs := operating_point(bench().buffer, voltages = [net("inp")]),
            ],
            conditions = slow * supplies(0.9),
            columns = [v(net("inp"))],
            seeds = [3, 17],
            named = ["code 3071"],
        ),
    },
)
"#;

/// Every source that `LOOK` reads, stated.
const ALL: Sources = Sources {
    spec: true,
    electromigration: true,
    plans: true,
    postlayout: false,
    spliced: false,
};

/// The first line of each diagnostic, as a reader sees it, of `look`,
/// `bench` and `spec`.
fn rendered(diagnostics: &[Diagnostic], look: &str, bench: &str, spec: &str) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (path, text) = match diagnostic.file {
                File::Bench => ("bench", bench),
                File::Spec => ("spec", spec),
                File::Look => ("look", look),
            };
            let rendered = diagnostic.render(path, text);
            rendered.lines().next().expect("a line").to_string()
        })
        .collect()
}

/// Every diagnostic of reading and checking `look` against the tests'
/// bench and spec (`bench`, `spec`), its target stating `sources`, and the
/// paths inside the block that its columns read. A look that reads prints
/// as a canonical text that reads back to its model.
fn checked(look: &str, sources: Sources) -> (Vec<String>, Vec<Inside>) {
    let (bench_text, spec_text) = (bench(), spec());
    let read = match read_look(look) {
        Ok(read) => read,
        Err(errors) => return (rendered(&errors, look, &bench_text, &spec_text), Vec::new()),
    };
    crate::print_tests::round_trips_look(&read);
    let bench = read_bench(&bench_text).expect("the bench reads");
    let spec = read_spec(&spec_text).expect("the spec reads");
    let found = check_look(&read, &bench, &spec, &schema(), sources);
    (
        rendered(&found.diagnostics, look, &bench_text, &spec_text),
        found.inside,
    )
}

/// Each query and vector of `inside`.
fn paths(inside: &[Inside]) -> Vec<(&str, String)> {
    (inside.iter())
        .map(|found| (found.query.as_str(), found.vector.written()))
        .collect()
}

/// A look of one query, `query`, its target stating `sources`.
fn one(query: &str, sources: Sources) -> Vec<String> {
    checked(
        &format!("look(\n    queries = {{\n        \"q\": {query},\n    }},\n)\n"),
        sources,
    )
    .0
}

/// That `found`, a check's diagnostics, are as many as `refusals`, in
/// their order, each beginning with its refusal's lead-in, its place and
/// what it refuses down to the list of what the files have, and that list
/// naming each of its refusal's names. The tests' bench, spec and types are
/// the format's other tests' too, which can gain a type, a measurement or a
/// net that such a list then names too, so a look's test holds the names
/// that it reads alone, and not the whole list.
fn refused_listing(found: &[String], refusals: &[(&str, &[&str])]) {
    assert_eq!(found.len(), refusals.len(), "{found:#?}");
    for (diagnostic, (lead, names)) in found.iter().zip(refusals) {
        let list = diagnostic
            .strip_prefix(lead)
            .unwrap_or_else(|| panic!("{diagnostic:?} begins with {lead:?}"));
        let listed: Vec<&str> = list
            .split(", ")
            .flat_map(|part| part.split(" and "))
            .collect();
        for name in *names {
            assert!(listed.contains(name), "{diagnostic:?} lists {name}");
        }
    }
}

const SPEC_ONLY: Sources = Sources {
    spec: true,
    electromigration: false,
    plans: false,
    postlayout: false,
    spliced: false,
};

const PLANS: Sources = Sources {
    spec: false,
    electromigration: false,
    plans: true,
    postlayout: false,
    spliced: false,
};

const ACTIVITIES: Sources = Sources {
    spec: false,
    electromigration: true,
    plans: false,
    postlayout: false,
    spliced: false,
};

// ---------------------------------------------------------------------------
// Reading and printing.
// ---------------------------------------------------------------------------

#[test]
fn the_bench_and_the_spec_of_the_looks_check() {
    assert_eq!(
        crate::tests::diagnostics(&bench(), &spec()),
        Vec::<String>::new()
    );
}

#[test]
fn a_look_of_each_kind_of_query_reads_and_checks() {
    let (found, inside) = checked(LOOK, ALL);
    assert_eq!(found, Vec::<String>::new());
    // The paths inside the block that its columns read, which the look's
    // program walks on the block's schematic.
    assert_eq!(
        paths(&inside),
        [
            ("slow_levels", "v(net(\"DUT/X1/mid\"))".to_string()),
            ("swinging", "i(term(\"DUT/M1.d\"))".to_string())
        ]
    );
}

#[test]
fn a_look_reads_into_its_model() {
    let look = read_look(LOOK).expect("the look reads");
    assert_eq!(look.file_comment, ["A look of each kind of query."]);
    let names: Vec<&str> = look.formulas.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["slow", "start"]);
    let names: Vec<&str> = look.queries.iter().map(|q| q.name.as_str()).collect();
    assert_eq!(names, ["slow_levels", "swinging", "own"]);
    let slow = &look.queries[0];
    assert!(matches!(&slow.source, Some(query::Source::Test(test)) if test.name == "response"));
    assert_eq!(slow.measure.name, "levels");
    assert!(slow.keep_bias_point);
    assert_eq!(slow.columns.len(), 3);
    assert_eq!(slow.columns[2].value.text, "v(net(\"DUT/X1/mid\"))");
    let swinging = &look.queries[1];
    assert_eq!(swinging.window.stop.text, "2 * start");
    let own = &look.queries[2];
    let Some(query::Source::Simulate(planned)) = &own.source else {
        panic!("own simulates");
    };
    let known: Vec<&str> = planned
        .measures
        .iter()
        .map(crate::read::simulated_name)
        .collect();
    assert_eq!(known, ["levels", "offset", "low", "inputs"]);
    assert_eq!(planned.measures[1].monte_carlo.samples, 30);
    let Some(simulated::Measure::Altered(low)) = &planned.measures[2].measure else {
        panic!("low is altered");
    };
    assert_eq!(low.instance.name, "swing");
    assert_eq!(low.fixture[0].name, "level");
    assert_eq!(low.arguments[0].name, "span");
    assert_eq!(own.seeds.values, [3, 17]);
    assert_eq!(own.named[0].name, "code 3071");
}

#[test]
fn a_look_prints_as_its_canonical_text_and_formats_to_it() {
    let look = read_look(LOOK).expect("the look reads");
    assert_eq!(print_look(&look), LOOK);
    let untidy = r#"# A look of each kind of query.
slow=corners('ss')*temperatures(125)
start=q('100 ns')
look(queries={"slow_levels":query(test='response',where=slow,measure='levels',columns=[v( net('out') ),i(source("VDD")),v(net("DUT/X1/mid"))],keep_bias_point=True,doc='The levels at ss and 125 degC, which the check simulated.'),
"swinging":query(activity="swinging",where=corners("ff"),columns=[v(net("out")),i(term("DUT/M1.d"))],window=(start,(2*start))),
"own":query(simulate=[bench().levels,monte_carlo(bench().offset,samples=30),low:=altered(bench().swing,testbench(level=q("0.4 V")),span=q("0.2 V")),inputs:=operating_point(bench().buffer,voltages=[net("inp")])],conditions=slow*supplies(0.9),columns=[v(net("inp"))],seeds=[3,17],named=["code 3071"],keep_bias_point=False)})
"#;
    assert_eq!(format(untidy, File::Look), Ok(LOOK.to_string()));
    // A query of no columns, as of `columns = []`, prints none.
    let none = replaced(LOOK, "columns = [v(net(\"inp\"))],", "columns = [],");
    let read = read_look(&none).expect("the look reads");
    assert!(read.queries[2].columns.is_empty());
    assert!(!print_look(&read).contains("columns = [],"));
}

/// A look's text whose one query is `query`, as `one` writes it.
fn of_one(query: &str) -> String {
    format!("look(\n    queries = {{\n        \"q\": {query},\n    }},\n)\n")
}

/// The first line of each diagnostic of reading `text`, a look.
fn read_refusals(text: &str) -> Vec<String> {
    match read_look(text) {
        Ok(_) => Vec::new(),
        Err(errors) => errors
            .iter()
            .map(|error| {
                error
                    .render("look", text)
                    .lines()
                    .next()
                    .expect("a line")
                    .to_string()
            })
            .collect(),
    }
}

#[test]
fn a_query_states_one_source_and_the_keywords_that_its_source_takes() {
    assert_eq!(
        read_refusals(&of_one("query(columns = [v(net(\"out\"))])")),
        [
            "look:3:14: query q states its source, one of test = \"...\", activity = \"...\" or simulate = [...]"
        ]
    );
    assert_eq!(
        read_refusals(&of_one(
            "query(test = \"response\", activity = \"swinging\")"
        )),
        [
            "look:3:39: query q states one source, and states test and activity: a look's other queries read the others"
        ]
    );
    assert_eq!(
        read_refusals(&of_one(
            "query(simulate = [bench().levels], where = corners(\"ss\"))"
        )),
        [
            "look:3:49: where chooses among the calls of a test or an activity, which exist: a query that simulates plans its calls at conditions = ..."
        ]
    );
    assert_eq!(
        read_refusals(&of_one(
            "query(test = \"response\", conditions = corners(\"ss\"))"
        )),
        [
            "look:3:39: conditions plan the calls of a query that simulates: a query of a test or an activity chooses among the calls that exist with where = ..."
        ]
    );
    assert_eq!(
        read_refusals(&of_one(
            "query(activity = \"swinging\", measure = \"levels\")"
        )),
        [
            "look:3:43: measure keeps one of a test's measures, by its label: a query that simulates lists its measures in simulate, and an activity's has none"
        ]
    );
    assert_eq!(
        read_refusals(&of_one("query(activity = \"swinging\", seeds = [3])")),
        [
            "look:3:43: seeds keep samples of a Monte Carlo population, and an activity's calls are of none: the electromigration pool simulates each activity once at each condition of the block's use"
        ]
    );
    assert_eq!(
        read_refusals(&of_one(
            "query(activity = \"swinging\", named = [\"code 3\"])"
        )),
        [
            "look:3:43: named keeps the simulations that a measurement type named, and an activity's simulations have no names: leave it out"
        ]
    );
    // The structure refuses it of a model that no reader made.
    let mut model = read_look(&of_one("query(activity = \"swinging\")")).expect("the look reads");
    model.queries[0].named = read_look(&of_one("query(test = \"response\", named = [\"code 3\"])"))
        .expect("the look reads")
        .queries[0]
        .named
        .clone();
    let refusals: Vec<String> = crate::structure::look(&model)
        .iter()
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(
        refusals,
        ["query q reads an activity, whose simulations have no names that named keeps"]
    );
    assert_eq!(
        read_refusals("look(queries = {})\n"),
        [
            "look:1:16: a look has one query or more, as queries = {\"slow\": query(test = \"decisions\", ...)}"
        ]
    );
}

#[test]
fn a_computed_column_is_labelled_and_a_bare_term_is_named_by_its_vector() {
    let read = read_look(&of_one(
        "query(test = \"response\", columns = [v(net(\"out\")), gain := v(net(\"out\")) / v(net(\"inp\")), inp := v(net(\"inp\"))])",
    ))
    .expect("the look reads");
    let columns = &read.queries[0].columns;
    let labels: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(labels, ["", "gain", "inp"]);
    assert_eq!(
        columns[1].value.text, "v(net(\"out\")) / v(net(\"inp\"))",
        "the label is the column's, not its expression's"
    );
    let unlabelled = "a computed column is labelled with its name, as vod := v(net(\"outp\")) - v(net(\"outn\")): a bare term, as v(net(\"outp\")), is named by its vector";
    for column in [
        "v(net(\"out\")) - v(net(\"inp\"))",
        "abs(i(source(\"VDD\")))",
        "q(\"1 V\")",
        "phase(v(net(\"out\")))",
    ] {
        assert_eq!(
            read_refusals(&of_one(&format!(
                "query(test = \"response\", columns = [{column}])"
            ))),
            [format!("look:3:50: {unlabelled}")],
            "{column}"
        );
    }
    assert_eq!(
        read_refusals(&of_one(
            "query(test = \"response\", columns = [v(\"out\", \"inp\")])"
        )),
        [
            "look:3:50: `v` takes one reference, by position, as v(net(\"outp\")) or v(term(\"DUT/M1.d\"))"
        ]
    );
    // A function that neither the formula language nor a look's columns
    // have.
    refused_listing(
        &read_refusals(&of_one(
            "query(test = \"response\", columns = [x := angle(v(net(\"out\")))])",
        )),
        &[(
            "look:3:55: no function is named angle: the functions are ",
            &["abs", "sqrt", "phase", "real"],
        )],
    );
    // A formula reads a plot's vectors as a column does: a column's.
    let read = read_look(
        "t = v(net(\"out\")) / v(net(\"inp\"))\n\nlook(queries = {\"q\": query(test = \"response\", columns = [g := t])})\n",
    )
    .expect("the look reads");
    assert_eq!(read.formulas[0].name, "t");
    // Two of one name, by label or by vector, and a label that a formula
    // names, which a later column would read ambiguously.
    assert_eq!(
        read_refusals(&of_one(
            "query(test = \"response\", columns = [g := v(net(\"out\")), g := v(net(\"inp\"))])"
        )),
        ["look:3:70: columns has g twice"]
    );
    let (found, _) = checked(
        "t = q(\"1 V\")\n\nlook(queries = {\"q\": query(test = \"response\", columns = [t := v(net(\"out\")) - t])})\n",
        SPEC_ONLY,
    );
    assert_eq!(
        found,
        [
            "look:3:58: t is a formula's name, and a label names a column that a later one reads by it: label it otherwise"
        ]
    );
}

#[test]
fn a_vector_is_of_a_kind_that_its_word_reads() {
    let activity = Sources {
        electromigration: true,
        ..Sources::default()
    };
    for (column, refusal) in [
        (
            "v(\"out\")",
            "look:3:52: `v` takes a net, a terminal, a port of a part or an extracted net, not a string: write `net(\"out\")`",
        ),
        (
            "v(\"DUT/M1.d\")",
            "look:3:52: `v` takes a net, a terminal, a port of a part or an extracted net, not a string: write `net(\"DUT/M1.d\")`, `term(\"DUT/M1.d\")`, `port(\"DUT/M1.d\")` or `extracted_net(\"DUT/M1.d\")`",
        ),
        (
            "i(\"VDD\")",
            "look:3:52: `i` takes a source or a terminal, not a string: write `source(\"VDD\")`",
        ),
        (
            "v(source(\"VDD\"))",
            "look:3:52: `v` takes a net, a terminal, a port of a part or an extracted net, and `source(\"VDD\")` is a source",
        ),
        (
            "i(net(\"DUT/tail\"))",
            "look:3:52: `i` takes a source or a terminal, and `net(\"DUT/tail\")` is a net",
        ),
        (
            "i(extracted_net(\"DUT/tail.t1\"))",
            "look:3:52: `i` takes a source or a terminal, and `extracted_net(\"DUT/tail.t1\")` is an extracted net",
        ),
        (
            "v(extracted_net(\"out\"))",
            "look:3:52: `extracted_net(\"out\")` names no extracted net: it is inside a block, by its path, `DUT/bias.t1`",
        ),
        ("v(net(out))", "look:3:56: `net` takes one string literal"),
        (
            "v(term(\"VDD.p\"))",
            "look:3:50: v(term(\"VDD.p\")) names a connection of the fixture's own, and `v` reads one inside the block under test, by its path, as v(term(\"DUT/M1.d\")): read the net that it is on, as v(net(\"out\"))",
        ),
        (
            "v(port(\"DUT.out\"))",
            "look:3:50: v(port(\"DUT.out\")) names a connection of the fixture's own, and `v` reads one inside the block under test, by its path, as v(port(\"DUT/X1.y\")): read the net that it is on, as v(net(\"out\"))",
        ),
        (
            "i(term(\"VDD.p\"))",
            "look:3:50: i(term(\"VDD.p\")) names a connection of the fixture's own, and `i` reads one inside the block under test, by its path, as i(term(\"DUT/M1.d\")): read the current of a voltage source of the fixture's, as i(source(\"VDD\"))",
        ),
        (
            "i(source(\"DUT/V1\"))",
            "look:3:50: i(source(\"DUT/V1\")) names a source inside the block under test, and `i` reads a voltage source of the fixture's, as i(source(\"VDD\")), or the current into a device's terminal inside the block, as i(term(\"DUT/M1.d\"))",
        ),
    ] {
        assert_eq!(
            one(
                &format!("query(test = \"response\", columns = [{column}])"),
                SPEC_ONLY
            ),
            [refusal],
            "{column}"
        );
    }
    // An activity's query names the schematic's paths, whatever the target reads,
    // and a computed column hides no vector.
    assert_eq!(
        one(
            "query(activity = \"swinging\", columns = [twice := 2 * v(extracted_net(\"DUT/tail.t1\"))])",
            Sources {
                postlayout: true,
                spliced: true,
                ..activity
            }
        )
        .last()
        .map(String::as_str),
        Some(
            "look:3:67: v(extracted_net(\"DUT/tail.t1\")) names a net of an extracted circuit, and an activity's query names what it reads as the schematic does: read a net of the schematic, as v(net(\"DUT/tail\")), or a terminal, as v(term(\"DUT/M1.d\"))"
        )
    );
    // Two kinds of one name are two vectors, of which the schematic refuses
    // one (ledare/spec/runner/look_paths.rs).
    let (found, inside) = checked(
        "look(queries = {\"q\": query(test = \"response\", columns = [v(term(\"DUT/M1.d\")), drop := v(extracted_net(\"DUT/M1.d\")) - v(net(\"out\"))])})\n",
        SPEC_ONLY,
    );
    assert_eq!(found, Vec::<String>::new());
    assert_eq!(
        paths(&inside),
        [
            ("q", "v(term(\"DUT/M1.d\"))".to_string()),
            ("q", "v(extracted_net(\"DUT/M1.d\"))".to_string())
        ]
    );
}

#[test]
fn a_column_is_typed_as_a_formula_is() {
    // The StrongARM's leg 4, on the buffer: a difference in V, a power in
    // V*A, a formula of values read as one value at every row, and a
    // column formula, which no table exports; and, as like units cancel, a
    // number less a ratio in V/V, and the log10 of one's magnitude.
    let look = r#"half = q("0.5 V")
t = v(net("out")) / v(net("inp"))

look(
    queries = {
        "q": query(
            test = "response",
            columns = [
                vod := v(net("out")) - v(net("inp")),
                power := -v(net("out")) * i(source("VDD")),
                above := vod - half,
                closed := t / (q("1 V/V") - t),
                gain_db := amplitude_db(abs(t)),
                angle := phase(closed),
                parts := real(t) - imag(t),
                one_less := 1 - t,
                gain_figure := 20 * log10(abs(t)),
            ],
        ),
    },
)
"#;
    let (found, _) = checked(look, SPEC_ONLY);
    assert_eq!(found, Vec::<String>::new());
    let refusals = [
        (
            "sum := v(net(\"out\")) + i(source(\"VDD\"))",
            "look:3:57: can't add V (at 3:57) to A (at 3:73): an addition's operands are of one dimension",
        ),
        (
            "ahead := later + v(net(\"out\")), later := v(net(\"inp\"))",
            "look:3:59: later is a column after this one: a column reads the formulas and the columns before it",
        ),
        (
            "itself := itself + v(net(\"out\"))",
            "look:3:60: itself is a column and this one: a column reads the formulas and the columns before it",
        ),
        (
            "level := log10(v(net(\"out\")))",
            "look:3:59: log10 takes a value of no dimension, as 2, 50 % or 2 V/V, not V (at 3:65)",
        ),
    ];
    for (columns, refusal) in refusals {
        let (found, _) = checked(
            &of_one(&format!(
                "query(test = \"response\", columns = [{columns}])"
            )),
            SPEC_ONLY,
        );
        assert_eq!(found, [refusal], "{columns}");
    }
    // A column formula reads the formulas above it, and one that no column
    // reads is a formula that nothing reads.
    let (found, _) = checked(
        "a = b * v(net(\"out\"))\nb = v(net(\"inp\"))\n\nlook(queries = {\"q\": query(test = \"response\", columns = [g := a])})\n",
        SPEC_ONLY,
    );
    assert_eq!(
        found,
        ["look:1:5: b is bound below a: a formula reads the formulas bound above it"]
    );
    let (found, _) = checked(
        "t = v(net(\"out\"))\n\nlook(queries = {\"q\": query(test = \"response\", columns = [v(net(\"inp\"))])})\n",
        SPEC_ONLY,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("look:1:1: "), "{found:?}");
}

#[test]
fn a_column_formulas_vectors_are_its_querys_terms() {
    // A vector that a column reads through a column formula is held to the
    // fixtures that the query reads, at its place in the formula, and a
    // path inside the block is walked as a bare term's is.
    let (found, inside) = checked(
        "t = v(net(\"mid\")) - v(net(\"DUT/X1/mid\"))\n\nlook(queries = {\"q\": query(test = \"response\", columns = [g := t])})\n",
        SPEC_ONLY,
    );
    refused_listing(
        &found,
        &[(
            "look:1:5: fixture buffer has no net mid, where v(net(\"mid\")) reads a net's voltage: its nets are ",
            &["inp", "out"],
        )],
    );
    assert_eq!(
        paths(&inside),
        [("q", "v(net(\"DUT/X1/mid\"))".to_string())]
    );
}

#[test]
fn seeds_named_and_a_window_are_of_their_forms() {
    for (keyword, refusal) in [
        (
            "seeds = []",
            "look:3:47: seeds keeps one sample or more, as seeds = [17]: leave it out to keep every one",
        ),
        (
            "seeds = [0]",
            "look:3:48: a seed is a sample's number, a whole number from 1, as 17",
        ),
        ("seeds = [3, 3]", "look:3:51: seeds has 3 twice"),
        (
            "named = []",
            "look:3:47: named keeps one simulation or more, as named = [\"code 3071\"]: leave it out to keep every one",
        ),
        ("named = [\"a\", \"a\"]", "look:3:53: named has a twice"),
        (
            "window = q(\"1 ns\")",
            "look:3:48: window is the range of a plot's axis that a query exports, its start and its stop, as window = (period, 2 * period)",
        ),
        (
            "keep_bias_point = 1",
            "look:3:57: keep_bias_point is True or False",
        ),
    ] {
        assert_eq!(
            read_refusals(&of_one(&format!("query(test = \"response\", {keyword})"))),
            [refusal],
            "{keyword}"
        );
    }
}

#[test]
fn a_role_that_a_query_binds_takes_its_kind_as_a_benchs_does() {
    for (measure, refusal) in [
        (
            "low := altered(bench().swing, output = source(\"VIN\"))",
            "look:3:71: output takes a net, and `source(\"VIN\")` is a source",
        ),
        (
            "inputs := operating_point(bench().buffer, voltages = [source(\"VIN\")])",
            "look:3:86: voltages takes a net, and `source(\"VIN\")` is a source",
        ),
        (
            "inputs := operating_point(bench().buffer, voltages = [\"inp\"])",
            "look:3:86: voltages takes a net, not a string: write `net(\"inp\")`",
        ),
        (
            "loop := broken_loop(bench().buffer, broken_at = term(\"VIN.p\"))",
            "look:3:80: VIN.p isn't a terminal inside buffer's block under test, where broken_at binds a MOSFET's drain, gate or source inside the block under test, by its path, as term(\"DUT/M11.g\"): its block under test is DUT",
        ),
    ] {
        assert_eq!(
            one(&format!("query(simulate = [{measure}])"), PLANS),
            [refusal],
            "{measure}"
        );
    }
}

#[test]
fn a_measure_that_a_query_simulates_is_of_its_forms() {
    for (measure, refusal) in [
        (
            "altered(bench().swing, span = q(\"0.2 V\"))",
            "look:3:32: altered(...) is labelled with the name that its calls are known by, as top := altered(...)",
        ),
        (
            "operating_point(bench().buffer, voltages = [net(\"inp\")])",
            "look:3:32: an instance written whole is labelled with the name that its calls are known by, as top := an instance written whole",
        ),
        (
            "low := altered(bench().swing, testbench(bench().biased, level = q(\"0.4 V\")))",
            "look:3:72: testbench(...) in altered(...) replaces parameters of the instance's own fixture, and names none: write their keywords alone",
        ),
        (
            "low := altered(bench().swing)",
            "look:3:39: altered(...) replaces one parameter or more: measure bench().swing alone as the bench does",
        ),
        (
            "gradients(bench().offset)",
            "look:3:32: simulate plans Monte Carlo samples, and no gradients' cases, which the drawn layout's fingers shift: a query of the test that measures them reads them",
        ),
        (
            "bench().levels, bench().levels",
            "look:3:48: simulate has levels twice: label one of them, as other := bench().levels",
        ),
    ] {
        assert_eq!(
            read_refusals(&of_one(&format!("query(simulate = [{measure}])"))),
            [refusal],
            "{measure}"
        );
    }
    // An instance written whole as the bench writes one, its doc too, which
    // an instance copied from the bench keeps, and which prints back.
    let own = "query(simulate = [own := operating_point(bench().buffer, voltages = [net(\"inp\")], doc = \"Its input.\")])";
    assert_eq!(read_refusals(&of_one(own)), Vec::<String>::new());
    let read = read_look(&of_one(own)).expect("the look reads");
    let Some(query::Source::Simulate(planned)) = &read.queries[0].source else {
        panic!("q simulates");
    };
    let Some(simulated::Measure::Written(written)) = &planned.measures[0].measure else {
        panic!("own is written whole");
    };
    assert_eq!(written.doc, "Its input.");
    assert_eq!(one(own, PLANS), Vec::<String>::new());
    // It names its fixture as a look reads the bench's, bench().buffer,
    // inside testbench(...) too; the bench's own spelling, which binds the
    // fixture's name in the bench alone, is refused.
    assert_eq!(
        one(
            "query(simulate = [own := operating_point(testbench(bench().biased, level = q(\"0.5 V\")), voltages = [net(\"out\")])])",
            PLANS
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        one(
            "query(simulate = [own := operating_point(buffer, voltages = [net(\"inp\")])])",
            PLANS
        ),
        ["look:3:55: a look reads a fixture of its bench as bench().buffer"]
    );
    assert_eq!(
        one(
            "query(simulate = [own := operating_point(testbench(biased, level = q(\"0.5 V\")), voltages = [net(\"out\")])])",
            PLANS
        ),
        ["look:3:65: a look reads a fixture of its bench as bench().biased"]
    );
}

#[test]
fn two_columns_of_one_name_are_refused() {
    // A bare term is named by its vector, as the format writes it.
    assert_eq!(
        read_refusals(&of_one(
            "query(test = \"response\", columns = [v(net(\"out\")), i(source(\"out\")), v( net('out') )])"
        )),
        ["look:3:83: columns has v(net(\"out\")) twice"]
    );
    let mut model = read_look(&of_one(
        "query(test = \"response\", columns = [v(net(\"out\")), v(net(\"inp\"))])",
    ))
    .expect("the look reads");
    model.queries[0].columns[1] = model.queries[0].columns[0].clone();
    let refusals: Vec<String> = crate::structure::look(&model)
        .iter()
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(refusals, ["columns has v(net(\"out\")) twice"]);
}

/// A query's population of `offset` whose keywords after `samples` are
/// `mask`, as `of_one` writes it.
fn masked(mask: &str) -> String {
    of_one(&format!(
        "query(simulate = [offsets := monte_carlo(bench().offset, samples = 30{mask})])"
    ))
}

/// The column, from 1, at which `found` first stands in `text`'s third line,
/// where `of_one` writes its query.
fn column(text: &str, found: &str) -> usize {
    let line = text.lines().nth(2).expect("a third line");
    line.find(found)
        .unwrap_or_else(|| panic!("{found:?} in {line:?}"))
        + 1
}

#[test]
fn a_populations_mask_reads_sorted_and_prints_after_samples() {
    // Each of only, only = [] and without, its paths read sorted, and each
    // checks.
    let look = r#"look(
    queries = {
        "full": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30)],
        ),
        "matched": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30, only = [])],
            seeds = [1],
        ),
        "pair": query(
            simulate = [
                offsets := monte_carlo(bench().offset, samples = 30, only = [part("DUT/M2"), part("DUT/M1")]),
            ],
        ),
        "rest": query(
            simulate = [
                offsets := monte_carlo(
                    bench().offset,
                    samples = 30,
                    without = [part("XDRIVER"), part("DUT/X1/M3"), part("DUT/M1")],
                ),
            ],
        ),
    },
)
"#;
    let read = read_look(look).expect("the look reads");
    let masks: Vec<Option<(&str, Vec<&str>)>> = read
        .queries
        .iter()
        .map(|asked| {
            let Some(query::Source::Simulate(planned)) = &asked.source else {
                panic!("{} simulates", asked.name);
            };
            match &planned.measures[0].monte_carlo.mask {
                Some(monte_carlo::Mask::Only(found)) => Some((
                    "only",
                    found.names.iter().map(|n| n.name.as_str()).collect(),
                )),
                Some(monte_carlo::Mask::Without(found)) => Some((
                    "without",
                    found.names.iter().map(|n| n.name.as_str()).collect(),
                )),
                None => None,
            }
        })
        .collect();
    assert_eq!(
        masks,
        [
            None,
            Some(("only", vec![])),
            Some(("only", vec!["DUT/M1", "DUT/M2"])),
            Some(("without", vec!["DUT/M1", "DUT/X1/M3", "XDRIVER"])),
        ]
    );
    // The printer writes each after samples, its paths sorted, which the
    // formatter gives of the text as written.
    let canonical = print_look(&read);
    assert!(
        canonical.contains(
            "samples = 30,\n                    only = [part(\"DUT/M1\"), part(\"DUT/M2\")],"
        ),
        "{canonical}"
    );
    assert!(
        canonical.contains("without = [part(\"DUT/M1\"), part(\"DUT/X1/M3\"), part(\"XDRIVER\")],"),
        "{canonical}"
    );
    assert!(
        canonical.contains("samples = 30, only = [])],"),
        "{canonical}"
    );
    assert_eq!(format(look, File::Look), Ok(canonical.clone()));
    assert_eq!(
        print_look(&read_look(&canonical).expect("it reads back")),
        canonical
    );
    let (found, _) = checked(look, PLANS);
    assert_eq!(found, Vec::<String>::new());
    // A model's paths out of order print sorted, as the reader reads them.
    let mut model = read.clone();
    let Some(query::Source::Simulate(planned)) = &mut model.queries[2].source else {
        panic!("pair simulates");
    };
    let Some(monte_carlo::Mask::Only(found)) = &mut planned.measures[0]
        .monte_carlo
        .as_option_mut()
        .expect("a population")
        .mask
    else {
        panic!("pair's is only");
    };
    found.names.reverse();
    assert_eq!(print_look(&model), canonical);
}

#[test]
fn a_populations_mask_is_refused_where_it_says_nothing_or_names_no_device() {
    let both = masked(", only = [part(\"DUT/M1\")], without = [part(\"DUT/M2\")]");
    let none = masked(", without = []");
    let list = masked(", only = \"DUT/M1\"");
    let word = masked(", only = [DUT]");
    let twice = masked(", only = [part(\"DUT/M1\"), part(\"DUT/M2\"), part(\"DUT/M1\")]");
    let under = masked(", without = [part(\"DUT/X1/M3\"), part(\"DUT/X1\")]");
    let inside = masked(", only = [part(\"DUT/X1\"), part(\"DUT/X1/M3\")]");
    let string = masked(", only = [\"DUT/M1\"]");
    let pin = masked(", only = [term(\"DUT/M1.d\")]");
    let group = masked(", without = [part(\"DUT/M1+M2\")]");
    let formless = masked(", only = [part(\"DUT/\")]");
    let cases = [
        (
            &both,
            column(&both, "without"),
            "monte_carlo states only or without, not both: only lists the devices that draw mismatch, and without those that don't".to_string(),
        ),
        (
            &none,
            column(&none, "[])"),
            "without = [] leaves out no device, as leaving it out does: leave it out, or write only = [] for samples in which no device draws".to_string(),
        ),
        (
            &list,
            column(&list, "\"DUT/M1\""),
            "only lists the paths of the devices that draw mismatch, as only = [part(\"DUT/MFN\"), part(\"DUT/MFP\")], or none, only = []".to_string(),
        ),
        (
            &word,
            column(&word, "DUT]"),
            "each of only takes a part, not a name: write `part(\"M1\")`".to_string(),
        ),
        (
            &twice,
            column(&twice, "part(\"DUT/M1\")])"),
            "only has part(\"DUT/M1\") twice".to_string(),
        ),
        (
            &under,
            column(&under, "part(\"DUT/X1\")"),
            "without lists part(\"DUT/X1\") and part(\"DUT/X1/M3\"), which is under it: part(\"DUT/X1\") takes every device under it".to_string(),
        ),
        (
            &inside,
            column(&inside, "part(\"DUT/X1/M3\")"),
            "only lists part(\"DUT/X1\") and part(\"DUT/X1/M3\"), which is under it: part(\"DUT/X1\") takes every device under it".to_string(),
        ),
        (
            &string,
            column(&string, "\"DUT/M1\""),
            "each of only takes a part, not a string: write `part(\"DUT/M1\")`".to_string(),
        ),
        (
            &pin,
            column(&pin, "term("),
            "each of only takes a part, and `term(\"DUT/M1.d\")` is a terminal".to_string(),
        ),
        (
            &group,
            column(&group, "part("),
            "`part(\"DUT/M1+M2\")` names no part: a name is a letter or `_`, then letters, digits and `_`".to_string(),
        ),
        (
            &formless,
            column(&formless, "part("),
            "`part(\"DUT/\")` names no part: a name is a letter or `_`, then letters, digits and `_`".to_string(),
        ),
    ];
    for (text, at, refusal) in cases {
        assert_eq!(
            read_refusals(text),
            [format!("look:3:{at}: {refusal}")],
            "{text}"
        );
    }
}

#[test]
fn a_models_mask_is_held_as_the_reader_holds_one() {
    let mut model = read_look(&masked(", without = [part(\"DUT/M1\"), part(\"DUT/X1\")]"))
        .expect("the look reads");
    let Some(query::Source::Simulate(planned)) = &mut model.queries[0].source else {
        panic!("q simulates");
    };
    let Some(monte_carlo::Mask::Without(found)) = &mut planned.measures[0]
        .monte_carlo
        .as_option_mut()
        .expect("a population")
        .mask
    else {
        panic!("its mask is without");
    };
    found.names[1].name = "DUT/M1/M3".to_string();
    let refusals: Vec<String> = crate::structure::look(&model)
        .iter()
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(
        refusals,
        [
            "without lists part(\"DUT/M1\") and part(\"DUT/M1/M3\"), which is under it: part(\"DUT/M1\") takes every device under it"
        ]
    );
    let Some(query::Source::Simulate(planned)) = &mut model.queries[0].source else {
        panic!("q simulates");
    };
    let Some(monte_carlo::Mask::Without(found)) = &mut planned.measures[0]
        .monte_carlo
        .as_option_mut()
        .expect("a population")
        .mask
    else {
        panic!("its mask is without");
    };
    found.names[1].name = "DUT/X1".to_string();
    found.names[1].kind = crate::references::held(Kind::Net);
    let refusals: Vec<String> = crate::structure::look(&model)
        .iter()
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(
        refusals,
        ["each of without takes a part, and `net(\"DUT/X1\")` is a net"]
    );
    let Some(query::Source::Simulate(planned)) = &mut model.queries[0].source else {
        panic!("q simulates");
    };
    let Some(monte_carlo::Mask::Without(found)) = &mut planned.measures[0]
        .monte_carlo
        .as_option_mut()
        .expect("a population")
        .mask
    else {
        panic!("its mask is without");
    };
    found.names.clear();
    let refusals: Vec<String> = crate::structure::look(&model)
        .iter()
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(refusals, [crate::read::WITHOUT_NONE]);
}

#[test]
fn a_spec_refuses_a_populations_mask_in_words_that_point_to_a_look() {
    for word in ["only", "without"] {
        let spec = replaced(
            SPEC,
            "monte_carlo(bench().offset, samples = 30)",
            &format!("monte_carlo(bench().offset, samples = 30, {word} = [part(\"DUT/M1\")])"),
        );
        let errors = read_spec(&spec).expect_err("a spec refuses it");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].message,
            format!(
                "monte_carlo has no keyword {word} in a spec, whose samples vary every device, as the block's use does: a look's query that simulates says which devices vary, as monte_carlo(bench().offset, samples = 30, {word} = [part(\"DUT/M1\")])"
            )
        );
        // A model's, which no file could write, as its structure holds it.
        let mut model = read_spec(SPEC).expect("the spec reads");
        let population = model
            .tests
            .iter_mut()
            .flat_map(|test| test.measures.iter_mut())
            .find_map(|found| match &mut found.population {
                Some(measure::Population::MonteCarlo(population)) => Some(population),
                _ => None,
            })
            .expect("a population");
        let paths = Box::new(References::default());
        population.mask = Some(if word == "only" {
            monte_carlo::Mask::Only(paths)
        } else {
            monte_carlo::Mask::Without(paths)
        });
        let refusals: Vec<String> = crate::structure::spec(&model)
            .iter()
            .map(|found| found.message.clone())
            .collect();
        assert_eq!(refusals, [crate::names::masked_in_a_spec(word)]);
    }
}

/// A target that plans the look's own pool after layout.
const EXTRACTED: Sources = Sources {
    postlayout: true,
    ..PLANS
};

#[test]
fn a_wiring_ablation_wraps_an_instance_and_prints_its_largest() {
    let look = r#"look(
    queries = {
        "slow": query(
            simulate = [
                wiring_ablation(bench().levels),
                fewer := wiring_ablation(bench().levels, largest = 40),
                low := wiring_ablation(altered(bench().swing, span = q("0.2 V")), largest = 1),
                inputs := wiring_ablation(operating_point(bench().buffer, voltages = [net("inp")])),
                bench().offset,
            ],
            conditions = corners("ss"),
            columns = [v(net("inp"))],
        ),
    },
)
"#;
    let read = read_look(look).expect("the look reads");
    let Some(query::Source::Simulate(planned)) = &read.queries[0].source else {
        panic!("slow simulates");
    };
    let largest: Vec<Option<u32>> = (planned.measures.iter())
        .map(|found| found.wiring_ablation.as_option().map(|found| found.largest))
        .collect();
    assert_eq!(largest, [Some(0), Some(40), Some(1), Some(0), None]);
    assert!(planned.measures.iter().all(|m| m.monte_carlo.is_unset()));
    assert_eq!(print_look(&read), look);
    assert_eq!(checked(look, EXTRACTED).0, Vec::<String>::new());
}

#[test]
fn a_wiring_ablations_groups_print_before_its_largest() {
    let look = r#"look(
    queries = {
        "slow": query(
            simulate = [
                wiring_ablation(
                    bench().levels,
                    together = {
                        "slices": [net("DUT/mid[0]"), net("DUT/X1/mid"), port("DUT.outp")],
                        "DAC": [part("DUT/XD")],
                    },
                    largest = 40,
                ),
                few := wiring_ablation(bench().levels, together = {"_all": [part("DUT/XD")]}),
            ],
        ),
    },
)
"#;
    let read = read_look(look).expect("the look reads");
    let Some(query::Source::Simulate(planned)) = &read.queries[0].source else {
        panic!("slow simulates");
    };
    let groups: Vec<(&str, Vec<String>)> = (planned.measures[0].wiring_ablation.together.iter())
        .map(|group| (&*group.name, group.nets.iter().map(written).collect()))
        .collect();
    let slices = [
        "net(\"DUT/mid[0]\")",
        "net(\"DUT/X1/mid\")",
        "port(\"DUT.outp\")",
    ];
    assert_eq!(
        groups,
        [
            ("slices", slices.map(String::from).to_vec()),
            ("DAC", vec!["part(\"DUT/XD\")".to_string()]),
        ]
    );
    assert_eq!(print_look(&read), look);
    let other_way = look.replace(
        "together = {\"_all\": [part(\"DUT/XD\")]}",
        "largest = 3, together = {\"_all\": [part(\"DUT/X\")]}",
    );
    let read = read_look(&other_way).expect("in either order");
    let printed = print_look(&read);
    let place = |of: &str| printed.find(of).expect(of);
    assert!(place("DUT/X\"") < place("largest = 3"), "{printed}");
    assert_eq!(checked(look, EXTRACTED).0, Vec::<String>::new());
}

/// Each refusal of a wiring ablation's `together` that the file alone shows, as a
/// file and, where a model can hold it, as a model.
#[test]
fn a_wiring_ablations_groups_are_refused_where_they_name_no_nets() {
    let of = |together: &str| {
        of_one(&format!(
            "query(simulate = [wiring_ablation(bench().offset, together = {together})])"
        ))
    };
    let lists = "slices lists the nets that count as one, at least one, as [net(\"DUT/mid0\"), port(\"DUT.outp\"), part(\"DUT/XD\")]";
    let takes = "each of slices takes a net, a port of a part or a part";
    let form =
        "a name is a letter or an underscore, then letters, digits and underscores, as \"slices\"";
    let nets = r#"[net("DUT/a")]"#;
    for (together, at, refusal) in [
        (
            "{}".to_string(),
            "{}",
            "together names one group of nets or more, as {\"slices\": [net(\"DUT/mid0\"), net(\"DUT/mid1\")]}: leave it out to name none".to_string(),
        ),
        (
            nets.to_string(),
            "[net(",
            "together is a dict, {\"name\": ...}".to_string(),
        ),
        ("{\"slices\": []}".to_string(), "[]", lists.to_string()),
        (
            "{\"slices\": net(\"DUT/a\")}".to_string(),
            "net(",
            lists.to_string(),
        ),
        (
            format!("{{\"slices\": {nets}, \"slices\": {nets}}}"),
            "\"slices\": [net(\"DUT/a\")]}",
            "together has slices twice".to_string(),
        ),
        (
            format!("{{\"a+b\": {nets}}}"),
            "\"a+b",
            format!("\"a+b\" is no name of together: {form}"),
        ),
        (
            format!("{{\"\": {nets}}}"),
            "\"\"",
            format!("\"\" is no name of together: {form}"),
        ),
        (
            "{\"slices\": [net(\"DUT/a\"), net(\"DUT/b\"), net(\"DUT/a\")]}".to_string(),
            "net(\"DUT/a\")]",
            "slices has net(\"DUT/a\") twice".to_string(),
        ),
        (
            "{\"slices\": [\"DUT/a\"]}".to_string(),
            "\"DUT/a",
            format!("{takes}, not a string: write `net(\"DUT/a\")` or `part(\"DUT/a\")`"),
        ),
        (
            "{\"slices\": [term(\"DUT/M1.d\")]}".to_string(),
            "term(",
            format!("{takes}, and `term(\"DUT/M1.d\")` is a terminal"),
        ),
        (
            "{\"slices\": [port(\"outp\")]}".to_string(),
            "port(",
            format!("{takes}, and `port(\"outp\")` is a port of the block"),
        ),
        (
            "{\"slices\": [extracted_net(\"DUT/a.t1\")]}".to_string(),
            "extracted_net(",
            format!("{takes}, and `extracted_net(\"DUT/a.t1\")` is an extracted net"),
        ),
    ] {
        let text = of(&together);
        assert_eq!(
            read_refusals(&text),
            [format!("look:3:{}: {refusal}", column(&text, at))],
            "{text}"
        );
    }
    // The same of a model.
    let of_model = |change: &dyn Fn(&mut Vec<NetGroup>)| -> Vec<String> {
        let mut model =
            read_look(&of("{\"slices\": [net(\"DUT/a\"), net(\"DUT/b\")]}")).expect("it reads");
        let Some(query::Source::Simulate(planned)) = &mut model.queries[0].source else {
            panic!("q simulates");
        };
        let ablation = planned.measures[0].wiring_ablation.get_or_insert_default();
        change(&mut ablation.together);
        (crate::structure::look(&model).iter())
            .map(|found| found.message.clone())
            .collect()
    };
    assert_eq!(of_model(&|groups| groups[0].nets.clear()), [lists]);
    assert_eq!(
        of_model(&|groups| groups.push(groups[0].clone())),
        ["together has slices twice"]
    );
    assert_eq!(
        of_model(&|groups| groups[0].name = "a|b".to_string()),
        [format!("\"a|b\" is no name of together: {form}")]
    );
    assert_eq!(
        of_model(&|groups| groups[0].nets[1] = groups[0].nets[0].clone()),
        ["slices has net(\"DUT/a\") twice"]
    );
    assert_eq!(
        of_model(&|groups| groups[0].nets[0].kind = held(Kind::Terminal)),
        [format!("{takes}, and `term(\"DUT/a\")` is a terminal")]
    );
}

#[test]
fn a_wiring_ablation_is_refused_where_its_form_or_what_it_wraps_is_none() {
    let of = |measure: &str| of_one(&format!("query(simulate = [cycles := {measure}])"));
    let one = "a measure of simulate is one population, monte_carlo(..., samples = 30) or wiring_ablation(...), of no other";
    let largest = "largest is a whole number of classes of capacitance, at least 1, as 40";
    for (measure, at, refusal) in [
        (
            "wiring_ablation(monte_carlo(bench().offset, samples = 30))",
            "monte_carlo",
            one,
        ),
        (
            "monte_carlo(wiring_ablation(bench().offset), samples = 30)",
            "wiring_ablation",
            one,
        ),
        (
            "wiring_ablation(wiring_ablation(bench().offset))",
            "wiring_ablation(bench",
            one,
        ),
        (
            "wiring_ablation(gradients(bench().offset))",
            "gradients",
            "simulate plans Monte Carlo samples, and no gradients' cases, which the drawn layout's fingers shift: a query of the test that measures them reads them",
        ),
        (
            "wiring_ablation(bench().offset, largest = 0)",
            "0)",
            largest,
        ),
        (
            "wiring_ablation(bench().offset, largest = 2.5)",
            "2.5",
            largest,
        ),
    ] {
        let text = of(measure);
        assert_eq!(
            read_refusals(&text),
            [format!("look:3:{}: {refusal}", column(&text, at))],
            "{text}"
        );
    }
    // Both populations, which no file could write, as the structure holds a
    // model.
    let mut model = read_look(&of("monte_carlo(bench().offset, samples = 30)")).expect("it reads");
    let Some(query::Source::Simulate(planned)) = &mut model.queries[0].source else {
        panic!("q simulates");
    };
    planned.measures[0].wiring_ablation = WiringAblation::default().into();
    let refusals: Vec<String> = (crate::structure::look(&model).iter())
        .map(|found| found.message.clone())
        .collect();
    assert_eq!(refusals, [one]);
}

#[test]
fn a_query_of_a_wiring_ablation_reads_the_extracted_circuit_and_no_node_of_its_wiring() {
    let ablated = "query(simulate = [wiring_ablation(bench().levels)]";
    assert_eq!(
        one(&format!("{ablated})"), PLANS),
        [
            "look:3:9: query q takes out parts of the extracted circuit's wiring, which the target doesn't read: set postlayout = True"
        ]
    );
    // A net of the schematic and a terminal are there in every case.
    let reads = "columns = [v(net(\"DUT/tail\")), v(term(\"DUT/M1.d\"))]";
    assert_eq!(
        one(&format!("{ablated}, {reads})"), EXTRACTED),
        Vec::<String>::new()
    );
    let node = "columns = [v(extracted_net(\"DUT/tail.t1\"))]";
    assert_eq!(
        one(
            &format!("query(simulate = [bench().levels], {node})"),
            EXTRACTED
        ),
        Vec::<String>::new()
    );
    let refused = one(&format!("{ablated}, {node})"), EXTRACTED);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(
            "v(extracted_net(\"DUT/tail.t1\")) names a node of the wiring, which some cases of wiring_ablation(...) don't have"
        ),
        "{refused:?}"
    );
    let seeded = one(
        "query(simulate = [wiring_ablation(bench().levels), monte_carlo(bench().offset, samples = 30)], seeds = [3])",
        EXTRACTED,
    );
    assert_eq!(seeded.len(), 1, "{seeded:?}");
    assert!(
        seeded[0].contains(
            "query q plans a wiring ablation, whose cases are no Monte Carlo samples, which seeds keeps"
        ),
        "{seeded:?}"
    );
}

#[test]
fn a_spec_refuses_a_wiring_ablation_in_words_that_point_to_a_look() {
    let spec = replaced(
        SPEC,
        "monte_carlo(bench().offset, samples = 30)",
        "wiring_ablation(bench().offset)",
    );
    let errors = read_spec(&spec).expect_err("a spec refuses it");
    let messages: Vec<&str> = errors.iter().map(|error| error.message.as_str()).collect();
    assert_eq!(messages, [crate::names::ABLATED_IN_A_SPEC]);
}

/// A spec's test whose `expect` reads `value`, and a bench's element whose
/// value is `value`, each in its file: a look's word, refused in both.
#[test]
fn a_looks_words_are_refused_in_a_spec_and_a_bench() {
    let words = [
        ("v(net(\"out\"))", "no function is named v"),
        ("i(source(\"VDD\"))", "no function is named i"),
        ("phase(r().max_area)", "no function is named phase"),
        ("real(r().max_area)", "no function is named real"),
        ("imag(r().max_area)", "no function is named imag"),
    ];
    for (word, refusal) in words {
        let spec = replaced(
            SPEC,
            "at_most(layout().area, r().max_area, label = \"area\")",
            &format!("at_most({word}, r().max_area, label = \"area\")"),
        );
        let errors = read_spec(&spec).expect_err("the spec refuses it");
        assert!(
            errors.iter().any(|e| e.message.starts_with(refusal)),
            "{word} in a spec: {errors:?}"
        );
        let bench = replaced(BENCH, "capacitor(r().load,", &format!("capacitor({word},"));
        let errors = read_bench(&bench).expect_err("the bench refuses it");
        assert!(
            errors.iter().any(|e| e.message.starts_with(refusal)),
            "{word} in a bench: {errors:?}"
        );
    }
    // The look's root, its query and `altered(...)`: words that neither file
    // has, each where it would stand.
    let errors = read_spec("look(queries = {\"q\": query(test = \"response\")})\n")
        .expect_err("a spec refuses look(...)");
    assert!(
        errors[0]
            .message
            .starts_with("a spec file binds its formulas"),
        "{errors:?}"
    );
    let errors = read_bench("look(queries = {\"q\": query(test = \"response\")})\n")
        .expect_err("a bench refuses look(...)");
    assert!(
        errors[0]
            .message
            .starts_with("a bench file binds its formulas"),
        "{errors:?}"
    );
    let spec = replaced(
        SPEC,
        "\"area\": test(expect = [at_most(layout().area, r().max_area, label = \"area\")]),",
        "\"area\": query(test = \"response\"),",
    );
    let errors = read_spec(&spec).expect_err("a spec refuses query(...)");
    assert!(
        errors[0].message.starts_with("test area is test(...)"),
        "{errors:?}"
    );
    let spec = replaced(
        SPEC,
        "step := bench().settling,",
        "step := altered(bench().settling, samples = [q(\"1 ns\")]),",
    );
    let errors = read_spec(&spec).expect_err("a spec refuses altered(...)");
    assert!(
        errors[0]
            .message
            .starts_with("measure step is monte_carlo(...) or gradients(...)"),
        "{errors:?}"
    );
    // A query's keywords, each refused by a spec's test as a keyword that it
    // lacks.
    for keyword in [
        "test = \"x\"",
        "activity = \"x\"",
        "simulate = [bench().offset]",
        "where = corners(\"ss\")",
        "measure = \"x\"",
        "columns = []",
        "window = (q(\"1 ns\"), q(\"2 ns\"))",
        "keep_bias_point = True",
        "seeds = [1]",
        "named = [\"x\"]",
    ] {
        let spec = replaced(
            SPEC,
            "\"area\": test(expect",
            &format!("\"area\": test({keyword}, expect"),
        );
        let errors = read_spec(&spec).expect_err("a spec's test refuses a query's keyword");
        let name = keyword.split(' ').next().expect("a keyword");
        assert!(
            errors[0]
                .message
                .starts_with(&format!("test has no keyword {name}")),
            "{keyword}: {errors:?}"
        );
    }
    // A bench's instance takes no `altered(...)` for its fixture, and its
    // fixture is no look's `bench()`.
    let bench = replaced(
        BENCH,
        "\"offset\": amplifier_offset(buffer,",
        "\"offset\": amplifier_offset(altered(buffer),",
    );
    assert!(read_bench(&bench).is_err(), "a bench refuses altered(...)");
}

// ---------------------------------------------------------------------------
// Checking.
// ---------------------------------------------------------------------------

#[test]
fn a_query_reads_names_that_the_spec_and_the_bench_have() {
    refused_listing(
        &one("query(test = \"nothing\")", SPEC_ONLY),
        &[(
            "look:3:27: the spec has no test nothing: its tests are ",
            &["response", "centred", "area"],
        )],
    );
    refused_listing(
        &one("query(test = \"response\", measure = \"step\")", SPEC_ONLY),
        &[(
            "look:3:49: test response has no measure step: its measures are ",
            &["response", "levels"],
        )],
    );
    assert_eq!(
        one("query(test = \"area\")", SPEC_ONLY),
        ["look:3:27: test area measures nothing, so it has no call that a query reads"]
    );
    assert_eq!(
        one(
            "query(activity = \"idle\")",
            Sources {
                electromigration: true,
                ..Sources::default()
            }
        ),
        ["look:3:31: the spec has no activity idle: its activities are swinging"]
    );
    refused_listing(
        &one("query(simulate = [bench().missing])", PLANS),
        &[(
            "look:3:40: the bench has no measurement missing: its measurements are ",
            &["levels", "swing", "centred"],
        )],
    );
    assert_eq!(
        one(
            "query(test = \"response\", where = corners(\"xx\"))",
            SPEC_ONLY
        ),
        ["look:3:55: \"xx\" is no corner: they are tt, ff, ss, fs and sf"]
    );
}

#[test]
fn a_column_reads_a_term_of_each_fixture_that_its_query_reads() {
    // Its ground, a net of it, is 0 V by definition, and no simulation
    // binds it, so no table could export it (as v(net("b")) of the scheduled
    // resistor's fixture, ledare/tests/scheduling_test).
    assert_eq!(
        one(
            "query(test = \"response\", columns = [v(net(\"vss\"))])",
            SPEC_ONLY
        ),
        [
            "look:3:50: v(net(\"vss\")) reads fixture buffer's ground, which is 0 V by definition, and which no simulation saves: read another net"
        ]
    );
    refused_listing(
        &one(
            "query(test = \"response\", columns = [v(net(\"mid\"))])",
            SPEC_ONLY,
        ),
        &[(
            "look:3:50: fixture buffer has no net mid, where v(net(\"mid\")) reads a net's voltage: its nets are ",
            &["inp", "out"],
        )],
    );
    refused_listing(
        &one(
            "query(test = \"response\", columns = [v(net(\"VDD\"))])",
            SPEC_ONLY,
        ),
        &[(
            "look:3:50: VDD is a voltage source of fixture buffer, where v(net(\"VDD\")) reads a net's voltage: its nets are ",
            &["vdd"],
        )],
    );
    refused_listing(
        &one(
            "query(test = \"response\", columns = [i(source(\"CL\"))])",
            SPEC_ONLY,
        ),
        &[(
            "look:3:50: CL is a capacitor of fixture buffer, where i(source(\"CL\")) reads a voltage source's current: its voltage sources are ",
            &["VDD", "VIN"],
        )],
    );
    assert_eq!(
        one(
            "query(test = \"response\", columns = [v(net(\"X1/mid\"))])",
            SPEC_ONLY
        ),
        [
            "look:3:50: v(net(\"X1/mid\")) reads inside X1, which isn't fixture buffer's block under test: its block under test is DUT"
        ]
    );
    assert_eq!(
        one(
            "query(test = \"response\", columns = [v(net(\"DUT//mid\"))])",
            SPEC_ONLY
        ),
        ["look:3:52: `net(\"DUT//mid\")` names no net: '' is no instance's name"]
    );
    assert_eq!(
        one(
            "query(test = \"response\", columns = [i(term(\"DUT/M1.d\"))])",
            SPEC_ONLY
        ),
        [
            "look:3:50: i(term(\"DUT/M1.d\")) reads the current into a device's terminal, which no test's pool meters: query the test's measure with simulate, whose pool meters it, or read it of an activity's query on a laid-out block, whose testbench meters each terminal"
        ]
    );
    // A pool of the look's own meters a device's terminal in its analyses
    // (proposals/done/looks.md, step 15), and not in its capture.
    assert_eq!(
        one(
            "query(simulate = [bench().levels], columns = [i(term(\"DUT/M1.d\"))])",
            PLANS
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        one(
            "query(simulate = [bench().levels], columns = [i(term(\"DUT/M1.d\"))], keep_bias_point = True)",
            PLANS
        ),
        [
            "look:3:60: i(term(\"DUT/M1.d\")) reads the current into a device's terminal, which a query of the bias point plans no meter for: a meter can carry an internal node of the block up to the testbench, out of the block's nets by which the bias point's terms are found; read it of the query's analyses, without keep_bias_point"
        ]
    );
    // The voltage at a device's terminal or an instance's port, which a
    // capture of a test's or the look's own bias point doesn't hold, and an
    // activity's holds, as its stored entry publishes the net that it is on
    // (proposals/done/names_and_terminals.md, "In a look").
    let bias_pin = "reads the voltage at a device's terminal or an instance's port, which a query of the bias point doesn't hold: its capture holds the block's nets, each at its named node, and no unit's or port's; read the net that it is on by its name, or read it of the query's analyses, without keep_bias_point";
    assert_eq!(
        one(
            "query(simulate = [bench().levels], columns = [v(term(\"DUT/M1.g\"))], keep_bias_point = True)",
            PLANS
        ),
        [format!("look:3:60: v(term(\"DUT/M1.g\")) {bias_pin}")]
    );
    assert_eq!(
        one(
            "query(test = \"response\", columns = [v(port(\"DUT/X1.out\"))], keep_bias_point = True)",
            SPEC_ONLY
        ),
        [format!("look:3:50: v(port(\"DUT/X1.out\")) {bias_pin}")]
    );
    // An extracted net is a net, which the capture holds.
    assert_eq!(
        one(
            "query(test = \"response\", columns = [v(extracted_net(\"DUT/XX1.mid\"))], keep_bias_point = True)",
            SPEC_ONLY
        ),
        Vec::<String>::new()
    );
    for (query, sources) in [
        (
            "query(simulate = [bench().levels], columns = [v(term(\"DUT/M1.g\"))])",
            PLANS,
        ),
        (
            "query(test = \"response\", columns = [v(term(\"DUT/M1.g\"))])",
            SPEC_ONLY,
        ),
        (
            "query(activity = \"swinging\", columns = [v(term(\"DUT/M1.g\"))], keep_bias_point = True)",
            Sources {
                electromigration: true,
                ..Sources::default()
            },
        ),
    ] {
        assert_eq!(one(query, sources), Vec::<String>::new(), "{query}");
    }
    // Of a test's measure kept by `measure`, its fixture's alone: `out` is a
    // net of both the buffer and the swing's fixture, `biased`.
    assert_eq!(
        one(
            "query(simulate = [bench().levels, bench().swing], columns = [v(net(\"out\")), i(source(\"VIN\"))])",
            PLANS
        ),
        Vec::<String>::new()
    );
    refused_listing(
        &one(
            "query(simulate = [bench().levels, bench().swing], columns = [i(source(\"RL\"))])",
            PLANS,
        ),
        &[
            (
                "look:3:75: RL is a resistor of fixture biased, where i(source(\"RL\")) reads a voltage source's current: its voltage sources are ",
                &["VIN"],
            ),
            (
                "look:3:75: fixture buffer has no element RL, where i(source(\"RL\")) reads a voltage source's current: its voltage sources are ",
                &["VIN"],
            ),
        ],
    );
}

#[test]
fn a_window_is_of_a_plots_axis() {
    assert_eq!(
        one(
            "query(test = \"response\", window = (q(\"1 V\"), q(\"2 V\")))",
            SPEC_ONLY
        ),
        [
            "look:3:49: a window is of a plot's axis, in s of a transient's time or in Hz of an AC analysis's frequency, and this is in V",
            "look:3:59: a window is of a plot's axis, in s of a transient's time or in Hz of an AC analysis's frequency, and this is in V",
        ]
    );
    assert_eq!(
        one(
            "query(test = \"response\", window = (q(\"1 ns\"), q(\"2 Hz\")))",
            SPEC_ONLY
        ),
        ["look:3:48: a window's start and stop are of one axis, and this is from ns to Hz"]
    );
    assert_eq!(
        one(
            "query(test = \"response\", window = (q(\"1 Hz\"), q(\"1 MHz\")))",
            SPEC_ONLY
        ),
        Vec::<String>::new()
    );
    // An activity's one plot is its transient's.
    assert_eq!(
        one(
            "query(activity = \"swinging\", window = (q(\"1 Hz\"), q(\"1 MHz\")))",
            ACTIVITIES
        ),
        [
            "look:3:53: query q reads an activity, whose plot is its transient's, and a window of a transient is of its time, in s, where this is in Hz",
            "look:3:64: query q reads an activity, whose plot is its transient's, and a window of a transient is of its time, in s, where this is in MHz",
        ]
    );
    assert_eq!(
        one(
            "query(activity = \"swinging\", window = (q(\"1 ns\"), q(\"2 ns\")))",
            ACTIVITIES
        ),
        Vec::<String>::new()
    );
}

#[test]
fn an_activitys_where_chooses_by_the_axes_of_its_blocks_use() {
    // Its calls are at the use's conditions, which state the condition's own
    // axes alone.
    assert_eq!(
        one(
            "query(activity = \"swinging\", where = corners(\"ff\") * sweep(\"common_mode\", q(\"0.4 V\")))",
            ACTIVITIES
        ),
        [
            "look:3:51: query q's where chooses by common_mode, which an activity's conditions don't state: they are its block's use's, of corner, passive_corner, temperature and supply"
        ]
    );
    assert_eq!(
        one(
            "query(activity = \"swinging\", where = corners(\"ff\") * temperatures(125) + passive_corners(\"ll\") * supplies(1.1))",
            ACTIVITIES
        ),
        Vec::<String>::new()
    );
}

#[test]
fn the_target_states_each_source_that_a_query_reads_and_no_other() {
    assert_eq!(
        one("query(test = \"response\")", Sources::default()),
        [
            "look:3:9: query q reads test response, whose calls the spec's pool holds, which the target doesn't read: add \"spec\" to its reads"
        ]
    );
    assert_eq!(
        one("query(activity = \"swinging\")", Sources::default()),
        [
            "look:3:9: query q reads activity swinging, which the electromigration pool simulates, which the target doesn't read: add \"electromigration\" to its reads"
        ]
    );
    assert_eq!(
        one("query(simulate = [bench().levels])", Sources::default()),
        [
            "look:3:9: query q simulates in a pool of the look's own, which the target doesn't plan: set plans = True"
        ]
    );
    assert_eq!(
        one("query(test = \"response\")", ALL),
        [
            "look: the target plans a pool of the look's own, and no query simulates: unset plans, as it would build a pool for nothing",
            "look: the target reads \"electromigration\", the electromigration pool, and no query reads an activity: remove it from reads, as it would build a pool for nothing",
        ]
    );
    assert_eq!(
        one(
            "query(activity = \"swinging\")",
            Sources {
                electromigration: true,
                postlayout: true,
                ..Sources::default()
            }
        ),
        [
            "look: postlayout reads a test's calls of the spec's pool after layout and gives a pool of the look's own the extracted netlist, and no query reads a test or simulates: unset postlayout, which an activity's query doesn't read"
        ]
    );
    assert_eq!(
        one(
            "query(test = \"response\")",
            Sources {
                spec: true,
                postlayout: true,
                ..Sources::default()
            }
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_query_that_simulates_types_what_its_measures_reach_of_the_bench() {
    // `centred` reads `middle`, which reads `common_mode`, which the
    // query's conditions sweep or don't.
    assert_eq!(
        one("query(simulate = [bench().centred])", PLANS),
        [
            "look:3:40: query q measures bench().centred, which reads middle, which reads condition()[\"common_mode\"], at the bench's 68:62, and its conditions don't sweep common_mode: sweep it in them, as sweep(\"common_mode\", ...), or measure an instance that reads none"
        ]
    );
    assert_eq!(
        one(
            "query(simulate = [bench().centred], conditions = sweep(\"common_mode\", q(\"0.5 V\")))",
            PLANS
        ),
        Vec::<String>::new()
    );
    // What the measures don't reach isn't typed: `levels` reads no
    // `common_mode`, which the query doesn't sweep.
    assert_eq!(
        one("query(simulate = [bench().levels])", PLANS),
        Vec::<String>::new()
    );
    // What `altered(...)` replaces isn't the bench's: `centred` at a level
    // of its own reads no `common_mode`.
    assert_eq!(
        one(
            "query(simulate = [fixed := altered(bench().centred, testbench(level = q(\"0.5 V\")))])",
            PLANS
        ),
        Vec::<String>::new()
    );
    // What the look writes is typed as the bench's is, in the look.
    // What the look writes reads the look's formulas, and none of the
    // bench's, as a look writes a value where the bench names one; what the
    // bench's instance keeps reads the bench's.
    assert_eq!(
        checked(
            &format!(
                "span = q(\"0.02 V\")\n\n{}",
                of_one("query(simulate = [low := altered(bench().swing, span = span)])")
            ),
            PLANS
        )
        .0,
        Vec::<String>::new()
    );
    assert_eq!(
        one(
            "query(simulate = [low := altered(bench().centred, testbench(level = middle))])",
            PLANS
        ),
        [
            "look:3:82: nothing is named middle here: an expression reads the fields of p(), r(), condition() and schematic(), as p().bias_current"
        ]
    );
    assert_eq!(
        one(
            "query(simulate = [low := altered(bench().swing, span = q(\"1 s\"))])",
            PLANS
        ),
        ["look:3:69: span is of dimension V, and this is in s"]
    );
    // A parameter that the instance's type lacks is refused in the look,
    // where the look writes it, and not in the bench, which writes the
    // instance.
    refused_listing(
        &one(
            "query(simulate = [low := altered(bench().swing, spanz = q(\"1 V\"))])",
            PLANS,
        ),
        &[(
            "look:3:62: amplifier_swing has no parameter spanz: its parameters are ",
            &["span"],
        )],
    );
    refused_listing(
        &one(
            "query(simulate = [low := altered(bench().swing, testbench(depth = q(\"1 V\")))])",
            PLANS,
        ),
        &[(
            "look:3:72: fixture biased has no parameter depth: it takes ",
            &["level"],
        )],
    );
    refused_listing(
        &one(
            "query(simulate = [own := operating_point(bench().buffer, voltages = [net(\"nowhere\")])])",
            PLANS,
        ),
        &[(
            "look:3:83: buffer has no net nowhere, where voltages binds a net of the fixture: its nets are ",
            &["inp", "out"],
        )],
    );
    // The bench's types, by which a measure is typed, of which the look's
    // measures name two.
    refused_listing(
        &one(
            "query(simulate = [own := missing_type(bench().buffer)])",
            PLANS,
        ),
        &[(
            "look:3:39: no measurement type is named missing_type: the bench's types are ",
            &["amplifier_swing", "operating_point"],
        )],
    );
}

#[test]
fn a_test_querys_columns_read_the_axes_that_its_test_sweeps() {
    // The test centred sweeps common_mode: its query reads the axis without
    // a where that sweeps it again (proposals/done/looks.md, step 13).
    let (found, _) = checked(
        &of_one(
            "query(test = \"centred\", columns = [shifted := v(net(\"out\")) - condition()[\"common_mode\"]])",
        ),
        SPEC_ONLY,
    );
    assert_eq!(found, Vec::<String>::new());
    // The test response sweeps none, and no test that the look reads does.
    let (found, _) = checked(
        &of_one(
            "query(test = \"response\", columns = [shifted := v(net(\"out\")) - condition()[\"common_mode\"]])",
        ),
        SPEC_ONLY,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("common_mode"), "{found:?}");
}

#[test]
fn a_label_names_no_plots_axis() {
    for axis in ["time", "frequency", "sweep"] {
        let (found, _) = checked(
            &of_one(&format!(
                "query(test = \"response\", columns = [{axis} := v(net(\"out\"))])"
            )),
            SPEC_ONLY,
        );
        assert_eq!(
            found,
            [format!(
                "look:3:50: {axis} names a plot's axis, which its table holds beside its columns, as time, frequency and sweep: label it otherwise"
            )]
        );
    }
}

#[test]
fn a_column_formula_reads_no_formula_bound_below_it() {
    let (found, _) = checked(
        "normalized = v(net(\"out\")) / supply\nsupply = condition().vdd\n\nlook(queries = {\"q\": query(test = \"response\", columns = [n := normalized])})\n",
        SPEC_ONLY,
    );
    assert_eq!(
        found,
        [
            "look:1:30: supply is bound below normalized: a formula reads the formulas bound above it"
        ]
    );
}

#[test]
fn an_activitys_column_reads_no_axis_of_the_blocks_own() {
    // Its calls are at the block's use's conditions; a computed column of
    // its terms and the condition's own fields checks.
    let mut sources = SPEC_ONLY;
    sources.spec = false;
    sources.electromigration = true;
    let (found, _) = checked(
        &of_one(
            "query(activity = \"swinging\", columns = [scaled := v(net(\"out\")) / condition().vdd])",
        ),
        sources,
    );
    assert_eq!(found, Vec::<String>::new());
    let (found, _) = checked(
        &of_one(
            "query(activity = \"swinging\", columns = [shifted := v(net(\"out\")) - condition()[\"common_mode\"]])",
        ),
        sources,
    );
    // Refused as an activity's, though no test that the look reads sweeps
    // it, as no sweep would answer it.
    let refused = "query q reads an activity, whose conditions are its block's use's, of corner, passive_corner, temperature and supply, and its column reads common_mode, itself or through a formula, which they don't state";
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(refused), "{found:?}");
    let (found, _) = checked(
        &of_one(
            "query(activity = \"swinging\", columns = [v(net(\"out\"))], window = (q(\"5 ns\"), q(\"5 ns\") * condition()[\"common_mode\"] / q(\"0.5 V\")))",
        ),
        sources,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].ends_with(&refused.replace("its column", "its window")),
        "{found:?}"
    );
}

#[test]
fn a_looks_expressions_read_none_of_a_specs_own_words() {
    // process(), pdk() and layout() are of the block that a spec's check
    // reads, which a look's tables read none of: refused in a column,
    // through a formula and in a window, of every kind of query
    // (proposals/done/looks.md, step 13).
    let refused = |root: &str| {
        format!(
            "a spec's expectations and formulas alone read {root}, of the block that its check reads, and a look's formulas, columns and windows read what was simulated: of the block's parameters, its requirements, the condition and its schematic"
        )
    };
    let activity = Sources {
        spec: false,
        electromigration: true,
        plans: false,
        postlayout: false,
        spliced: false,
    };
    for (source, all) in [
        ("test = \"response\"", SPEC_ONLY),
        ("activity = \"swinging\"", activity),
        ("simulate = [bench().levels]", PLANS),
    ] {
        let (found, _) = checked(
            &format!(
                "budget = q(\"1 mV\") / process().threshold_gradient\n\nlook(queries = {{\"q\": query({source}, columns = [far := v(net(\"out\")) * budget])}})\n"
            ),
            all,
        );
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|found| found.ends_with(&refused("process()"))),
            "{source}: {found:?}"
        );
        let (found, _) = checked(
            &of_one(&format!(
                "query({source}, columns = [far := v(net(\"out\")) / process().threshold_gradient])"
            )),
            all,
        );
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].ends_with(&refused("process()")), "{found:?}");
    }
    let (found, _) = checked(
        &of_one(
            "query(test = \"response\", columns = [v(net(\"out\"))], window = (q(\"0 s\"), q(\"1 ns\") * pdk().nominal_supply / q(\"1 V\")))",
        ),
        SPEC_ONLY,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(&refused("pdk()")), "{found:?}");
}

/// A look of the test centred, which sweeps common_mode, and of the
/// activity swinging, whose conditions state no axis of the block's own,
/// its formulas `formulas` and the activity's query's keywords `keywords`;
/// every diagnostic of checking it.
fn beside_centred(formulas: &str, keywords: &str) -> Vec<String> {
    let sources = Sources {
        spec: true,
        electromigration: true,
        plans: false,
        postlayout: false,
        spliced: false,
    };
    checked(
        &format!(
            "{formulas}look(\n    queries = {{\n        \"centred\": query(test = \"centred\", columns = [v(net(\"out\"))]),\n        \"swinging\": query(activity = \"swinging\", {keywords}),\n    }},\n)\n"
        ),
        sources,
    )
    .0
}

#[test]
fn an_activity_reads_no_axis_that_a_test_sweeps_through_any_formula() {
    // The test centred sweeps common_mode, so the look's check types a read
    // of it; an activity's calls have none of it, read itself, through a
    // formula of values or through a column's formula (proposals/done/looks.md,
    // steps 7 and 13).
    let refused = |what: &str| {
        format!(
            "query swinging reads an activity, whose conditions are its block's use's, of corner, passive_corner, temperature and supply, and its {what} reads common_mode, itself or through a formula, which they don't state"
        )
    };
    for (formulas, keywords) in [
        (
            "",
            "columns = [scaled := v(net(\"out\")) * condition()[\"common_mode\"]]",
        ),
        (
            "mode = condition()[\"common_mode\"]\n\n",
            "columns = [scaled := v(net(\"out\")) * mode]",
        ),
        (
            "scaled = v(net(\"out\")) * condition()[\"common_mode\"]\n\n",
            "columns = [again := scaled]",
        ),
        (
            "mode = condition()[\"common_mode\"]\nscaled = v(net(\"out\")) * mode\n\n",
            "columns = [first := scaled, second := first]",
        ),
    ] {
        let found = beside_centred(formulas, keywords);
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|found| found.ends_with(&refused("column"))),
            "{keywords}: {found:?}"
        );
    }
    for (formulas, keywords) in [
        (
            "",
            "columns = [v(net(\"out\"))], window = (q(\"5 ns\"), q(\"5 ns\") * condition()[\"common_mode\"] / q(\"0.5 V\"))",
        ),
        (
            "stop = q(\"5 ns\") * condition()[\"common_mode\"] / q(\"0.5 V\")\n\n",
            "columns = [v(net(\"out\"))], window = (q(\"5 ns\"), stop)",
        ),
    ] {
        let found = beside_centred(formulas, keywords);
        assert_eq!(found.len(), 1, "{keywords}: {found:?}");
        assert!(found[0].ends_with(&refused("window")), "{found:?}");
    }
    // Of the condition's own fields, a column and a window check.
    assert_eq!(
        beside_centred(
            "",
            "columns = [scaled := v(net(\"out\")) / condition().vdd], window = (q(\"5 ns\"), q(\"10 ns\"))",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn sources_for_is_checked_on_inline_and_altered_look_instances() {
    let bench_text = bench();
    let spec_text = spec();
    let bench_model = read_bench(&bench_text).expect("the bench reads");
    let spec_model = read_spec(&spec_text).expect("the spec reads");
    // In `buffer`, `VDD.p -> vdd <- DUT.vdd` and `VIN.p -> inp <- DUT.inp`.
    let grouped_schema = schema().with_port_groups(vec![(
        "driven".to_string(),
        vec!["vdd".to_string(), "inp".to_string()],
    )]);
    let check_look_text = |look_text: &str| -> Vec<String> {
        let look_model = read_look(look_text).expect("the look reads");
        crate::print_tests::round_trips_look(&look_model);
        let found = check_look(
            &look_model,
            &bench_model,
            &spec_model,
            &grouped_schema,
            PLANS,
        );
        rendered(&found.diagnostics, look_text, &bench_text, &spec_text)
    };

    // Valid inline instance and valid altered(...) replacement.
    let valid = r#"look(
    queries = {
        "q": query(
            simulate = [
                own := operating_point(
                    bench().buffer,
                    voltages = [net("out")],
                    currents = sources_for(dut_port_group("driven"), [source("VDD"), source("VIN")], terminal = "p"),
                ),
                alt := altered(
                    bench().levels,
                    currents = sources_for(dut_port_group("driven"), [source("VDD"), source("VIN")], terminal = "p"),
                ),
            ],
        ),
    },
)
"#;
    assert_eq!(check_look_text(valid), Vec::<String>::new());

    // Swapped sources in inline instance and altered(...) are both refused in `look:`.
    let swapped = r#"look(
    queries = {
        "q": query(
            simulate = [
                own := operating_point(
                    bench().buffer,
                    voltages = [net("out")],
                    currents = sources_for(dut_port_group("driven"), [source("VIN"), source("VDD")], terminal = "p"),
                ),
                alt := altered(
                    bench().levels,
                    currents = sources_for(dut_port_group("driven"), [source("VIN"), source("VDD")], terminal = "p"),
                ),
            ],
        ),
    },
)
"#;
    let errors = check_look_text(swapped);
    assert_eq!(errors.len(), 4, "{errors:#?}");
    assert!(
        errors.iter().all(|e| e.starts_with("look:")),
        "diagnostics should point at look file: {errors:#?}"
    );
    assert!(
        errors[0].contains(
            "currents: port group \"driven\" member vdd expects a source on DUT.vdd (net vdd), but VIN.p is on net inp"
        ),
        "{errors:#?}"
    );
}
