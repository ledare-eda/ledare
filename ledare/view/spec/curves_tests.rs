// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The saved curves read for the page: calls, budget, the kept points.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
use result_rust_proto::ledare::sim::Devices;
use spec_runner::compile;
use spec_runner::compile::analysis::Kind;
use stages_testing::{Plot, Session, simulations};

use crate::curves::{Call, Pool, kept, read, summed};
use crate::proto::series::Values;

/// A real plot of `role` of `vectors`, each its label and its values.
fn plot(role: &str, vectors: &[(&str, Vec<f64>)]) -> Plot {
    let given: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(label, values)| (*label, values.as_slice()))
        .collect();
    Plot::real(role, &given)
}

/// An operating point of `vectors`, each its label and its one value.
fn point(vectors: &[(&str, f64)]) -> Plot {
    let given: Vec<(&str, Vec<f64>)> = vectors
        .iter()
        .map(|(label, value)| (*label, vec![*value]))
        .collect();
    plot("op", &given)
}

/// A transient of `points` points of v(out), a ramp with one spike.
fn transient(points: usize, scale: f64) -> Plot {
    let (mut times, mut values) = (Vec::new(), Vec::new());
    for i in 0..points {
        times.push(i as f64 * 1e-9);
        values.push(if i == points / 3 {
            5.0
        } else {
            scale * i as f64 / points as f64
        });
    }
    plot("tran", &[("time", times), ("v(out)", values)])
}

/// The directory of the test's own named `name`, below the test's
/// temporary directory.
fn base(name: &str) -> PathBuf {
    std::env::var("TEST_TMPDIR")
        .map_or_else(|_| std::env::temp_dir(), PathBuf::from)
        .join(name)
}

