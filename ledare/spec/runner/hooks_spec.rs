// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a spec of data's hooks (`name_hooks_spec` of
//! ledare/spec/runner/runner.bzl): the `DataSpec` that every program that
//! imports a spec of data's class reads, of what its class reads alone, so
//! that an edit of what it doesn't read reruns none of them
//! (decisions/specs.md, "A spec of data reaches only the actions that read
//! it, ...").
//!
//!     hooks_spec --data=<DataSpec> --out=<DataSpec>
//!
//! reads a spec of data's file, `name_data_spec`'s, and refuses, each at its
//! place in its source file, a bench or a spec that doesn't read, and a hook
//! that names no fixture of the bench or binds other parameters than its
//! fixture's: what a hook reads that the source can get wrong without the
//! block. The rest of the checker's checks need the block's ports, which
//! only its circuit has, and its circuit is built of the block's target,
//! which names this file, so they can't come first here; the runner's
//! planning checks the whole source, at its places, in every spec check. It
//! writes the file with its bench and its spec each the canonical text of
//! what the spec's hooks read, with no file comments or types, marked as hooks
//! (`DataSpec.hooks`):
//!
//! - of the spec, its DC states and activities, without their docs, its
//!   reasons, `no_dc_state`, `no_activity` and `no_steering`, and the
//!   formulas that they read, but none of its tests;
//! - of the bench, the fixtures that the hooks use, without their docs or
//!   their elements', and the formulas that those read, but none of its
//!   measurements;
//! - no type's description, which no fixture reads;
//! - its files' paths, its descriptors and its messages' names unchanged,
//!   so that the class is the same, by the same name, and a sign-off pool's
//!   identity too (`PoolIdentity.spec`, signoff/measure/layout_pool.rs).
//!
//! The class reads nothing else of the file (ledare/spec/data_spec.py,
//! `made`): its hooks' testbenches are built of the hooks' fixtures alone
//! (ledare/spec/runner/hooks.rs), no doc reaches them or the class, and its
//! tests are the runner's. What it writes reads back, or it fails, as its
//! own fault, naming the derived text. An error that only the block can
//! show, as a steered input that isn't its port, or a hook's condition, as
//! a value that isn't positive there, the class names as of the derived
//! text, with the source file's path (`DataSpec.hooks`), as its places are
//! the derived text's.

use std::collections::BTreeSet;
use std::process::ExitCode;

use buffa::Message;
use data_spec_rust_proto::ledare::spec::DataSpec;
use spec_format::model::{Bench, Expression, FixtureUse, Formula, Spec, axis, formula};
use spec_format::{
    At, Diagnostic, File, print_bench, print_spec, read_bench, read_spec, strip_fixture_geometry,
    tree,
};

const USAGE: &str = "usage: hooks_spec --data=<DataSpec> --out=<DataSpec>";

/// The bare names that `expressions` read, each the root of its path, as
/// the checker counts a formula read (spec_format's `read_in`).
fn read_in<'e>(expressions: impl IntoIterator<Item = &'e Expression>) -> BTreeSet<String> {
    let mut read = BTreeSet::new();
    for expression in expressions {
        if let Ok(converted) = tree(expression, true) {
            read.extend(
                converted
                    .names()
                    .into_iter()
                    .map(|(path, _)| path[0].clone()),
            );
        }
    }
    read
}

/// The expressions of `used`'s bindings.
fn bindings(used: Option<&FixtureUse>) -> Vec<&Expression> {
    used.map(|used| {
        used.parameters
            .iter()
            .filter_map(|binding| binding.value.as_option())
            .collect()
    })
    .unwrap_or_default()
}

