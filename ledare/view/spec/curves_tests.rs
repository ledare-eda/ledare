//! The saved curves read for the page: calls, budget, the kept points.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use buffa::Message;
use preparation_rust_proto::ledare::spec::{
    CombinedSession, Preparation, PreparedInvocation, PreparedSession,
};
use session_rust_proto::ledare::sim::{SessionResult, Waveform};

use crate::curves::{Call, Pool, kept, read, summed};
use crate::proto::series::Values;

/// A raw plot of `variables`, each its values point by point.
fn raw(name: &str, flags: &str, variables: &[(&str, &str)], rows: &[Vec<f64>]) -> Vec<u8> {
    let mut out = format!(
        "Title: * test\nPlotname: {name}\nFlags: {flags}\nNo. Variables: {}\nNo. Points: {}\nVariables:\n",
        variables.len(),
        rows.len()
    );
    for (i, (variable, kind)) in variables.iter().enumerate() {
        out.push_str(&format!("\t{i}\t{variable}\t{kind}\n"));
    }
    out.push_str("Binary:\n");
    let mut bytes = out.into_bytes();
    for row in rows {
        for value in row {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// A transient of `points` points of v(out), a ramp with one spike.
fn transient(points: usize, scale: f64) -> Vec<u8> {
    let rows: Vec<Vec<f64>> = (0..points)
        .map(|i| {
            let t = i as f64 * 1e-9;
            let v = if i == points / 3 {
                5.0
            } else {
                scale * i as f64 / points as f64
            };
            vec![t, v]
        })
        .collect();
    raw(
        "Transient Analysis",
        "real",
        &[("time", "time"), ("v(out)", "voltage")],
        &rows,
    )
}

fn session(digest: &str, seed: u32) -> PreparedSession {
    PreparedSession {
        digest: digest.to_string(),
        seed,
        commands: vec!["tran 1n 1u".to_string()],
        plot_prefixes: vec!["transient".to_string()],
        ..Default::default()
    }
}

fn invocation(id: &str, sessions: Vec<PreparedSession>) -> PreparedInvocation {
    PreparedInvocation {
        id: id.to_string(),
        sessions,
        stages: 1,
        ..Default::default()
    }
}

/// A directory of the test's own for a pool's results.
fn directory(name: &str) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let found = base.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("a directory");
    found
}

fn write(directory: &Path, digest: &str, waveforms: Vec<(&str, Vec<u8>)>) {
    let result = SessionResult {
        request_digest: digest.to_string(),
        waveforms: waveforms
            .into_iter()
            .map(|(name, raw)| Waveform {
                name: name.to_string(),
                raw,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    std::fs::write(
        directory.join(format!("{digest}.binpb")),
        result.encode_to_vec(),
    )
    .expect("a result");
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
    let results = directory("curves_mapping");
    // Two calls ran in one session of several, each its outputs under
    // its member's prefix; a third alone, with the seed 2 that a Monte
    // Carlo sample's session has, its output named by that seed.
    write(
        &results,
        "whole",
        vec![
            ("m0_0_0.raw", transient(10, 1.0)),
            ("m1_0_0.raw", transient(10, 2.0)),
        ],
    );
    write(
        &results,
        "alone",
        vec![
            ("0_0.raw", transient(10, 9.0)),
            ("2_0.raw", transient(10, 3.0)),
        ],
    );
    let plan = Preparation {
        invocations: vec![
            invocation("t/0/m/0", vec![session("a", 0)]),
            invocation("t/1/m/0", vec![session("b", 0)]),
            invocation("t/2/m/0", vec![session("alone", 2)]),
        ],
        combined: vec![CombinedSession {
            digest: "whole".to_string(),
            members: vec!["a".to_string(), "b".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = Pool {
        plan: plan.encode_to_vec(),
        results: vec![results],
        requests: Vec::new(),
    };
    let calls = vec![call("t", 0, "m"), call("t", 1, "m"), call("t", 2, "m")];
    let found = read(&pool, &calls, &BTreeSet::new(), usize::MAX);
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
    // Their last points: 0.9 of 1, of 2 and of 3 V, the seed's output's.
    assert!((low(0) - 0.9).abs() < 1e-3, "{}", low(0));
    assert!((low(1) - 1.8).abs() < 1e-3, "{}", low(1));
    assert!((low(2) - 2.7).abs() < 1e-3, "{}", low(2));
    // The three share one abscissa.
    assert_eq!(found.axes.len(), 1);
    // A call that the plan doesn't hold says so.
    let missing = read(&pool, &[call("t", 9, "m")], &BTreeSet::new(), usize::MAX);
    assert_eq!(missing.calls[0].error, "the pool's plan has no such call");
}

#[test]
fn past_the_budget_only_the_kept_conditions_keep_curves() {
    let results = directory("curves_budget");
    let mut invocations = Vec::new();
    for i in 0..40 {
        let digest = format!("d{i}");
        write(
            &results,
            &digest,
            vec![("0_0.raw", transient(5000 + i, 1.0))],
        );
        invocations.push(invocation(&format!("t/{i}/m/0"), vec![session(&digest, 0)]));
    }
    let pool = Pool {
        plan: Preparation {
            invocations,
            ..Default::default()
        }
        .encode_to_vec(),
        results: vec![results],
        requests: Vec::new(),
    };
    let calls: Vec<Call> = (0..40).map(|i| call("t", i, "m")).collect();
    let first = BTreeSet::from([call("t", 3, "m"), call("t", 7, "m")]);
    // Every curve within a budget that holds them all, as the view's
    // own does a check of 40 conditions' transients.
    let all = read(&pool, &calls, &first, usize::MAX);
    assert_eq!(all.calls.len(), 40);
    assert!(all.calls.iter().all(|c| !c.analyses.is_empty()));
    let within = read(&pool, &calls, &first, crate::curves::BUDGET);
    assert!(!within.budgeted && within.calls.len() == 40);
    assert_eq!(crate::curves::BUDGET, 2 * 1024 * 1024);
    // A budget of about ten calls' curves: the first two alone, and why.
    let some = read(&pool, &calls, &first, 10 * 1800);
    let kept: Vec<u32> = some.calls.iter().map(|c| c.condition).collect();
    assert_eq!(kept, vec![3, 7]);
    assert!(some.budgeted);
    assert!(
        some.note
            .starts_with("Curves and figures are kept for some conditions")
    );
    assert!(!all.budgeted);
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

/// A session's result files, by its digest: each file's name and bytes.
type Files<'a> = Vec<(&'a str, Vec<(&'a str, Vec<u8>)>)>;

/// A pool of one call per session, each `(digest, command, plot prefix)`,
/// the results that `files` hold written to its own directory.
fn pool_of(name: &str, sessions: &[(&str, &str, &str)], files: Files) -> Pool {
    let results = directory(name);
    for (digest, waveforms) in files {
        write(&results, digest, waveforms);
    }
    let plan = Preparation {
        invocations: sessions
            .iter()
            .enumerate()
            .map(|(i, (digest, command, prefix))| {
                invocation(
                    &format!("t/{i}/m/0"),
                    vec![PreparedSession {
                        digest: (*digest).to_string(),
                        commands: vec![(*command).to_string()],
                        plot_prefixes: vec![(*prefix).to_string()],
                        ..Default::default()
                    }],
                )
            })
            .collect(),
        ..Default::default()
    };
    Pool {
        plan: plan.encode_to_vec(),
        results: vec![results],
        requests: Vec::new(),
    }
}

#[test]
fn a_missing_or_malformed_result_is_a_sentence_of_its_call_and_the_others_read() {
    let pool = pool_of(
        "curves_missing",
        &[
            ("good", "tran 1n 1u", "transient"),
            ("gone", "tran 1n 1u", "transient"),
            ("bad", "tran 1n 1u", "transient"),
        ],
        vec![("good", vec![("0_0.raw", transient(10, 1.0))])],
    );
    std::fs::write(
        std::path::Path::new(
            &std::env::var("TEST_TMPDIR")
                .unwrap_or_else(|_| std::env::temp_dir().display().to_string()),
        )
        .join("curves_missing/bad.binpb"),
        b"\xff\xff not a result",
    )
    .expect("a malformed result");
    let calls = [call("t", 0, "m"), call("t", 1, "m"), call("t", 2, "m")];
    let found = read(&pool, &calls, &BTreeSet::new(), usize::MAX);
    assert_eq!(found.calls[0].error, "");
    assert_eq!(found.calls[0].analyses.len(), 1);
    assert_eq!(found.calls[1].error, "the pool holds no result of gone");
    assert!(found.calls[1].analyses.is_empty());
    assert!(
        found.calls[2].error.contains("bad.binpb: "),
        "{}",
        found.calls[2].error
    );
    // A plan that doesn't decode: one sentence for all.
    let broken = Pool {
        plan: b"\xff\xff".to_vec(),
        results: Vec::new(),
        requests: Vec::new(),
    };
    assert!(
        read(&broken, &calls, &BTreeSet::new(), usize::MAX)
            .note
            .starts_with("The pool's plan doesn't decode: ")
    );
}

#[test]
fn each_analysis_kind_gives_its_curves_and_others_none() {
    // An AC plot of one complex vector whose phase goes past -180°.
    let mut ac = String::from("Title: * t\nPlotname: AC Analysis\nFlags: complex\nNo. Variables: 2\nNo. Points: 3\nVariables:\n\t0\tfrequency\tfrequency\n\t1\tv(out)\tvoltage\nBinary:\n").into_bytes();
    for (f, (re, im)) in [
        (1.0, (10.0, 0.0)),
        (10.0, (-1.0, 0.1)),
        (100.0, (-0.1, -0.01)),
    ] {
        for v in [f, 0.0, re, im] {
            ac.extend_from_slice(&f64::to_le_bytes(v));
        }
    }
    let dc = raw(
        "DC transfer characteristic",
        "real",
        &[("v-sweep", "voltage"), ("v(out)", "voltage")],
        &[vec![0.0, 0.1], vec![0.5, 0.9], vec![1.0, 1.7]],
    );
    let noise = raw(
        "Noise Spectral Density Curves",
        "real",
        &[("frequency", "frequency"), ("onoise_spectrum", "voltage")],
        &[vec![1.0, 1e-8], vec![10.0, 1e-8], vec![100.0, 1e-8]],
    );
    let op = raw(
        "Operating Point",
        "real",
        &[("v(out)", "voltage"), ("v(in)", "voltage")],
        &[vec![0.9, 0.5]],
    );
    let one = raw(
        "Transient Analysis",
        "real",
        &[("time", "time"), ("v(out)", "voltage")],
        &[vec![0.0, 1.0]],
    );
    let pool = pool_of(
        "curves_kinds",
        &[
            ("ac", "ac dec 10 1 100", "ac analysis"),
            ("dc", "dc VIN 0 1 0.5", "dc transfer"),
            (
                "noise",
                "noise v(out) VIN dec 10 1 100",
                "noise spectral density",
            ),
            ("op", "op", "operating point"),
            ("one", "tran 1n 1n", "transient"),
        ],
        vec![
            ("ac", vec![("0_0.raw", ac)]),
            ("dc", vec![("0_0.raw", dc)]),
            ("noise", vec![("0_0.raw", noise)]),
            ("op", vec![("0_0.raw", op)]),
            ("one", vec![("0_0.raw", one)]),
        ],
    );
    let calls: Vec<Call> = (0..5).map(|i| call("t", i, "m")).collect();
    let found = read(&pool, &calls, &BTreeSet::new(), usize::MAX);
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
}

#[test]
fn a_views_check_reads_its_pools_curves_of_each_lines_calls() {
    // The test's view, its check before layout with a pool whose plan runs
    // `response`'s four calls, each a transient of its own scale.
    let results = directory("curves_view");
    for i in 0..4 {
        write(
            &results,
            &format!("r{i}"),
            vec![("0_0.raw", transient(20, f64::from(i + 1)))],
        );
    }
    let plan = Preparation {
        invocations: (0..4)
            .map(|i| {
                invocation(
                    &format!("response/{i}/gain/0"),
                    vec![session(&format!("r{i}"), 0)],
                )
            })
            .collect(),
        ..Default::default()
    };
    let mut check = crate::testing::check(
        crate::testing::Netlist::SCHEMATIC,
        "amp_0",
        [34.0, 31.0, 33.0],
    );
    check.pool = Some(Pool {
        plan: plan.encode_to_vec(),
        results: vec![results],
        requests: Vec::new(),
    });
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