/// A directory of the test's own for a pool, made anew.
fn directory(name: &str) -> PathBuf {
    let found = base(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("a directory");
    found
}

/// The directory of the session `session` of the pool of the test's own
/// directory `name`, of its one stage and the models that deal no mismatch.
fn session_directory(name: &str, session: &str) -> PathBuf {
    base(name).join("ordinary_results_0").join(session)
}

/// Removes the session `session` of the pool of `name`, as a session that
/// failed before it wrote its result.
fn removed(name: &str, session: &str) {
    std::fs::remove_dir_all(session_directory(name, session)).expect("the session's directory");
}

/// A call that a pool simulated: its id, its simulation's analyses, and
/// its session.
struct Planned {
    id: String,
    analyses: Vec<Kind>,
    session: Session,
    /// The voltages that its simulation reads at terminals or pins
    /// (`Simulation.readings`), which the stage's testing pool binds.
    readings: Vec<String>,
}

/// A call `id` of `analyses`, in the session `session`.
fn called(id: &str, analyses: Vec<Kind>, session: Session) -> Planned {
    Planned {
        id: id.to_string(),
        analyses,
        session,
        readings: Vec::new(),
    }
}

/// A call `id` of one transient, its plot `plot`, in a session of its own,
/// `name`.
fn tran_call(id: &str, name: &str, plot: Plot) -> Planned {
    called(id, vec![stages_testing::tran()], named(name, vec![plot]))
}

/// A session `name` of `plots`, each analysis's.
fn named(name: &str, plots: Vec<Plot>) -> Session {
    Session {
        key: Some(name.to_string()),
        name: Some(name.to_string()),
        ..Session::of(plots)
    }
}

/// A DC sweep of the source `source`.
fn dc_of(source: &str) -> Kind {
    Kind::Dc(Box::new(compile::Dc {
        source: source.to_string(),
        ..Default::default()
    }))
}

/// The pool of `calls`, simulated in one stage as a PDK's programs write
/// it, in the test's own directory `name`: its plan, each call's invocation
/// with the stage in its history, and its stage's files.
fn pool_of(name: &str, calls: Vec<Planned>) -> Pool {
    let root = directory(name);
    let planned: Vec<(&str, compile::Fixture, compile::Simulation)> = calls
        .iter()
        .map(|call| {
            let mut simulation = stages_testing::simulation(&call.analyses, &[]);
            simulation.readings = call.readings.clone();
            (call.id.as_str(), compile::Fixture::default(), simulation)
        })
        .collect();
    let mut stages = stages_testing::Pool::new(&root);
    stages.stage(
        simulations(&planned),
        calls.iter().map(|call| call.session.clone()).collect(),
    );
    let plan = Preparation {
        invocations: calls
            .iter()
            .enumerate()
            .map(|(at, call)| PreparedInvocation {
                id: call.id.clone(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![u32::try_from(at).expect("a test's calls")],
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let (compiled, simulations, results) = stages.files();
    Pool {
        plan: plan.encode_to_vec(),
        compiled,
        simulations,
        results,
        compile_inputs: Vec::new(),
    }
}

fn call(test: &str, condition: u32, measure: &str) -> Call {
    Call {
        test: test.to_string(),
        condition,
        measure: measure.to_string(),
        index: condition,
    }
}

#[test]
fn a_calls_plots_are_its_sessions_outputs_its_own_of_a_session_of_several() {
    // Two calls ran in one session of several, each its own plot; a third
    // alone, of the seed 2 that a Monte Carlo sample's session has.
    let pool = pool_of(
        "curves_mapping",
        vec![
            tran_call("t/0/m/0", "whole", transient(10, 1.0)),
            tran_call("t/1/m/0", "whole", transient(10, 2.0)),
            called(
                "t/2/m/0",
                vec![stages_testing::tran()],
                Session {
                    seed: 2,
                    ..named("alone", vec![transient(10, 3.0)])
                },
            ),
        ],
    );
    let calls = vec![call("t", 0, "m"), call("t", 1, "m"), call("t", 2, "m")];
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &calls, &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.note, "");
    assert_eq!(found.calls.len(), 3);
    let last = |c: usize| {
        let analysis = &found.calls[c].analyses[0];
        assert_eq!(analysis.kind, "tran");
        assert_eq!(analysis.x_unit, "s");
        match &analysis.series[0].values {
            Some(Values::Q16(q)) => q.high,
            other => panic!("{other:?}"),
        }
    };
    // Each its own: the spike, 5 V, the highest of each.
    assert_eq!((last(0), last(1), last(2)), (5.0, 5.0, 5.0));
    let low = |c: usize| match &found.calls[c].analyses[0].series[0].values {
        Some(Values::Q16(q)) => {
            let bytes = &q.values;
            let last = u16::from_le_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]);
            q.low + (q.high - q.low) * f64::from(last) / 65535.0
        }
        other => panic!("{other:?}"),
    };
    // Their last points: 0.9 of 1, of 2 and of 3 V, the seed's.
    assert!((low(0) - 0.9).abs() < 1e-3, "{}", low(0));
    assert!((low(1) - 1.8).abs() < 1e-3, "{}", low(1));
    assert!((low(2) - 2.7).abs() < 1e-3, "{}", low(2));
    // The three share one abscissa.
    assert_eq!(found.axes.len(), 1);
    // A call that the plan doesn't hold says so.
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let missing = unsafe { read(&pool, &[call("t", 9, "m")], &BTreeSet::new(), usize::MAX) };
    assert_eq!(missing.calls[0].error, "the pool's plan has no such call");
}

#[test]
fn past_the_budget_only_the_kept_conditions_keep_curves() {
    let pool = pool_of(
        "curves_budget",
        (0..40)
            .map(|i| {
                tran_call(
                    &format!("t/{i}/m/0"),
                    &format!("d{i}"),
                    transient(5000 + i, 1.0),
                )
            })
            .collect(),
    );
    let calls: Vec<Call> = (0..40).map(|i| call("t", i, "m")).collect();
    let first = BTreeSet::from([call("t", 3, "m"), call("t", 7, "m")]);
    // Every curve within a budget that holds them all, as the view's
    // own does a check of 40 conditions' transients.
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let all = unsafe { read(&pool, &calls, &first, usize::MAX) };
    assert_eq!(all.calls.len(), 40);
    assert!(all.calls.iter().all(|c| !c.analyses.is_empty()));
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let within = unsafe { read(&pool, &calls, &first, crate::curves::BUDGET) };
    assert!(!within.budgeted && within.calls.len() == 40 && within.dropped.is_empty());
    assert_eq!(crate::curves::BUDGET, 2 * 1024 * 1024);
    // A threshold of about ten calls' curves: the first two alone, why, and
    // the exact 38 trimmed calls in `dropped`.
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let some = unsafe { read(&pool, &calls, &first, 10 * 1800) };
    let kept: Vec<u32> = some.calls.iter().map(|c| c.condition).collect();
    assert_eq!(kept, vec![3, 7]);
    assert!(some.budgeted);
    let dropped: Vec<u32> = some.dropped.iter().map(|d| d.condition).collect();
    let expected_dropped: Vec<u32> = (0..40).filter(|i| *i != 3 && *i != 7).collect();
    assert_eq!(dropped, expected_dropped);
    assert_eq!(crate::curves::budget_text(), "2 MB");
    assert_eq!(some.note, crate::curves::budget_note());
    assert!(
        some.note.starts_with(
            "Some conditions' curves and figures were left out to keep the page small."
        )
    );
    assert!(
        some.note
            .contains("A check whose data passes 2 MB keeps curves and figures only for")
    );
    assert!(!all.budgeted && all.dropped.is_empty());
    // Each transient of 5000 points thinned to at most 300 and a few.
    let points = |c: &crate::proto::CallCurves| match &c.analyses[0].series[0].values {
        Some(Values::Q16(q)) => q.values.len() / 2,
        other => panic!("{other:?}"),
    };
    assert!(some.calls.iter().all(|c| points(c) <= 302));
}

#[test]
fn thinning_keeps_each_buckets_extremes_and_the_ends() {
    let n = 10_000;
    let mut wave: Vec<f64> = (0..n).map(|i| (i as f64 / 500.0).sin()).collect();
    wave[4321] = 10.0;
    wave[7777] = -10.0;
    let ramp: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let chosen = kept(&[wave, ramp], n, 300);
    assert!(chosen.len() <= 302, "{}", chosen.len());
    for index in [0, 4321, 7777, n - 1] {
        assert!(chosen.contains(&index), "{index}");
    }
    assert!(chosen.windows(2).all(|w| w[0] < w[1]));
    // A short curve keeps every point.
    assert_eq!(kept(&[vec![1.0, 2.0, 3.0]], 3, 300), vec![0, 1, 2]);
}

#[test]
fn a_density_summed_is_exact_of_white_and_of_one_over_f_noise() {
    let frequency: Vec<f64> = (0..=60).map(|k| 10f64.powf(f64::from(k) / 20.0)).collect();
    // White: 10 nV/√Hz summed over [1 Hz, f] is 10 nV × √(f − 1).
    let white = vec![1e-8; frequency.len()];
    let sum = summed(&frequency, &white);
    for (f, s) in frequency.iter().zip(&sum) {
        let expected = 1e-8 * (f - 1.0).sqrt();
        assert!(
            (s - expected).abs() <= 1e-12 * expected.max(1e-30) + 1e-24,
            "{f}"
        );
    }
    // 1/f: a density² of k / f sums to k ln(f / 1 Hz).
    let flicker: Vec<f64> = frequency.iter().map(|f| (1e-14 / f).sqrt()).collect();
    let sum = summed(&frequency, &flicker);
    let last = *sum.last().expect("a sum");
    let expected = (1e-14 * 1000f64.ln()).sqrt();
    assert!(
        (last - expected).abs() <= 1e-12 * expected,
        "{last} {expected}"
    );
}

// The encodings that the page's script decodes (js/data.mjs, `valuesOf`),
// whose test (data_test.mjs) decodes these same texts.
#[test]
fn a_series_is_one_number_uint16_or_float32_as_the_script_decodes_it() {
    use crate::proto::series::Values as V;
    use crate::results_html::base64;
    let of = |values: &[f64], exact: bool| super::series("v", "V", "", values, exact).values;
    assert_eq!(
        base64(&super::f32_bytes(&[1.0, -2.5, 0.1])),
        "AACAPwAAIMDNzMw9"
    );
    match of(&[0.0, 0.5, 1.0], false) {
        Some(V::Q16(q)) => {
            assert_eq!((q.low, q.high), (0.0, 1.0));
            assert_eq!(base64(&q.values), "AAD/f/7/");
        }
        other => panic!("{other:?}"),
    }
    // A value that isn't finite is a gap, 65535, which no value is, never
    // the low end, a false dip; all one value is that one.
    match of(&[2.0, f64::NAN, 4.0], false) {
        Some(V::Q16(q)) => assert_eq!(q.values, [0, 0, 255, 255, 254, 255]),
        other => panic!("{other:?}"),
    }
    assert!(matches!(of(&[3.0, 3.0], false), Some(V::Constant(c)) if c == 3.0));
    assert!(matches!(of(&[f64::NAN], false), Some(V::Constant(c)) if c.is_nan()));
    assert!(matches!(of(&[1.0, -2.5], true), Some(V::F32(_))));
}

#[test]
fn a_missing_or_malformed_result_is_a_sentence_of_its_call_and_the_others_read() {
    let pool = pool_of(
        "curves_missing",
        vec![
            tran_call("t/0/m/0", "good", transient(10, 1.0)),
            tran_call("t/1/m/0", "gone", transient(10, 1.0)),
            tran_call("t/2/m/0", "bad", transient(10, 1.0)),
        ],
    );
    removed("curves_missing", "gone");
    std::fs::write(
        session_directory("curves_missing", "bad").join("session.binpb"),
        b"\xff\xff not a result",
    )
    .expect("a malformed result");
    let calls = [call("t", 0, "m"), call("t", 1, "m"), call("t", 2, "m")];
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &calls, &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.calls[0].error, "");
    assert_eq!(found.calls[0].analyses.len(), 1);
    assert_eq!(found.calls[1].error, "the pool holds no result of gone");
    assert!(found.calls[1].analyses.is_empty());
    assert!(
        found.calls[2].error.contains("bad/session.binpb: "),
        "{}",
        found.calls[2].error
    );
    // A plan that doesn't decode: one sentence for all.
    let broken = Pool {
        plan: b"\xff\xff".to_vec(),
        compiled: Vec::new(),
        simulations: Vec::new(),
        results: Vec::new(),
        compile_inputs: Vec::new(),
    };
    assert!(
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        unsafe { read(&broken, &calls, &BTreeSet::new(), usize::MAX) }
            .note
            .starts_with("The pool's plan doesn't decode: ")
    );
}

#[test]
fn a_plot_that_doesnt_read_is_its_calls_sentence_and_the_others_curves_are_kept() {
    // A session of two analyses whose first plot is corrupt: its sentence
    // is the call's, and the second's curve is kept, as main kept it.
    let pool = pool_of(
        "curves_one_corrupt",
        vec![called(
            "t/0/m/0",
            vec![stages_testing::tran(), stages_testing::tran()],
            Session {
                plots: vec![
                    Some(Err(b"not a plot".to_vec())),
                    Some(Ok(transient(10, 1.0))),
                ],
                ..named("two", Vec::new())
            },
        )],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &[call("t", 0, "m")], &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.calls[0].analyses.len(), 1);
    assert_eq!(found.calls[0].analyses[0].kind, "tran");
    assert!(
        found.calls[0]
            .error
            .starts_with("0_0_tran.arrow of two doesn't read as a plot: "),
        "{}",
        found.calls[0].error
    );
}

#[test]
fn a_plot_that_repeats_a_name_gives_the_axis_its_first_and_each_curve_by_its_place() {
    // `time` and `v(out)` each twice, of other values: the x axis is the
    // first `time`, and each vector after the first is a curve of its own,
    // in its place, none merged with another of its name.
    let rows: Vec<Vec<f64>> = (0..4)
        .map(|i| {
            let i = f64::from(i);
            vec![i * 1e-9, 1.0 + i, 7.0 - i, -5.0 * i]
        })
        .collect();
    let column = |at: usize| rows.iter().map(|row| row[at]).collect::<Vec<f64>>();
    let repeated = plot(
        "tran",
        &[
            ("time", column(0)),
            ("v(out)", column(1)),
            ("time", column(2)),
            ("v(out)", column(3)),
        ],
    );
    let pool = pool_of(
        "curves_repeated",
        vec![tran_call("t/0/m/0", "repeated", repeated)],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &[call("t", 0, "m")], &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.calls[0].error, "");
    let analysis = &found.calls[0].analyses[0];
    assert_eq!(
        found.axes[analysis.axis as usize],
        super::f32_bytes(&column(0))
    );
    let curves: Vec<_> = [(1, "v(out)", "V"), (2, "time", "s"), (3, "v(out)", "V")]
        .into_iter()
        .map(|(at, vector, unit)| super::series(vector, unit, "", &column(at), false))
        .collect();
    assert_eq!(analysis.series, curves);
}

#[test]
fn each_analysis_kind_gives_its_curves_and_others_none() {
    // An AC plot of one complex vector whose phase goes past -180°.
    let ac = Plot::complex(
        "ac",
        &[
            ("frequency", &[(1.0, 0.0), (10.0, 0.0), (100.0, 0.0)]),
            ("v(out)", &[(10.0, 0.0), (-1.0, 0.1), (-0.1, -0.01)]),
        ],
    );
    let dc = plot(
        "dc",
        &[
            ("sweep", vec![0.0, 0.5, 1.0]),
            ("v(out)", vec![0.1, 0.9, 1.7]),
        ],
    );
    let noise = plot(
        "noise",
        &[
            ("frequency", vec![1.0, 10.0, 100.0]),
            ("output_noise_spectrum", vec![1e-8, 1e-8, 1e-8]),
        ],
    );
    let op = point(&[("v(out)", 0.9), ("v(in)", 0.5)]);
    let one = plot("tran", &[("time", vec![0.0]), ("v(out)", vec![1.0])]);
    let pool = pool_of(
        "curves_kinds",
        vec![
            called("t/0/m/0", vec![stages_testing::ac()], named("ac", vec![ac])),
            called("t/1/m/0", vec![dc_of("VIN")], named("dc", vec![dc])),
            called(
                "t/2/m/0",
                vec![stages_testing::noise()],
                named("noise", vec![noise]),
            ),
            called("t/3/m/0", vec![stages_testing::op()], named("op", vec![op])),
            tran_call("t/4/m/0", "one", one),
        ],
    );
    let calls: Vec<Call> = (0..5).map(|i| call("t", i, "m")).collect();
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &calls, &BTreeSet::new(), usize::MAX) };
    let analysis = |c: usize| &found.calls[c].analyses;
    // AC: its magnitude in dB and its phase, unwrapped past -180°.
    let ac = &analysis(0)[0];
    assert_eq!(
        (ac.kind.as_str(), ac.title.as_str(), ac.x_unit.as_str()),
        ("ac", "AC analysis", "Hz")
    );
    let parts: Vec<(&str, &str)> = ac
        .series
        .iter()
        .map(|s| (s.unit.as_str(), s.part.as_str()))
        .collect();
    assert_eq!(parts, [("dBV", "db"), ("°", "phase")]);
    let phase = super::unwrapped(&[(10.0, 0.0), (-1.0, 0.1), (-0.1, -0.01)]);
    assert!((phase[1] - 174.289).abs() < 1e-3, "{phase:?}");
    assert!((phase[2] - 185.711).abs() < 1e-3, "{phase:?}");
    // DC: titled by its swept source, of the sweep's unit.
    let dc = &analysis(1)[0];
    assert_eq!(
        (dc.title.as_str(), dc.x_name.as_str(), dc.x_unit.as_str()),
        ("DC sweep of VIN", "VIN", "V")
    );
    // Noise: its density, exactly, and its sum.
    let noise = &analysis(2)[0];
    let parts: Vec<(&str, &str)> = noise
        .series
        .iter()
        .map(|s| (s.unit.as_str(), s.part.as_str()))
        .collect();
    assert_eq!(parts, [("V/Hz^(1/2)", ""), ("V", "sum")]);
    // An operating point, and a curve of one point, are no curves.
    assert!(analysis(3).is_empty());
    assert!(analysis(4).is_empty());
}