/// `formulas` but those that nothing reads, of the names that `read`, what
/// the rest of their file reads, gives, and those that the formulas kept
/// read, in their order.
fn kept_formulas(formulas: &[Formula], mut read: BTreeSet<String>) -> Vec<Formula> {
    loop {
        let more = read_in(
            formulas
                .iter()
                .filter(|bound| read.contains(&bound.name))
                .filter_map(|bound| match &bound.value {
                    Some(formula::Value::Expression(value)) => Some(&**value),
                    _ => None,
                }),
        );
        let products = formulas
            .iter()
            .filter(|bound| read.contains(&bound.name))
            .filter_map(|bound| match &bound.value {
                Some(formula::Value::Conditions(product)) => Some(product.axes.as_slice()),
                _ => None,
            })
            .flatten()
            .filter_map(|found| match &found.kind {
                Some(axis::Kind::Formula(name)) => Some(name.name.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let before = read.len();
        read.extend(more);
        read.extend(products);
        if read.len() == before {
            break;
        }
    }
    formulas
        .iter()
        .filter(|bound| read.contains(&bound.name))
        .cloned()
        .collect()
}

/// What `spec`'s hooks read of it and of `bench`: the spec's hooks and
/// reasons, and the bench's fixtures that they use, without file comments or
/// docs and with geometry fixtures stripped of coordinates, orientations and
/// wires into canonical pin-label form, each with the formulas that it reads.
fn hooks(bench: &Bench, spec: &Spec) -> Result<(Bench, Spec), Vec<Diagnostic>> {
    let mut hooked = spec.clone();
    hooked.file_comment.clear();
    hooked.tests.clear();
    for state in &mut hooked.dc_states {
        state.doc.clear();
    }
    for activity in &mut hooked.activities {
        activity.doc.clear();
    }
    let mut read = BTreeSet::new();
    let mut used = BTreeSet::new();
    for state in &hooked.dc_states {
        read.extend(read_in(bindings(state.fixture.as_option())));
        used.extend(
            state
                .fixture
                .as_option()
                .map(|found| found.fixture.name.clone()),
        );
    }
    for activity in &hooked.activities {
        read.extend(read_in(bindings(activity.fixture.as_option())));
        read.extend(read_in(
            [
                &activity.stop,
                &activity.step,
                &activity.max_step,
                &activity.period,
            ]
            .into_iter()
            .filter_map(|expression| expression.as_option()),
        ));
        used.extend(
            activity
                .fixture
                .as_option()
                .map(|found| found.fixture.name.clone()),
        );
    }
    hooked.formulas = kept_formulas(&spec.formulas, read);

    let mut fixtures = bench.clone();
    fixtures.file_comment.clear();
    fixtures.measurements.clear();
    fixtures
        .fixtures
        .retain(|fixture| used.contains(&fixture.name));
    let mut read = BTreeSet::new();
    let mut diagnostics = Vec::new();
    for fixture in &mut fixtures.fixtures {
        fixture.doc.clear();
        for drawn in &mut fixture.elements {
            drawn.doc.clear();
            // Each of its values, by its kind, a switch's four too.
            let values: Vec<&Expression> = drawn
                .kind
                .as_ref()
                .map(spec_format::element_values)
                .unwrap_or_default();
            read.extend(read_in(values));
        }
        if let Err(errors) = strip_fixture_geometry(fixture) {
            diagnostics.extend(errors);
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    fixtures.formulas = kept_formulas(&bench.formulas, read);
    Ok((fixtures, hooked))
}

/// A bench's and a spec's texts, each with the path that an error names.
struct Texts<'t> {
    bench: (&'t str, &'t str),
    spec: (&'t str, &'t str),
}

impl Texts<'_> {
    /// Each of `diagnostics` at its place in its file.
    fn rendered(&self, diagnostics: &[Diagnostic]) -> Vec<String> {
        diagnostics
            .iter()
            .map(|diagnostic| {
                let (path, text) = match diagnostic.file {
                    File::Bench => self.bench,
                    // A spec's hooks read no look.
                    File::Spec | File::Look => self.spec,
                };
                diagnostic.render(path, text)
            })
            .collect()
    }

    /// The bench and the spec read, or every reason that they don't, at its
    /// place.
    fn read(&self) -> Result<(Bench, Spec), Vec<String>> {
        match (read_bench(self.bench.1), read_spec(self.spec.1)) {
            (Ok(bench), Ok(spec)) => Ok((bench, spec)),
            (bench, spec) => Err([bench.err(), spec.err()]
                .into_iter()
                .flatten()
                .flat_map(|diagnostics| self.rendered(&diagnostics))
                .collect()),
        }
    }
}

/// Of `spec`'s hooks, each that names no fixture of `bench`, or binds other
/// parameters than its fixture's, at its place in the spec, as the checker
/// refuses it.
fn unbound(bench: &Bench, spec: &Spec) -> Vec<Diagnostic> {
    let fixtures: Vec<&str> = bench
        .fixtures
        .iter()
        .map(|found| found.name.as_str())
        .collect();
    let used = spec
        .dc_states
        .iter()
        .map(|state| (&state.name, state.fixture.as_option()))
        .chain(
            spec.activities
                .iter()
                .map(|activity| (&activity.name, activity.fixture.as_option())),
        );
    let mut found = Vec::new();
    for (hook, used) in used {
        let Some(used) = used else { continue };
        let reference = used.fixture.as_option();
        let name = reference.map_or("", |reference| reference.name.as_str());
        let at = reference.and_then(|reference| reference.place.as_option().and_then(At::of));
        let Some(fixture) = bench.fixtures.iter().find(|fixture| fixture.name == name) else {
            found.push(Diagnostic {
                file: File::Spec,
                at,
                message: format!(
                    "{hook} uses bench().{name}, but the bench has no fixture {name}: its fixtures are {}",
                    fixtures.join(", ")
                ),
            });
            continue;
        };
        let declared: BTreeSet<&str> = fixture
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        let bound: BTreeSet<&str> = used
            .parameters
            .iter()
            .map(|binding| binding.name.as_str())
            .collect();
        if declared != bound {
            found.push(Diagnostic {
                file: File::Spec,
                at,
                message: format!(
                    "{hook} uses {name} with {}, but its parameters are {}: bind each of them once",
                    listed(&bound),
                    listed(&declared)
                ),
            });
        }
    }
    found
}

/// `names`, or "none".
fn listed(names: &BTreeSet<&str>) -> String {
    if names.is_empty() {
        "none".to_string()
    } else {
        names.iter().copied().collect::<Vec<_>>().join(", ")
    }
}

/// The text of what `found`'s hooks read, its bench's and its spec's, of a
/// bench and a spec that read and whose hooks name their fixtures, each read
/// back; or every reason that they don't, at its place in its source, or
/// for what it wrote, in the derived text.
fn hooked(found: &DataSpec) -> Result<(String, String), Vec<String>> {
    let source = Texts {
        bench: (&found.bench_path, &found.bench),
        spec: (&found.spec_path, &found.spec),
    };
    let (bench, spec) = source.read()?;
    let unbound = unbound(&bench, &spec);
    if !unbound.is_empty() {
        return Err(source.rendered(&unbound));
    }
    let (bench, spec) = hooks(&bench, &spec).map_err(|errors| source.rendered(&errors))?;
    let (bench, spec) = (print_bench(&bench), print_spec(&spec));
    // What it wrote reads back, as the class reads it; else its fault, in
    // the derived text.
    let bench_path = format!("{} (its hooks' derived text)", found.bench_path);
    let spec_path = format!("{} (its hooks' derived text)", found.spec_path);
    let derived = Texts {
        bench: (&bench_path, &bench),
        spec: (&spec_path, &spec),
    };
    derived.read().map_err(|mut why| {
        why.insert(
            0,
            format!(
                "{}: its hooks' derived text doesn't read back, a fault of hooks_spec's:\n",
                found.spec_path
            ),
        );
        why
    })?;
    Ok((bench, spec))
}

fn main() -> ExitCode {
    let mut data = None;
    let mut out = None;
    for arg in std::env::args().skip(1) {
        if let Some(path) = arg.strip_prefix("--data=") {
            data = Some(path.to_string());
        } else if let Some(path) = arg.strip_prefix("--out=") {
            out = Some(path.to_string());
        } else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    let (Some(data), Some(out)) = (data, out) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let read = std::fs::read(&data)
        .map_err(|error| format!("{data}: {error}"))
        .and_then(|bytes| {
            build_decode::decode::<DataSpec>(&bytes)
                .map_err(|error| format!("{data}: no DataSpec: {error}"))
        });
    let mut found = match read {
        Ok(found) => found,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let (bench, spec) = match hooked(&found) {
        Ok(texts) => texts,
        Err(errors) => {
            for error in errors {
                eprint!("{error}");
                if !error.ends_with('\n') {
                    eprintln!();
                }
            }
            return ExitCode::FAILURE;
        }
    };
    found.bench = bench;
    found.spec = spec;
    found.types.clear();
    found.hooks = true;
    if let Err(error) = std::fs::write(&out, found.encode_to_vec()) {
        eprintln!("{out}: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bench of two fixtures, one that a hook uses, which reads a
    /// formula, and one that only a measurement uses, which reads another.
    const BENCH: &str = r#"half = condition().vdd / 2
quarter = condition().vdd / 4

midway = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4), doc = "The supply."),
        "VA": vsource(half, at = (6, 14)),
    },
    wires = [
        wire(net("a"), [term("VA.p"), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VA.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
    doc = "Its input at half the supply.",
)

low = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VA": vsource(quarter, at = (6, 14)),
    },
    wires = [
        wire(net("a"), [term("VA.p"), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VA.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
    doc = "Its input at a quarter of the supply.",
)

bench(
    measurements = {
        "supply": operating_point(midway, currents = [source("VDD")], doc = "The supply's current."),
        "low_supply": operating_point(low, currents = [source("VDD")]),
    },
)
"#;

    /// A spec of a DC state and an activity, each reading a formula of
    /// its own, a reason, and a test that reads a formula of its own.
    const SPEC: &str = r#"level = condition().vdd * 0.75
budget = q("1 A")
stop = q("20 ns")

spec(
    dc_states = {
        "midway": dc_state(bench().midway, typical = True, doc = "Its typical DC state."),
    },
    activities = {
        "rising": activity(
            bench().midway,
            stop = stop,
            step = q("10 ps"),
            period = q("10 ns"),
            steered = port("a"),
            doc = "An activity.",
        ),
    },
    no_steering = "a test's own reason",
    tests = {
        "supply": test(
            measures = [supply := bench().supply],
            expect = [at_most(supply.currents["VDD"], budget, label = "supply")],
            doc = "The supply current.",
        ),
    },
)
"#;

    fn texts(bench: &str, spec: &str) -> (String, String) {
        let (bench, spec) = hooks(
            &read_bench(bench).expect("the bench reads"),
            &read_spec(spec).expect("the spec reads"),
        )
        .expect("hooks strip cleanly");
        (print_bench(&bench), print_spec(&spec))
    }

    #[test]
    fn keeps_the_hooks_their_fixtures_and_what_they_read() {
        let (bench, spec) = texts(BENCH, SPEC);
        assert!(bench.contains("half = condition().vdd / 2"), "{bench}");
        assert!(bench.contains("midway = fixture("), "{bench}");
        assert!(!bench.contains("quarter"), "{bench}");
        assert!(!bench.contains("low = fixture("), "{bench}");
        assert!(!bench.contains("operating_point"), "{bench}");
        assert!(!bench.contains("doc ="), "{bench}");
        assert!(spec.contains("\"midway\": dc_state("), "{spec}");
        assert!(spec.contains("\"rising\": activity("), "{spec}");
        assert!(spec.contains("stop = q(\"20 ns\")"), "{spec}");
        assert!(spec.contains("a test's own reason"), "{spec}");
        assert!(!spec.contains("level"), "{spec}");
        assert!(!spec.contains("budget"), "{spec}");
        assert!(!spec.contains("\"supply\": test("), "{spec}");
        assert!(!spec.contains("doc ="), "{spec}");
    }

    #[test]
    fn its_texts_read_back_as_their_own_hooks() {
        let (bench, spec) = texts(BENCH, SPEC);
        assert_eq!(texts(&bench, &spec), (bench, spec));
    }

    #[test]
    fn an_edit_of_what_no_hook_reads_leaves_them() {
        let hooked = texts(BENCH, SPEC);
        for (bench, spec) in [
            (
                format!("# Reference test conditions\n{BENCH}"),
                format!("# Reference test conditions\n{SPEC}"),
            ),
            (
                BENCH.replace("The supply's current.", "Another."),
                SPEC.to_string(),
            ),
            (BENCH.replace("vdd / 4", "vdd / 5"), SPEC.to_string()),
            (
                BENCH.replace("at half the supply.", "at half."),
                SPEC.to_string(),
            ),
            (
                BENCH.replace("doc = \"The supply.\"", "doc = \"Its supply.\""),
                SPEC.to_string(),
            ),
            (BENCH.to_string(), SPEC.replace("q(\"1 A\")", "q(\"2 A\")")),
            (
                BENCH.to_string(),
                SPEC.replace("The supply current.", "Another."),
            ),
            (
                BENCH.to_string(),
                SPEC.replace("Its typical DC state.", "Another."),
            ),
            (BENCH.to_string(), SPEC.replace("An activity.", "Another.")),
        ] {
            assert_eq!(texts(&bench, &spec), hooked, "{bench}\n{spec}");
        }
    }

    #[test]
    fn keeps_the_formulas_that_a_hook_s_switch_and_controlled_sources_read() {
        // Each of the switch's four values, and a controlled source's, of a
        // formula of its own, beside midway's VA; the low fixture's
        // `quarter`, which no hook reads, left out still.
        let bench = BENCH
            .replace(
                "quarter = condition().vdd / 4\n",
                concat!(
                    "quarter = condition().vdd / 4\n",
                    "closed = q(\"1 kohm\")\n",
                    "opened = q(\"1e12 ohm\")\n",
                    "middle = condition().vdd / 3\n",
                    "band = q(\"0.1 V\")\n",
                    "gain = q(\"2 V/V\")\n",
                    "transconductance = q(\"1 mS\")\n",
                ),
            )
            .replacen(
                "        \"VA\": vsource(half, at = (6, 14)),\n",
                concat!(
                    "        \"VA\": vsource(half, at = (6, 14)),\n",
                    "        \"SW\": switch(on = closed, off = opened, threshold = middle, width = band, at = (30, 10)),\n",
                    "        \"EBUF\": vcvs(gain, at = (40, 10)),\n",
                    "        \"GSUM\": vccs(transconductance, at = (50, 10)),\n",
                ),
                1,
            )
            .replacen(
                "        label(net(\"y\"), at = port(\"DUT.y\")),\n",
                concat!(
                    "        label(net(\"y\"), at = port(\"DUT.y\")),\n",
                    "        label(net(\"y\"), at = term(\"SW.a\")),\n",
                    "        label(net(\"held\"), at = term(\"SW.b\")),\n",
                    "        label(net(\"a\"), at = term(\"SW.cp\")),\n",
                    "        label(net(\"vss\"), at = term(\"SW.cn\")),\n",
                    "        label(net(\"buffered\"), at = term(\"EBUF.p\")),\n",
                    "        label(net(\"vss\"), at = term(\"EBUF.n\")),\n",
                    "        label(net(\"held\"), at = term(\"EBUF.cp\")),\n",
                    "        label(net(\"vss\"), at = term(\"EBUF.cn\")),\n",
                    "        label(net(\"summed\"), at = term(\"GSUM.p\")),\n",
                    "        label(net(\"vss\"), at = term(\"GSUM.n\")),\n",
                    "        label(net(\"buffered\"), at = term(\"GSUM.cp\")),\n",
                    "        label(net(\"vss\"), at = term(\"GSUM.cn\")),\n",
                ),
                1,
            );
        let (hooked, _) = texts(&bench, SPEC);
        for formula in [
            "closed = q(\"1 kohm\")",
            "opened = q(\"1e12 ohm\")",
            "middle = condition().vdd / 3",
            "band = q(\"0.1 V\")",
            "gain = q(\"2 V/V\")",
            "transconductance = q(\"1 mS\")",
        ] {
            assert!(hooked.contains(formula), "{formula}: {hooked}");
        }
        assert!(!hooked.contains("quarter"), "{hooked}");
        assert!(hooked.contains("\"SW\": switch("), "{hooked}");
    }

    #[test]
    fn a_hook_s_fixture_is_refused_at_its_place_in_the_source() {
        let bench = read_bench(BENCH).expect("the bench reads");
        let at = |spec: &str| {
            unbound(&bench, &read_spec(spec).expect("the spec reads"))
                .iter()
                .map(|found| (found.at.map(|at| at.line), found.message.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(at(SPEC), vec![]);
        let misspelled = at(&SPEC.replace("dc_state(bench().midway", "dc_state(bench().midwya"));
        assert_eq!(misspelled.len(), 1, "{misspelled:?}");
        assert_eq!(misspelled[0].0, Some(7));
        assert!(
            misspelled[0].1.contains("no fixture midwya"),
            "{misspelled:?}"
        );
        let bound = at(&SPEC.replace(
            "dc_state(bench().midway",
            "dc_state(testbench(bench().midway, level = q(\"1 V\"))",
        ));
        assert_eq!(bound.len(), 1, "{bound:?}");
        assert!(bound[0].1.contains("its parameters are none"), "{bound:?}");
    }

    #[test]
    fn an_edit_of_what_a_hook_reads_changes_them() {
        let hooked = texts(BENCH, SPEC);
        for (bench, spec) in [
            (BENCH.replace("vdd / 2", "vdd / 3"), SPEC.to_string()),
            (
                BENCH.replace("vsource(half,", "vsource(q(\"1 V\"),"),
                SPEC.to_string(),
            ),
            (
                BENCH.to_string(),
                SPEC.replace("q(\"20 ns\")", "q(\"30 ns\")"),
            ),
            (
                BENCH.to_string(),
                SPEC.replace("a test's own reason", "another reason"),
            ),
            (BENCH.to_string(), SPEC.replace("typical = True, ", "")),
        ] {
            assert_ne!(texts(&bench, &spec), hooked, "{bench}\n{spec}");
        }
    }

    const GEOM_BENCH: &str = r#"half = condition().vdd / 2
quarter = condition().vdd / 4

midway = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4), doc = "The supply."),
        "VA": vsource(half, at = (6, 14)),
    },
    wires = [
        wire(net("a"), [term("VA.p"), y(10), port("DUT.a")], doc = "Input wire."),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VA.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y"), side = "right", doc = "Output."),
    ],
    doc = "Its input at half the supply.",
)

bench(
    measurements = {},
)
"#;

    #[test]
    fn geometry_fixture_strips_coordinates_wires_and_label_order() {
        let hooked = texts(GEOM_BENCH, SPEC);
        assert!(hooked.0.contains("at = (0, 0)"), "{}", hooked.0);
        assert!(!hooked.0.contains("wires ="), "{}", hooked.0);
        assert!(!hooked.0.contains("side ="), "{}", hooked.0);
        assert!(!hooked.0.contains("doc ="), "{}", hooked.0);
        // Derived text reads back and is a fixed point.
        assert_eq!(texts(&hooked.0, &hooked.1), hooked);

        // Moving elements, flipping/turning, rerouting wire tracks, reordering
        // labels, and editing docs leave hooks output byte-identical.
        let moved = GEOM_BENCH
            .replace("(18, 10)", "(30, 22)")
            .replace("at = (6, 4)", "at = (10, 8), flip = True, turn = 180")
            .replace("y(10)", "x(12), y(16)")
            .replace("side = \"right\"", "side = \"top\"")
            .replace("Input wire.", "Moved wire.");
        assert_eq!(texts(&moved, SPEC), hooked);

        let reordered_labels = GEOM_BENCH.replace(
            r#"        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),"#,
            r#"        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vdd"), at = term("VDD.p")),"#,
        );
        assert_eq!(texts(&reordered_labels, SPEC), hooked);

        // Changing actual electrical connectivity changes hooks output.
        let rewired = GEOM_BENCH.replace("wire(net(\"a\"),", "wire(net(\"other\"),");
        assert_ne!(texts(&rewired, SPEC), hooked);
    }

    #[test]
    fn geometry_fixture_refuses_missing_ground_pinless_wire_and_case_collision() {
        let run_hooked = |bench: &str| {
            hooked(&DataSpec {
                bench: bench.to_string(),
                spec: SPEC.to_string(),
                bench_path: "test.bench".to_string(),
                spec_path: "test.spec".to_string(),
                ..Default::default()
            })
        };

        // Missing ground fails at the original `ground = net("missing")` line (line 5).
        let missing_ground =
            GEOM_BENCH.replace("ground = net(\"vss\")", "ground = net(\"missing\")");
        let errs = run_hooked(&missing_ground).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.contains("test.bench:5:") && e.contains("has no net missing")),
            "{errs:?}"
        );

        // Pinless floating wire fails at its source line.
        let pinless = GEOM_BENCH.replace(
            "wire(net(\"a\"), [term(\"VA.p\"), y(10), port(\"DUT.a\")], doc = \"Input wire.\"),",
            "wire(net(\"a\"), [term(\"VA.p\"), y(10), port(\"DUT.a\")], doc = \"Input wire.\"),\n        wire(net(\"spare\"), [(2, 2), (6, 2)]),",
        );
        let errs = run_hooked(&pinless).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.contains("test.bench:") && e.contains("joining no element")),
            "{errs:?}"
        );

        // Case-only net collision fails at the conflicting label.
        let case_clash = GEOM_BENCH.replace(
            "label(net(\"vdd\"), at = port(\"DUT.vdd\")),",
            "label(net(\"VDD\"), at = port(\"DUT.vdd\")),",
        );
        let errs = run_hooked(&case_clash).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.contains("test.bench:") && e.contains("differ only in case")),
            "{errs:?}"
        );
    }
}