#[test]
fn the_calls_with_curves_are_each_line_measures_at_each_condition_the_kept_first() {
    let view = crate::testing::made_with(
        Some(crate::testing::check(
            crate::testing::Netlist::SCHEMATIC,
            "amp_0",
            [34.0, 31.0, 33.0],
        )),
        None,
    );
    let lines = &view.schematic.as_option().expect("results").lines;
    let (all, first) = crate::curves::calls(&view, lines, &[]);
    // `response` measures `gain` at four conditions, `nominal` `open` at
    // one; `mismatch`'s measure is a population's, and `area` has none.
    let named: Vec<String> = all.iter().map(Call::id).collect();
    assert_eq!(
        named,
        [
            "response/0/gain/0",
            "response/1/gain/0",
            "response/2/gain/0",
            "response/3/gain/0",
            "nominal/0/open/0"
        ]
    );
    // The kept: the response's line's worst, and each axis value's.
    assert!(first.contains(&call("response", 1, "gain")));
    assert!(first.iter().all(|c| all.contains(c)));

    // Conditions omitted after layout are excluded from both `all` and `first`.
    let mut subset_lines = lines.clone();
    for line in subset_lines.iter_mut().filter(|l| l.test == "response") {
        for i in 0..3 {
            line.cells[i].measured = false;
            line.cells[i].error = crate::fill::NOT_RUN_AFTER_LAYOUT.into();
        }
        line.cells[3].measured = true;
        line.cells[3].error.clear();
        line.worst = 3;
    }
    let (sub_all, sub_first) = crate::curves::calls(&view, &subset_lines, lines);
    let sub_named: Vec<String> = sub_all.iter().map(Call::id).collect();
    assert_eq!(sub_named, ["response/3/gain/0", "nominal/0/open/0"]);
    assert!(sub_first.iter().all(|c| sub_all.contains(c)));
}

#[test]
fn a_views_check_reads_its_pools_curves_of_each_lines_calls() {
    // The test's view, its check before layout with a pool whose plan runs
    // `response`'s four calls, each a transient of its own scale.
    let pool = pool_of(
        "curves_view",
        (0..4)
            .map(|i| {
                tran_call(
                    &format!("response/{i}/gain/0"),
                    &format!("r{i}"),
                    transient(20, f64::from(i + 1)),
                )
            })
            .collect(),
    );
    let mut check = crate::testing::check(
        crate::testing::Netlist::SCHEMATIC,
        "amp_0",
        [34.0, 31.0, 33.0],
    );
    check.pool = Some(pool);
    let view = crate::testing::made_with(Some(check), None);
    let curves = view
        .schematic
        .as_option()
        .and_then(|r| r.curves.as_option())
        .expect("its curves");
    assert_eq!(curves.note, "");
    let read: Vec<(String, u32, usize)> = curves
        .calls
        .iter()
        .map(|c| (c.test.clone(), c.condition, c.analyses.len()))
        .collect();
    // Each of `response`'s calls, its one analysis; `nominal`'s call, which
    // the plan doesn't hold, says so.
    assert_eq!(
        read,
        [
            ("nominal".to_string(), 0, 0),
            ("response".to_string(), 0, 1),
            ("response".to_string(), 1, 1),
            ("response".to_string(), 2, 1),
            ("response".to_string(), 3, 1),
        ]
    );
    assert_eq!(curves.calls[0].error, "the pool's plan has no such call");
}

#[test]
fn all_curves_lifts_the_budget_for_curves_figures_and_operating_points() {
    use buffa::MessageField;
    use spec_fixtures::protocol::{Response, Responses, response::Outcome};

    // Each call's transient and its captured operating point.
    let calls = || -> Vec<Planned> {
        (0..4)
            .map(|i| {
                called(
                    &format!("response/{i}/gain/0"),
                    vec![stages_testing::tran()],
                    Session {
                        capture: Some(point(&[("v(out)", 0.5 + 0.1 * f64::from(i))])),
                        devices: vec![Devices {
                            name: format!("{i}_devices"),
                            solved: true,
                            ..Default::default()
                        }],
                        ..named(&format!("r{i}"), vec![transient(20, f64::from(i + 1))])
                    },
                )
            })
            .collect()
    };
    let make_figure = |caption: String| crate::figures::Figure {
        caption,
        panels: vec![crate::figures::Panel {
            x: MessageField::some(crate::figures::Axis {
                label: "time".into(),
                unit: "s".into(),
                ..Default::default()
            }),
            y: MessageField::some(crate::figures::Axis {
                label: "v(out)".into(),
                unit: "V".into(),
                ..Default::default()
            }),
            curves: vec![crate::figures::Curve {
                name: "v(out)".into(),
                x: vec![0.0, 1e-9],
                y: vec![0.0, 1.0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    // Condition 1 is favoured (line worst); a caption past `BUDGET` forces
    // `reserved > BUDGET`, so the default build drops non-favoured conditions
    // (0 and 3) from curves, figures and operating points.
    let figures = Responses {
        responses: (0..4)
            .map(|i| Response {
                id: format!("response/{i}/gain/0"),
                outcome: Some(Outcome::Figure(Box::new(make_figure(if i == 1 {
                    "x".repeat(crate::curves::BUDGET + 1024)
                } else {
                    format!("figure {i}")
                })))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let make_check = || {
        let mut check = crate::testing::check(
            crate::testing::Netlist::SCHEMATIC,
            "amp_0",
            [34.0, 31.0, 33.0],
        );
        check.extracted = Responses {
            responses: (0..4)
                .map(|i| Response {
                    id: format!("response/{i}/gain/0"),
                    outcome: Some(crate::testing::probe_result(2.5, 1.2, &[])),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec();
        check.pool = Some(pool_of("curves_all_curves", calls()));
        check.figures = vec![figures.encode_to_vec()];
        check
    };

    // Default: budgeted — only favoured conditions (1 and 2) keep curves,
    // figures and operating points, and the page JSON carries `"bg"`.
    let budgeted = crate::testing::made_with_all_curves(Some(make_check()), None, false);
    let b_res = budgeted.schematic.as_option().expect("schematic results");
    let b_cv = b_res.curves.as_option().expect("curves");
    let b_op = b_res.operating_points.as_option().expect("op");
    assert!(b_cv.budgeted);
    assert_eq!(b_cv.note, crate::curves::budget_note());
    let b_cv_conds: Vec<u32> = b_cv
        .calls
        .iter()
        .filter(|c| c.test == "response")
        .map(|c| c.condition)
        .collect();
    assert_eq!(b_cv_conds, [1, 2]);
    let b_fg_conds: Vec<u32> = b_res.figures.iter().map(|f| f.condition).collect();
    assert_eq!(b_fg_conds, [1, 2]);
    let b_op_conds: Vec<u32> = b_op
        .calls
        .iter()
        .filter(|c| c.test == "response")
        .map(|c| c.condition)
        .collect();
    assert_eq!(b_op_conds, [1, 2]);
    assert!(!b_op.note.is_empty(), "op note set when budgeted");
    let mut b_json = String::new();
    crate::results_html::json(&budgeted, &mut b_json, false);
    assert!(
        b_json.contains(&format!("\"bg\":\"{}\"", crate::curves::budget_text())),
        "default budgeted page emits bg"
    );
    let b_dr_conds: Vec<u32> = b_cv.dropped.iter().map(|d| d.condition).collect();
    assert_eq!(b_dr_conds, [0, 3]);
    assert!(
        b_json.contains("\"dr\":{\"response/gain\":[0,3]}"),
        "default budgeted page emits dr"
    );
    assert!(
        b_json.contains("\"om\":{\"response/gain\":[1,2]}"),
        "default budgeted page records only kept figure-covered calls in om"
    );

    // With `--all-curves`: threshold lifted — every condition keeps curves,
    // figures and operating points, notes stay empty, and JSON has no `"bg"`
    // or `"dr"`.
    let all = crate::testing::made_with_all_curves(Some(make_check()), None, true);
    let a_res = all.schematic.as_option().expect("schematic results");
    let a_cv = a_res.curves.as_option().expect("curves");
    let a_op = a_res.operating_points.as_option().expect("op");
    assert!(!a_cv.budgeted);
    assert!(a_cv.dropped.is_empty());
    assert_eq!(a_cv.note, "");
    let a_cv_conds: Vec<u32> = a_cv
        .calls
        .iter()
        .filter(|c| c.test == "response")
        .map(|c| c.condition)
        .collect();
    assert_eq!(a_cv_conds, [0, 1, 2, 3]);
    let a_fg_conds: Vec<u32> = a_res.figures.iter().map(|f| f.condition).collect();
    assert_eq!(a_fg_conds, [0, 1, 2, 3]);
    let a_op_conds: Vec<u32> = a_op
        .calls
        .iter()
        .filter(|c| c.test == "response")
        .map(|c| c.condition)
        .collect();
    assert_eq!(a_op_conds, [0, 1, 2, 3]);
    assert_eq!(a_op.note, "");
    let mut a_json = String::new();
    crate::results_html::json(&all, &mut a_json, false);
    assert!(
        !a_json.contains("\"bg\":"),
        "all-curves page must not emit bg"
    );
    assert!(
        !a_json.contains("\"dr\":"),
        "all-curves page must not emit dr"
    );
    assert!(
        a_json.contains("\"om\":{\"response/gain\":[0,1,2,3]}"),
        "all-curves page keeps every figure-covered call in om without trimming"
    );
}

#[test]
fn dropped_list_holds_only_trimmed_calls_never_failed_or_curve_less_calls() {
    use buffa::MessageField;
    use spec_fixtures::protocol::{Response, Responses, response::Outcome};

    // 1. Direct `curves::read`: cond 0 (favoured) succeeds; cond 1 (non-favoured)
    //    succeeds with a transient; cond 2 (non-favoured) failed before saving
    //    any result file; cond 3 (non-favoured) saved only an operating point
    //    (no swept curve); cond 4 (non-favoured, after break) succeeded with a
    //    transient; cond 5 (non-favoured, after break) had a result file with
    //    its plot missing. Only 1 and 4 had curves that were trimmed.
    let pool = pool_of(
        "curves_dropped_exact",
        vec![
            tran_call("t/0/m/0", "d0", transient(500, 1.0)),
            tran_call("t/1/m/0", "d1", transient(500, 2.0)),
            tran_call("t/2/m/0", "missing", transient(500, 3.0)),
            called(
                "t/3/m/0",
                vec![stages_testing::op()],
                named("d3", vec![point(&[("v(out)", 0.9)])]),
            ),
            tran_call("t/4/m/0", "d4", transient(500, 4.0)),
            // Failed before it wrote its plot.
            called(
                "t/5/m/0",
                vec![stages_testing::tran()],
                Session {
                    plots: vec![None],
                    ..named("d5", Vec::new())
                },
            ),
        ],
    );
    removed("curves_dropped_exact", "missing");
    let calls: Vec<Call> = (0..6).map(|i| call("t", i, "m")).collect();
    let first = BTreeSet::from([call("t", 0, "m")]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let trimmed = unsafe { read(&pool, &calls, &first, 0) };
    assert!(trimmed.budgeted);
    let dropped_conds: Vec<u32> = trimmed.dropped.iter().map(|d| d.condition).collect();
    assert_eq!(dropped_conds, [1, 4]);

    // 2. End-to-end `fill::view`: in `testing::check`, conds 1 & 2 are favoured,
    //    cond 0 succeeded (and has a figure trimmed by the threshold, even if its
    //    simulation saved only an OP and no swept curve), and cond 3 failed ("the
    //    solver didn't converge") with no pool result and an error-only figure
    //    (`Outcome::Error`) that stays kept and is never placed in `dropped`.
    let view_pool = pool_of(
        "curves_dropped_failed_view",
        vec![
            called(
                "response/0/gain/0",
                vec![stages_testing::op()],
                named("r0", vec![point(&[("v(out)", 0.9)])]),
            ),
            tran_call("response/1/gain/0", "r1", transient(20, 2.0)),
            tran_call("response/2/gain/0", "r2", transient(20, 3.0)),
            tran_call("response/3/gain/0", "r3", transient(20, 4.0)),
        ],
    );
    removed("curves_dropped_failed_view", "r3");
    let make_fig = |caption: String| crate::figures::Figure {
        caption,
        panels: vec![crate::figures::Panel {
            x: MessageField::some(crate::figures::Axis {
                label: "time".into(),
                unit: "s".into(),
                ..Default::default()
            }),
            y: MessageField::some(crate::figures::Axis {
                label: "v(out)".into(),
                unit: "V".into(),
                ..Default::default()
            }),
            curves: vec![crate::figures::Curve {
                name: "v(out)".into(),
                x: vec![0.0, 1e-9],
                y: vec![0.0, 1.0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    // Conds 0, 1, 2 have real figures (cond 0 has no swept curve, only a figure!);
    // cond 3 failed and has an error-only figure response (no pool result).
    let figures = Responses {
        responses: vec![
            Response {
                id: "response/0/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(make_fig("figure 0".into())))),
                ..Default::default()
            },
            Response {
                id: "response/1/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(make_fig(
                    "x".repeat(crate::curves::BUDGET + 1024),
                )))),
                ..Default::default()
            },
            Response {
                id: "response/2/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(make_fig("figure 2".into())))),
                ..Default::default()
            },
            Response {
                id: "response/3/gain/0".into(),
                outcome: Some(Outcome::Error("the solver didn't converge".into())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut check = crate::testing::check(
        crate::testing::Netlist::SCHEMATIC,
        "amp_0",
        [34.0, 31.0, 33.0],
    );
    check.extracted = Responses {
        responses: (0..4)
            .map(|i| Response {
                id: format!("response/{i}/gain/0"),
                outcome: Some(crate::testing::probe_result(2.5, 1.2, &[])),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();
    check.pool = Some(view_pool);
    check.figures = vec![figures.encode_to_vec()];
    let view = crate::testing::made_with(Some(check), None);
    let res = view.schematic.as_option().expect("schematic results");
    let cv = res.curves.as_option().expect("curves");
    assert!(cv.budgeted);
    let dr: Vec<(String, u32, String)> = cv
        .dropped
        .iter()
        .map(|d| (d.test.clone(), d.condition, d.measure.clone()))
        .collect();
    assert_eq!(dr, [("response".to_string(), 0, "gain".to_string())]);
    // Error-only figure for cond 3 stays kept; cond 0's real figure was trimmed.
    let kept_figs: Vec<u32> = res.figures.iter().map(|f| f.condition).collect();
    assert_eq!(kept_figs, [1, 2, 3]);
    assert_eq!(res.figures[2].error, "the solver didn't converge");
    let mut json = String::new();
    crate::results_html::json(&view, &mut json, false);
    assert!(json.contains("\"dr\":{\"response/gain\":[0]}"), "{json}");
}

fn proto_condition(
    corner: &str,
    temperature_c: f64,
    supply_scale: f64,
    swept: &[(&str, &str)],
) -> crate::proto::Condition {
    crate::proto::Condition {
        corner: corner.to_string(),
        temperature_c,
        supply_scale,
        vdd: 1.8 * supply_scale,
        swept: swept
            .iter()
            .map(|(name, text)| crate::proto::Swept {
                name: (*name).to_string(),
                value: buffa::MessageField::some(crate::proto::Figure {
                    text: (*text).to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn grid_layout_picks_grid_and_switch_axes_and_orders_slices_like_the_view() {
    // Corner × temperature preferred with two switches (supply and swept),
    // corners sorted in CORNERS order (tt, ff, ss), temperatures ascending.
    let mut conds = Vec::new();
    for corner in ["ss", "tt", "ff"] {
        for temp in [125.0, -40.0] {
            for supply in [1.1, 0.9] {
                for cm in ["0.8", "0.5"] {
                    conds.push(proto_condition(corner, temp, supply, &[("cm", cm)]));
                }
            }
        }
    }
    let layout = crate::curves::grid_layout(&conds).expect("4-axis grid");
    assert_eq!(layout.rows, "corner");
    assert_eq!(layout.cols, "temperature");
    assert_eq!(layout.switches, ["supply", "swept:cm"]);
    assert_eq!(layout.slices.len(), 4);
    // First slice is supply=0.9, cm=0.5 in row-major order:
    // (tt,-40), (tt,125), (ff,-40), (ff,125), (ss,-40), (ss,125).
    let expected_first: Vec<(&str, f64)> = layout.slices[0]
        .iter()
        .map(|&i| {
            let c = &conds[i as usize];
            assert_eq!(c.supply_scale, 0.9);
            assert_eq!(c.swept[0].value.as_option().unwrap().text, "0.5");
            (c.corner.as_str(), c.temperature_c)
        })
        .collect();
    assert_eq!(
        expected_first,
        [
            ("tt", -40.0),
            ("tt", 125.0),
            ("ff", -40.0),
            ("ff", 125.0),
            ("ss", -40.0),
            ("ss", 125.0),
        ]
    );

    // Without both corner and temperature: most values down, numeric across.
    let mut non_ct = Vec::new();
    for supply in [0.9, 1.0, 1.1] {
        for iin in ["10 uA", "1 uA", "20 uA", "5 uA"] {
            non_ct.push(proto_condition("tt", 27.0, supply, &[("iin", iin)]));
        }
    }
    let layout2 = crate::curves::grid_layout(&non_ct).expect("supply x iin");
    assert_eq!(layout2.rows, "swept:iin");
    assert_eq!(layout2.cols, "supply");
    assert!(layout2.switches.is_empty());
    // Numeric-prefix swept values ("1 uA", "5 uA", "10 uA", "20 uA") sort numerically.
    let row_iins: Vec<&str> = layout2.slices[0]
        .iter()
        .step_by(3)
        .map(|&i| {
            non_ct[i as usize].swept[0]
                .value
                .as_option()
                .unwrap()
                .text
                .as_str()
        })
        .collect();
    assert_eq!(row_iins, ["1 uA", "5 uA", "10 uA", "20 uA"]);

    // Two swept axes: non-numeric values stay in first-seen order, numeric ones sort.
    let mut swept2 = Vec::new();
    for mode in ["low", "mid", "high"] {
        for n in ["2", "10", "1"] {
            swept2.push(proto_condition(
                "tt",
                27.0,
                1.0,
                &[("mode", mode), ("n", n)],
            ));
        }
    }
    let layout3 = crate::curves::grid_layout(&swept2).expect("swept x swept");
    assert_eq!(layout3.rows, "swept:mode");
    assert_eq!(layout3.cols, "swept:n");
    let first_row_ns: Vec<&str> = layout3.slices[0][..3]
        .iter()
        .map(|&i| {
            swept2[i as usize].swept[1]
                .value
                .as_option()
                .unwrap()
                .text
                .as_str()
        })
        .collect();
    assert_eq!(first_row_ns, ["1", "2", "10"]);

    // Incomplete product, single axis, or duplicate condition is no grid.
    assert!(crate::curves::grid_layout(&conds[..conds.len() - 1]).is_none());
    assert!(
        crate::curves::grid_layout(&[
            proto_condition("tt", 27.0, 1.0, &[]),
            proto_condition("ss", 27.0, 1.0, &[]),
        ])
        .is_none()
    );
    let mut dup = vec![
        proto_condition("tt", -40.0, 1.0, &[]),
        proto_condition("tt", 125.0, 1.0, &[]),
        proto_condition("ss", -40.0, 1.0, &[]),
        proto_condition("ss", 125.0, 1.0, &[]),
    ];
    dup.push(dup[0].clone());
    assert!(crate::curves::grid_layout(&dup).is_none());
}

#[test]
fn kept_conditions_keeps_every_slice_worst_matching_ties_unmeasured_and_unranked() {
    // 2 corners (ss listed before tt to test row-major CORNERS tie-break!)
    // × 2 temperatures (125 before -40) × 3 supplies × 2 common_mode = 24 conditions,
    // giving 6 slices of 4 cells each.
    let mut conds = Vec::new();
    for corner in ["ss", "tt"] {
        for temp in [125.0, -40.0] {
            for supply in [0.9, 1.0, 1.1] {
                for cm in ["0.5", "0.8"] {
                    conds.push(proto_condition(corner, temp, supply, &[("cm", cm)]));
                }
            }
        }
    }
    let idx = |corner: &str, temp: f64, supply: f64, cm: &str| -> u32 {
        conds
            .iter()
            .position(|c| {
                c.corner == corner
                    && c.temperature_c == temp
                    && c.supply_scale == supply
                    && c.swept[0].value.as_option().unwrap().text == cm
            })
            .unwrap() as u32
    };

    // Assign ranks so each of the 6 slices exercises a distinct edge case:
    // - (0.9, 0.5): overall worst at (ss, 125) rank 1
    // - (0.9, 0.8): worst at (ss, 125) rank 2 (axis worst for cm=0.8)
    // - (1.0, 0.5): slice worst at (ss, 125) rank 5 — NOT an axis worst
    //   (supply=1.0 worst is (1.0, 0.8) rank 3; cm=0.5 worst is (0.9, 0.5) rank 1)!
    // - (1.0, 0.8): worst at (ss, 125) rank 3 (axis worst for supply=1.0)
    // - (1.1, 0.5): TIE at rank 6 between (ss, 125) [lower raw cond idx!] and
    //   (tt, -40) [earlier in row-major CORNERS×temp display order!].
    //   The triangle (`worstAmong`) picks (tt, -40), so kept_conditions must pick (tt, -40)!
    // - (1.1, 0.8): (ss, 125) is UNMEASURED, so worst measured cell is (ss, -40) rank 4
    //   (axis worst for supply=1.1); all other cells have higher rank.
    let mut cells: Vec<crate::proto::Cell> = (0..conds.len())
        .map(|i| crate::proto::Cell {
            condition: i as u32,
            measured: true,
            rank: 100 + i as u32,
            ..Default::default()
        })
        .collect();
    let set_rank = |cells: &mut [crate::proto::Cell], c: u32, rank: u32| {
        cells[c as usize].rank = rank;
    };
    let s09_05 = idx("ss", 125.0, 0.9, "0.5");
    let s09_08 = idx("ss", 125.0, 0.9, "0.8");
    let s10_05 = idx("ss", 125.0, 1.0, "0.5");
    let s10_08 = idx("ss", 125.0, 1.0, "0.8");
    let tie_raw_earlier = idx("ss", 125.0, 1.1, "0.5");
    let tie_row_major_first = idx("tt", -40.0, 1.1, "0.5");
    assert!(
        tie_raw_earlier < tie_row_major_first,
        "test requires raw index order to differ from row-major display order"
    );
    let unmeasured_cell = idx("ss", 125.0, 1.1, "0.8");
    let s11_08_measured = idx("ss", -40.0, 1.1, "0.8");
    set_rank(&mut cells, s09_05, 1);
    set_rank(&mut cells, s09_08, 2);
    set_rank(&mut cells, s10_08, 3);
    set_rank(&mut cells, s11_08_measured, 4);
    set_rank(&mut cells, s10_05, 5);
    set_rank(&mut cells, tie_raw_earlier, 6);
    set_rank(&mut cells, tie_row_major_first, 6);
    cells[unmeasured_cell as usize].measured = false;
    cells[unmeasured_cell as usize].rank = 0;

    let line = crate::proto::Line {
        worst: s09_05 as i32,
        cells: cells.clone(),
        ..Default::default()
    };
    let kept = crate::curves::kept_conditions(&conds, &line, None);
    for expected in [
        s09_05,
        s09_08,
        s10_05,
        s10_08,
        tie_row_major_first,
        s11_08_measured,
    ] {
        assert!(
            kept.contains(&expected),
            "missing slice worst {expected}: {kept:?}"
        );
    }
    // The raw-earlier tied cell is neither row-major first nor an axis worst,
    // and the unmeasured cell is never kept as a slice worst.
    assert!(!kept.contains(&tie_raw_earlier), "{kept:?}");
    assert!(!kept.contains(&unmeasured_cell), "{kept:?}");

    // All-unmeasured slice adds nothing; unranked line (rank == 0, e.g. mixed
    // quantities) adds no slice worsts at all.
    let unranked = crate::proto::Line {
        worst: -1,
        cells: cells
            .into_iter()
            .map(|mut c| {
                c.rank = 0;
                c
            })
            .collect(),
        ..Default::default()
    };
    assert!(crate::curves::kept_conditions(&conds, &unranked, None).is_empty());
    assert!(crate::curves::budget_rule().contains("the worst of every grid slice"));
}

#[test]
fn budgeted_check_keeps_every_slice_worsts_figure_and_embeds_grid_axes() {
    use buffa::MessageField;
    use measurement_rust_proto::ledare::{
        Condition as Recorded, Limit, Measurement, NamedQuantity, limit,
    };
    use spec_fixtures::protocol::{Response, Responses, response::Outcome};
    use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

    const SPEC: &str = r#"
grid = (
    corners("tt", "ss") * temperatures(-40, 125) * supplies(0.9, 1.0, 1.1)
    * sweep("common_mode", q("0.5 1"), q("0.8 1"))
)

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            conditions = grid,
            measures = [gain := bench().gain],
            expect = [at_least(amplitude_db(gain.gain), r().min_gain, label = "gain")],
        ),
    },
)
"#;
    // Build measurements for all 24 conditions (tt/ss × -40/125 × 0.9/1.0/1.1 × 0.5/0.8).
    // At ss, 125 °C the 6 slices have distinct worst gains:
    // (0.9,0.5)=30.1, (0.9,0.8)=30.2, (1.0,0.5)=30.4, (1.0,0.8)=30.3,
    // (1.1,0.5)=30.6, (1.1,0.8)=30.5 — so (1.0,0.5) [cond 20] and (1.1,0.5) [cond 22]
    // are slice worsts that are NOT axis worsts.
    let mut measurements = Vec::new();
    let mut i = 0u32;
    for corner in ["tt", "ss"] {
        for temp in [-40.0, 125.0] {
            for supply in [0.9, 1.0, 1.1] {
                for cm in [0.5, 0.8] {
                    let value = match (
                        corner,
                        temp as i32,
                        (supply * 10.0) as i32,
                        (cm * 10.0) as i32,
                    ) {
                        ("ss", 125, 9, 5) => 30.1,
                        ("ss", 125, 9, 8) => 30.2,
                        ("ss", 125, 10, 8) => 30.3,
                        ("ss", 125, 10, 5) => 30.4,
                        ("ss", 125, 11, 8) => 30.5,
                        ("ss", 125, 11, 5) => 30.6,
                        ("tt", 125, 9, 5) => 32.0,
                        ("ss", -40, 9, 5) => 32.0,
                        _ => 35.0 + 0.1 * f64::from(i),
                    };
                    let margin = value - 30.0;
                    measurements.push(Measurement {
                        test: "test_response".into(),
                        label: "gain".into(),
                        condition: MessageField::some(Recorded {
                            corner: corner.into(),
                            temperature: MessageField::some(crate::testing::q(temp, "degC")),
                            vdd: MessageField::some(crate::testing::q(1.8 * supply, "V")),
                            swept: vec![NamedQuantity {
                                name: "common_mode".into(),
                                quantity: MessageField::some(crate::testing::q(cm, "1")),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        value,
                        unit: "dB".into(),
                        limit: MessageField::some(Limit {
                            kind: Some(limit::Kind::AtLeast(30.0)),
                            ..Default::default()
                        }),
                        passed: true,
                        margin,
                        no_relative_margin: true,
                        quantity: true,
                        ..Default::default()
                    });
                    i += 1;
                }
            }
        }
    }
    let worst = measurements
        .iter()
        .min_by(|a, b| a.margin.total_cmp(&b.margin))
        .unwrap()
        .clone();
    let report = SpecReport {
        block: "amp".into(),
        pdk: "test".into(),
        netlist: buffa::EnumValue::from(crate::testing::Netlist::SCHEMATIC),
        module: "amp_0".into(),
        measurements: measurements.clone(),
        expectations: vec![ExpectationSummary {
            test: "test_response".into(),
            label: "gain".into(),
            passed: true,
            evaluations: measurements.len() as i32,
            worst: MessageField::some(worst),
            ..Default::default()
        }],
        ..Default::default()
    };

    let pool = pool_of(
        "curves_slice_worsts",
        (0..24u32)
            .map(|c| {
                tran_call(
                    &format!("response/{c}/gain/0"),
                    &format!("s{c}"),
                    transient(20, f64::from(c + 1)),
                )
            })
            .collect(),
    );
    let make_figure = |caption: String| crate::figures::Figure {
        caption,
        panels: vec![crate::figures::Panel {
            x: MessageField::some(crate::figures::Axis {
                label: "time".into(),
                unit: "s".into(),
                ..Default::default()
            }),
            y: MessageField::some(crate::figures::Axis {
                label: "v(out)".into(),
                unit: "V".into(),
                ..Default::default()
            }),
            curves: vec![crate::figures::Curve {
                name: "v(out)".into(),
                x: vec![0.0, 1e-9],
                y: vec![0.0, 1.0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let figures = Responses {
        responses: (0..24u32)
            .map(|c| Response {
                id: format!("response/{c}/gain/0"),
                outcome: Some(Outcome::Figure(Box::new(make_figure(if c == 18 {
                    "x".repeat(crate::curves::BUDGET + 1024)
                } else {
                    format!("figure {c}")
                })))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let check = crate::results::Check {
        reports: vec![report],
        extracted: Responses {
            responses: (0..24u32)
                .map(|c| Response {
                    id: format!("response/{c}/gain/0"),
                    outcome: Some(crate::testing::probe_result(2.5, 1.2, &[])),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec(),
        pool: Some(pool),
        figures: vec![figures.encode_to_vec()],
        block_under_test: None,
    };

    let view = crate::testing::made_of(SPEC, Some(check), None).expect("view");
    let res = view.schematic.as_option().expect("schematic results");
    let cv = res.curves.as_option().expect("curves");
    assert!(cv.budgeted, "check must exceed budget");
    let kept_figs: BTreeSet<u32> = res.figures.iter().map(|f| f.condition).collect();
    // All 6 slice worsts (18..=23) keep their figures, including 20 and 22
    // which are not axis worsts; interior non-favoured cells (e.g. 0, 1) are dropped.
    for slice_worst in 18..=23 {
        assert!(
            kept_figs.contains(&slice_worst),
            "slice worst {slice_worst} must keep its figure: {kept_figs:?}"
        );
    }
    assert!(
        !kept_figs.contains(&0),
        "non-favoured cond 0 should be dropped"
    );
    assert!(
        kept_figs.len() < 24,
        "threshold must drop non-favoured conditions"
    );
    let dropped_conds: BTreeSet<u32> = cv.dropped.iter().map(|d| d.condition).collect();
    let expected_dropped: BTreeSet<u32> = (0..24u32).filter(|c| !kept_figs.contains(c)).collect();
    assert_eq!(dropped_conds, expected_dropped);

    // The page JSON embeds the Rust-decided grid axes on `tests.response` and
    // the exact trimmed calls in `cv.dr`.
    let mut json = String::new();
    crate::results_html::json(&view, &mut json, false);
    assert!(
        json.contains("\"g\":[\"corner\",\"temperature\"]"),
        "page JSON must embed grid axes from Rust"
    );
    assert!(json.contains("\"dr\":{\"response/gain\":["), "{json}");
}

#[test]
fn omitted_calls_check_headers_only_and_still_respect_used_budget() {
    let one_pt = plot("tran", &[("time", vec![0.0]), ("v(out)", vec![1.0])]);
    let pool = pool_of(
        "curves_omitted",
        vec![
            tran_call("t/0/m/0", "combined", transient(50, 1.0)),
            called(
                "t/1/m/0",
                vec![stages_testing::op()],
                named("combined", vec![point(&[("v(out)", 0.9)])]),
            ),
            tran_call("t/2/m/0", "single_swept", transient(50, 2.0)),
            tran_call("t/3/m/0", "single_one", one_pt),
        ],
    );
    let calls: Vec<Call> = (0..4).map(|i| call("t", i, "m")).collect();
    let first = BTreeSet::from([call("t", 0, "m")]);
    let omitted: BTreeSet<(String, u32, String)> = (0..4)
        .map(|i| ("t".to_string(), i, "m".to_string()))
        .collect();

    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let within =
        unsafe { crate::curves::read_with_omitted(&pool, &calls, &first, &omitted, 100, 10_000) };
    assert!(!within.budgeted);
    assert!(within.dropped.is_empty());
    assert!(within.axes.is_empty());
    let flags: Vec<(u32, bool, bool)> = within
        .calls
        .iter()
        .map(|c| (c.condition, c.analyses.is_empty(), c.omitted_analyses))
        .collect();
    // 0 (combined swept) and 2 (standalone swept) mark omitted_analyses;
    // 1 (op only) and 3 (1-point tran) do not.
    assert_eq!(
        flags,
        vec![
            (0, true, true),
            (1, true, false),
            (2, true, true),
            (3, true, false),
        ]
    );
    assert!(crate::curves::bytes(&within) > 0 && crate::curves::bytes(&within) < 100);

    // Even when every call's saved vectors are omitted, already-committed bytes
    // (`used`, e.g. figures + operating points) over `budget` still trim non-favoured calls;
    // omitted calls are not added to `curves.dropped` here (fill.rs records them only if
    // their figure is trimmed).
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let over = unsafe {
        crate::curves::read_with_omitted(&pool, &calls, &first, &omitted, 10_001, 10_000)
    };
    assert!(over.budgeted);
    assert_eq!(over.calls.len(), 1);
    assert_eq!(over.calls[0].condition, 0);
    assert!(over.dropped.is_empty());

    // When only call 0 is omitted and call 2 is not, overflowing `budget` records
    // call 2 in `dropped` via header-only `call_has_curves` (skipping OP-only call 1
    // and 1-point call 3).
    let partial_omitted = BTreeSet::from([("t".to_string(), 0, "m".to_string())]);
    let partial_over =
        // SAFETY: the test's own directories, which nothing else writes while it reads them.
        unsafe { crate::curves::read_with_omitted(&pool, &calls, &first, &partial_omitted, 10_001, 10_000) };
    assert!(partial_over.budgeted);
    let dropped_conds: Vec<u32> = partial_over.dropped.iter().map(|d| d.condition).collect();
    assert_eq!(dropped_conds, [2]);
}

#[test]
fn curves_budget_charges_embedded_json_and_base64_size() {
    let pool = pool_of(
        "curves_embedded_size",
        (0..8)
            .map(|i| {
                tran_call(
                    &format!("t/{i}/m/0"),
                    &format!("e{i}"),
                    transient(500 + i, 1.0 + 0.1 * i as f64),
                )
            })
            .collect(),
    );
    let calls: Vec<Call> = (0..8).map(|i| call("t", i, "m")).collect();
    let first = BTreeSet::from([call("t", 0, "m")]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let all = unsafe { read(&pool, &calls, &first, usize::MAX) };

    let binary_bytes: usize = all
        .calls
        .iter()
        .flat_map(|c| &c.analyses)
        .flat_map(|a| &a.series)
        .map(|s| match &s.values {
            Some(Values::F32(b)) => b.len(),
            Some(Values::Q16(q)) => q.values.len() + 16,
            _ => 8,
        })
        .sum::<usize>()
        + all.axes.iter().map(Vec::len).sum::<usize>();
    let estimated = crate::curves::bytes(&all);

    // Measure actual embedded `"cv":{...}` JSON length from `results_html::json`.
    let view = crate::proto::BenchView {
        schematic: buffa::MessageField::some(crate::proto::Results {
            curves: buffa::MessageField::some(all),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut rendered = String::new();
    crate::results_html::json(&view, &mut rendered, false);
    let cv_start = rendered.find(",\"cv\":{").expect("cv section in JSON");
    assert!(rendered.ends_with("}}"), "{rendered}");
    let embedded_cv_bytes = rendered.len() - 2 - cv_start;

    // Embedded JSON/base64 size is strictly larger than raw binary size (4/3
    // base64 expansion plus JSON keys/metadata) and matches `curves::bytes`
    // within the small fixed `"cv":{"axes":[],"calls":{}}` envelope.
    assert!(
        estimated > binary_bytes * 4 / 3,
        "estimated={estimated} should exceed 4/3 binary={binary_bytes}"
    );
    assert!(
        estimated.abs_diff(embedded_cv_bytes) <= 64,
        "estimated={estimated} vs actual embedded cv JSON={embedded_cv_bytes}"
    );

    // A budget strictly between raw binary bytes and embedded JSON bytes must
    // trigger trimming, proving `read` charges embedded size rather than raw
    // binary bytes.
    let mid_budget = (binary_bytes + estimated) / 2;
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let trimmed = unsafe { read(&pool, &calls, &first, mid_budget) };
    assert!(
        trimmed.budgeted,
        "mid_budget={mid_budget} (binary={binary_bytes}, embedded={estimated}) must trim"
    );
    assert_eq!(trimmed.calls.len(), 1);
    assert_eq!(trimmed.dropped.len(), 7);
}

/// The budget charges a reading's binding as the page writes it, its
/// series' key and its label both, JSON-escaped: the bytes that bindings add
/// to the estimate are the bytes that they add to the page's `cv`.
#[test]
fn curves_budget_charges_a_readings_binding_as_the_page_writes_it() {
    let reading = |label: &str, nodes: &[&str], weights: &[f64]| crate::proto::ReadingCurve {
        vector: label.to_string(),
        mean: format!("mean of {} points", nodes.len()),
        nodes: nodes.iter().map(|node| node.to_string()).collect(),
        weights: weights.to_vec(),
        series: format!("mean:{label}"),
        ..Default::default()
    };
    let curves_of = |readings: Vec<crate::proto::ReadingCurve>| crate::proto::Curves {
        // The analysis's sweep, of no point.
        axes: vec![Vec::new()],
        calls: vec![crate::proto::CallCurves {
            test: "t".to_string(),
            measure: "m".to_string(),
            analyses: vec![crate::proto::AnalysisCurve {
                kind: "ac".to_string(),
                title: "AC analysis".to_string(),
                x_name: "frequency".to_string(),
                x_unit: "Hz".to_string(),
                readings,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    // The page's `cv`, as `results_html::json` embeds it.
    let embedded = |curves: crate::proto::Curves| {
        let view = crate::proto::BenchView {
            schematic: buffa::MessageField::some(crate::proto::Results {
                curves: buffa::MessageField::some(curves),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut rendered = String::new();
        crate::results_html::json(&view, &mut rendered, false);
        let cv_start = rendered.find(",\"cv\":{").expect("cv section in JSON");
        rendered.len() - cv_start
    };
    let bare = curves_of(Vec::new());
    // A label that JSON escapes, a bus's net's, and a node on the ground.
    let read = curves_of(vec![
        reading("v(DUT/M1.g)", &["v(DUT/g.t1)", ""], &[0.5, 0.5]),
        reading(r"v(DUT/X\[3\].q)", &[r"v(DUT/d\[3\])"], &[1.0]),
    ]);
    let estimated = crate::curves::bytes(&read) - crate::curves::bytes(&bare);
    assert_eq!(estimated, embedded(read) - embedded(bare));
}

/// Step 6 gate case 11: a real mismatch condition (`condition.mismatch == true`)
/// is skipped at the view's selection step (`Reader::shown`), before opening
/// its session, for curves, omitted/dropped budget accounting, and operating
/// points, while ordinary simulations in the same pool (or even the same
/// invocation's last stage) keep their curves and operating points.
#[test]
fn a_mismatch_condition_is_skipped_at_selection_for_curves_and_operating_points() {
    use buffa::MessageField;

    let root = directory("curves_mismatch_selection");
    let tran_only = vec![stages_testing::tran()];
    let planned_inputs = vec![
        (
            "t/0/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
        (
            "t/1/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
        (
            "t/2/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
        (
            "t/3/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
        (
            "t/3/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
        (
            "t/4/m/0",
            compile::Fixture::default(),
            stages_testing::simulation(&tran_only, &[]),
        ),
    ];
    let mut stage_sims = simulations(&planned_inputs);
    // Simulations 1, 2, and 4 carry real mismatch conditions (`mismatch: true`
    // with Monte Carlo seeds); simulation 5 is a process-only Monte Carlo
    // control (`sample: 4, process: true, mismatch: false`), which must stay
    // visible so selection is pinned to `condition.mismatch` rather than
    // `sample > 0`; simulations 0 and 3 are ordinary.
    for (idx, seed) in [(1usize, 1u32), (2, 2), (4, 3)] {
        stage_sims.simulations[idx].condition = MessageField::some(compile::Condition {
            corner: "tt".to_string(),
            sample: seed,
            mismatch: true,
            ..Default::default()
        });
    }
    stage_sims.simulations[5].condition = MessageField::some(compile::Condition {
        corner: "tt".to_string(),
        sample: 4,
        process: true,
        mismatch: false,
        ..Default::default()
    });
    let with_capture = |name: &str, set: Option<&str>, seed: u32, plot: Plot, vout: f64| Session {
        set: set.map(str::to_string),
        seed,
        capture: Some(point(&[("v(out)", vout)])),
        devices: vec![Devices {
            name: format!("{name}_devices"),
            solved: true,
            ..Default::default()
        }],
        ..named(name, vec![plot])
    };
    let mut stages = stages_testing::Pool::new(&root);
    stages.stage(
        stage_sims,
        vec![
            with_capture("ord0", None, 0, transient(10, 1.0), 0.5),
            with_capture("mm1", Some("mismatch"), 1, transient(10, 2.0), 0.2),
            with_capture("mm2_missing", Some("mismatch"), 2, transient(10, 3.0), 0.3),
            with_capture("ord3", None, 0, transient(10, 4.0), 0.8),
            with_capture("mm4", Some("mismatch"), 3, transient(10, 9.0), 0.1),
            with_capture("proc5", None, 4, transient(10, 5.0), 0.6),
        ],
    );
    // Remove `mm2_missing`'s directory on disk: because selection skips mismatch
    // conditions before touching the session, neither curves nor op may report
    // a missing-session error for it.
    std::fs::remove_dir_all(stages.directory("mismatch", 0).join("mm2_missing"))
        .expect("remove missing mismatch session");
    for idx in 0..6 {
        stages.compiled_mut()[0].bindings[idx] = index_rust_proto::ledare::sim::Bindings {
            nets: vec![stages_testing::bound(&["out"], &["out"])],
            ..Default::default()
        };
    }

    let plan = Preparation {
        invocations: vec![
            PreparedInvocation {
                id: "t/0/m/0".to_string(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![0],
                    ..Default::default()
                }],
                ..Default::default()
            },
            PreparedInvocation {
                id: "t/1/m/0".to_string(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![1],
                    ..Default::default()
                }],
                ..Default::default()
            },
            PreparedInvocation {
                id: "t/2/m/0".to_string(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![2],
                    ..Default::default()
                }],
                ..Default::default()
            },
            PreparedInvocation {
                id: "t/3/m/0".to_string(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![3, 4],
                    ..Default::default()
                }],
                ..Default::default()
            },
            PreparedInvocation {
                id: "t/4/m/0".to_string(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![5],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (compiled, simulations_files, results) = stages.files();
    let pool = Pool {
        plan: plan.encode_to_vec(),
        compiled,
        simulations: simulations_files,
        results,
        compile_inputs: Vec::new(),
    };

    // 1. Direct check of the selection step (`Reader::shown`).
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let reader = unsafe { crate::curves::Reader::new(&pool) }.expect("reader");
    let shown_positions = |inv: usize| -> Vec<u32> {
        reader
            .shown(&plan.invocations[inv])
            .expect("shown")
            .iter()
            .map(|s| s.position)
            .collect()
    };
    assert_eq!(shown_positions(0), [0]);
    assert!(shown_positions(1).is_empty());
    assert!(shown_positions(2).is_empty());
    assert_eq!(shown_positions(3), [3]);
    assert_eq!(shown_positions(4), [5]);
    drop(reader);

    let calls = vec![
        call("t", 0, "m"),
        call("t", 1, "m"),
        call("t", 2, "m"),
        call("t", 3, "m"),
        call("t", 4, "m"),
    ];

    // 2. Curves: ordinary calls and the process-only MC control keep their
    //    curves; mismatch calls are skipped with no analyses and no error
    //    (even when their session is absent); the mixed call keeps only its
    //    ordinary simulation's curve.
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &calls, &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.note, "");
    assert_eq!(found.calls.len(), 5);
    assert_eq!(found.calls[0].analyses.len(), 1);
    assert_eq!(found.calls[0].error, "");
    assert!(found.calls[1].analyses.is_empty());
    assert_eq!(found.calls[1].error, "");
    assert!(found.calls[2].analyses.is_empty());
    assert_eq!(found.calls[2].error, "");
    assert_eq!(found.calls[3].analyses.len(), 1);
    assert_eq!(found.calls[3].error, "");
    assert_eq!(found.calls[4].analyses.len(), 1);
    assert_eq!(found.calls[4].error, "");
    let last_point = |c: usize| match &found.calls[c].analyses[0].series[0].values {
        Some(Values::Q16(q)) => {
            let bytes = &q.values;
            let raw = u16::from_le_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]);
            q.low + (q.high - q.low) * f64::from(raw) / 65535.0
        }
        other => panic!("{other:?}"),
    };
    assert!((last_point(0) - 0.9).abs() < 1e-3, "{}", last_point(0));
    assert!((last_point(3) - 3.6).abs() < 1e-3, "{}", last_point(3));
    assert!((last_point(4) - 4.5).abs() < 1e-3, "{}", last_point(4));

    // 3. Budget and omitted accounting: mismatch calls are never marked
    //    `omitted_analyses` or recorded in `dropped`, because `call_has_curves`
    //    skips them at selection; the process-only MC control is marked/dropped
    //    like an ordinary swept call.
    let omitted = BTreeSet::from([
        ("t".to_string(), 1, "m".to_string()),
        ("t".to_string(), 2, "m".to_string()),
        ("t".to_string(), 4, "m".to_string()),
    ]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let within_omitted = unsafe {
        crate::curves::read_with_omitted(
            &pool,
            &calls,
            &BTreeSet::from([call("t", 0, "m")]),
            &omitted,
            0,
            usize::MAX,
        )
    };
    let omitted_flags: Vec<(u32, bool)> = within_omitted
        .calls
        .iter()
        .map(|c| (c.condition, c.omitted_analyses))
        .collect();
    assert_eq!(
        omitted_flags,
        vec![(0, false), (1, false), (2, false), (3, false), (4, true)]
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let budgeted = unsafe {
        crate::curves::read_with_omitted(
            &pool,
            &calls,
            &BTreeSet::from([call("t", 0, "m")]),
            &BTreeSet::new(),
            0,
            0,
        )
    };
    let dropped_conds: Vec<u32> = budgeted.dropped.iter().map(|d| d.condition).collect();
    assert_eq!(dropped_conds, [3, 4]);

    // 4. Operating points: mismatch calls skip their sessions (no missing-session
    //    error on call 2), the mixed call reads only its ordinary capture, and
    //    the process-only MC control keeps its operating point.
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let ops = unsafe { crate::op::read(&pool, &calls, &BTreeSet::new(), usize::MAX, &|_| None) };
    assert_eq!(ops.note, "");
    assert_eq!(ops.calls.len(), 5);
    assert_eq!(ops.calls[0].error, "");
    assert_eq!(
        ops.snapshots[ops.calls[0].snapshot as usize].volts,
        vec![0.5]
    );
    assert_eq!(ops.calls[1].snapshot, -1);
    assert_eq!(
        ops.calls[1].error,
        "its simulations kept no operating point"
    );
    assert_eq!(ops.calls[2].snapshot, -1);
    assert_eq!(
        ops.calls[2].error,
        "its simulations kept no operating point"
    );
    assert_eq!(ops.calls[3].error, "");
    assert_eq!(
        ops.snapshots[ops.calls[3].snapshot as usize].volts,
        vec![0.8]
    );
    assert_eq!(ops.calls[4].error, "");
    assert_eq!(
        ops.snapshots[ops.calls[4].snapshot as usize].volts,
        vec![0.6]
    );
}

#[test]
fn curves_calls_links_measures_read_through_derived_values() {
    const DERIVED_SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            derived = [
                base := gain.gain,
                shifted := base + q("1 V/V"),
            ],
            expect = [at_least(amplitude_db(shifted), r().min_gain, label = "gain")],
        ),
    },
)
"#;
    let view = crate::testing::made_of(DERIVED_SPEC, None, None).expect("view builds");
    let line = crate::proto::Line {
        test: "response".to_string(),
        label: "gain".to_string(),
        expectation: "gain".to_string(),
        worst: 1,
        ..Default::default()
    };
    let (all, first) = crate::curves::calls(&view, &[line], &[]);
    let named: Vec<String> = all.iter().map(Call::id).collect();
    assert_eq!(named, ["response/0/gain/0", "response/1/gain/0"]);
    assert!(first.contains(&call("response", 1, "gain")));
}

/// A call whose simulation failed, as its session records it, gives its
/// error in place of its curves, in ngspice's words, whatever its plot
/// stored; a call that ran beside it in its session, which completed, gives
/// its curves (proposals/done/looks.md, "What reads it").
#[test]
fn a_failed_call_gives_its_error_in_place_of_its_curves() {
    let aborted = "doAnalyses: TRAN:  Timestep too small; time = 3e-09";
    let mut failing = tran_call("t/1/m/0", "shared", transient(4, 2.0));
    failing.session.failed = vec![stages_testing::Failing::aborted(0, aborted)];
    let pool = pool_of(
        "curves_failed",
        vec![tran_call("t/0/m/0", "shared", transient(10, 1.0)), failing],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe {
        read(
            &pool,
            &[call("t", 0, "m"), call("t", 1, "m")],
            &BTreeSet::new(),
            usize::MAX,
        )
    };
    assert_eq!(found.calls[0].error, "");
    assert_eq!(found.calls[0].analyses.len(), 1);
    assert_eq!(found.calls[1].error, format!("session shared: {aborted}"));
    assert!(found.calls[1].analyses.is_empty());
}

/// A simulation's reading of a voltage at a terminal or a port
/// (proposals/done/names_and_terminals.md, step 5), which the stage's testing
/// pool binds to its path's node `<pin>.0` and the ground, each of weight 1/2:
/// its call's curves hold its own series, the weighted mean of its nodes, under
/// its key, `mean:` and its path's label, beside the plot's, and its
/// binding, the label, the key, the mean in words and each node's label, the
/// ground's empty, with its weight.
#[test]
fn a_readings_curve_is_the_weighted_mean_of_its_nodes_beside_its_binding() {
    let times: Vec<f64> = (0..4).map(|i| f64::from(i) * 1e-9).collect();
    let node = vec![0.2, 0.4, 0.8, 1.6];
    let pool = pool_of(
        "curves_reading",
        vec![Planned {
            readings: vec!["DUT/M1.g".to_string()],
            ..tran_call(
                "t/0/m/0",
                "read",
                plot(
                    "tran",
                    &[
                        ("time", times),
                        ("v(out)", vec![1.0; 4]),
                        ("v(DUT/M1.g.0)", node.clone()),
                    ],
                ),
            )
        }],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { read(&pool, &[call("t", 0, "m")], &BTreeSet::new(), usize::MAX) };
    assert_eq!(found.calls[0].error, "");
    let analysis = &found.calls[0].analyses[0];
    let vectors: Vec<&str> = analysis.series.iter().map(|s| s.vector.as_str()).collect();
    assert_eq!(vectors, ["v(out)", "v(DUT/M1.g.0)", "mean:v(DUT/M1.g)"]);
    let mean = match &analysis.series[2].values {
        Some(Values::Q16(q)) => (q.low, q.high),
        other => panic!("{other:?}"),
    };
    // Half the node's, the ground's half 0 V.
    assert_eq!(mean, (0.1, 0.8));
    assert_eq!(analysis.readings.len(), 1);
    let reading = &analysis.readings[0];
    assert_eq!(reading.vector, "v(DUT/M1.g)");
    assert_eq!(reading.series, "mean:v(DUT/M1.g)");
    assert_eq!(reading.mean, "mean of 2 fingers");
    assert_eq!(reading.nodes, ["v(DUT/M1.g.0)", ""]);
    assert_eq!(reading.weights, [0.5, 0.5]);
}

/// A saved node whose label is a reading's, `v(DUT/M1.d)`, as an extraction
/// keeps a dotted name on one piece of a split net, and the reading's own
/// series are apart: the saved one under its label, the reading's under its
/// key, `mean:v(DUT/M1.d)`, each of its own values.
#[test]
fn a_saved_node_of_a_readings_label_doesnt_shadow_its_series() {
    let path = base("curves_shadowed_reading.arrow");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("made");
    Plot::complex(
        "ac",
        &[
            ("frequency", &[(1.0, 0.0), (10.0, 0.0)]),
            ("v(DUT/M1.d)", &[(1.0, 0.0), (1.0, 0.0)]),
            ("v(DUT/M1.d.t1)", &[(0.0, 1.0), (0.0, 1.0)]),
        ],
    )
    .write(&path);
    // SAFETY: the test's own file, which nothing else writes while it reads it.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("a plot");
    let analysis = compile::Analysis {
        kind: Some(stages_testing::ac()),
        ..Default::default()
    };
    let read = super::Read {
        vector: "v(DUT/M1.d)".to_string(),
        mean: "mean of 2 points".to_string(),
        terms: vec![
            (Some("v(DUT/M1.d)".to_string()), 0.5),
            (Some("v(DUT/M1.d.t1)".to_string()), 0.5),
        ],
    };
    let curves =
        super::curves_of(&analysis, &plot, &mut super::Axes::default(), &[read]).expect("curves");
    let keys: Vec<(&str, &str)> = (curves[0].series.iter())
        .map(|s| (s.vector.as_str(), s.part.as_str()))
        .collect();
    assert_eq!(
        keys,
        [
            ("v(DUT/M1.d)", "db"),
            ("v(DUT/M1.d)", "phase"),
            ("v(DUT/M1.d.t1)", "db"),
            ("v(DUT/M1.d.t1)", "phase"),
            ("mean:v(DUT/M1.d)", "db"),
            ("mean:v(DUT/M1.d)", "phase"),
        ]
    );
    let values = |key: &str, part: &str| {
        (curves[0].series.iter())
            .find(|s| s.vector == key && s.part == part)
            .map(|s| s.values.clone())
            .expect("a series")
    };
    assert_ne!(
        values("v(DUT/M1.d)", "db"),
        values("mean:v(DUT/M1.d)", "db")
    );
    assert_eq!(curves[0].readings[0].vector, "v(DUT/M1.d)");
    assert_eq!(curves[0].readings[0].series, "mean:v(DUT/M1.d)");
}

/// A reading of a saved node of weight 0 beside the ground's whole weight,
/// as a pin's point at a segment's end has one, is the ground's alone in an
/// AC analysis, magnitude and phase: the node of weight 0 adds nothing, not
/// even a -0.0 of its negative values, whose phase would read 180°; its
/// binding keeps both nodes and their weights.
#[test]
fn a_node_of_weight_0_adds_nothing_to_a_readings_ac_curve() {
    let path = base("curves_weightless_reading.arrow");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("made");
    Plot::complex(
        "ac",
        &[
            (
                "frequency",
                &[(1.0, 0.0), (10.0, 0.0), (100.0, 0.0), (1000.0, 0.0)],
            ),
            (
                "v(out)",
                &[(1.0, 0.0), (-1.0, 0.0), (-0.5, 0.0), (0.2, 0.0)],
            ),
        ],
    )
    .write(&path);
    // SAFETY: the test's own file, which nothing else writes while it reads it.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("a plot");
    let analysis = compile::Analysis {
        kind: Some(stages_testing::ac()),
        ..Default::default()
    };
    let curve = |terms: Vec<(Option<String>, f64)>| {
        let read = super::Read {
            vector: "v(DUT/X1.vss)".to_string(),
            mean: String::new(),
            terms,
        };
        super::curves_of(&analysis, &plot, &mut super::Axes::default(), &[read])
            .expect("curves")
            .remove(0)
    };
    let weightless = curve(vec![(Some("v(out)".to_string()), 0.0), (None, 1.0)]);
    let ground = curve(vec![(None, 1.0)]);
    let reading = |curve: &crate::proto::AnalysisCurve| {
        (curve.series.iter())
            .filter(|s| s.vector == "mean:v(DUT/X1.vss)")
            .map(|s| (s.part.clone(), s.values.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(reading(&weightless).len(), 2);
    assert_eq!(reading(&weightless), reading(&ground));
    assert_eq!(weightless.readings[0].nodes, ["v(out)", ""]);
    assert_eq!(weightless.readings[0].weights, [0.0, 1.0]);
}

/// A reading whose nodes are all on the testbench's ground, as the
/// inverter's `MN.s` before layout, in an AC analysis: its series are the
/// magnitude and the phase of complex zeros, as any vector's of the plot,
/// so that the curve tab draws it as it draws them.
#[test]
fn a_reading_of_the_ground_alone_in_an_ac_plot_has_its_magnitude_and_phase() {
    let path = base("curves_ground_reading.arrow");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("made");
    Plot::complex(
        "ac",
        &[
            ("frequency", &[(1.0, 0.0), (10.0, 0.0), (100.0, 0.0)]),
            ("v(out)", &[(1.0, 0.0), (0.5, -0.5), (0.1, -0.2)]),
        ],
    )
    .write(&path);
    // SAFETY: the test's own file, which nothing else writes while it reads it.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("a plot");
    let analysis = compile::Analysis {
        kind: Some(stages_testing::ac()),
        ..Default::default()
    };
    let read = super::Read {
        vector: "v(DUT/MN.s)".to_string(),
        mean: String::new(),
        terms: vec![(None, 1.0)],
    };
    let curves =
        super::curves_of(&analysis, &plot, &mut super::Axes::default(), &[read]).expect("curves");
    let parts: Vec<(&str, &str, &str)> = (curves[0].series.iter())
        .map(|s| (s.vector.as_str(), s.unit.as_str(), s.part.as_str()))
        .collect();
    assert_eq!(
        parts,
        [
            ("v(out)", "dBV", "db"),
            ("v(out)", "°", "phase"),
            ("mean:v(DUT/MN.s)", "dBV", "db"),
            ("mean:v(DUT/MN.s)", "°", "phase"),
        ]
    );
    assert_eq!(curves[0].readings[0].nodes, [""]);
}
