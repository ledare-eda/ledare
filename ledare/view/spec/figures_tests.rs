//! The types' figures in the page's data.

use buffa::{EnumValue, Message, MessageField};
use figure_rust_proto::ledare::measurements::{
    Axis, Curve, CurveKind, FieldPlace, Figure, Marker, OpenRange, Panel, Side,
};
use spec_fixtures::protocol::response::Outcome;
use spec_fixtures::protocol::{Response, Responses};

use crate::figures::{along, thinned, thinned_with_open};
use crate::testing::{Netlist, check, made_with};
use crate::{html, proto};

/// The figure of response/gain's call at condition `i`: its gain in dB
/// against frequency, the gain's field on its y axis.
fn figure(i: u32) -> Figure {
    let axis = |label: &str, unit: &str, log: bool| {
        MessageField::some(Axis {
            label: label.to_string(),
            unit: unit.to_string(),
            log,
            ..Default::default()
        })
    };
    Figure {
        panels: vec![Panel {
            x: axis("frequency", "Hz", true),
            y: axis("gain", "dB", false),
            curves: vec![Curve {
                name: "gain".to_string(),
                x: vec![1.0, 10.0, 100.0],
                y: vec![34.0 - f64::from(i), 20.0, 0.0],
                ..Default::default()
            }],
            markers: vec![Marker {
                x: 1.0,
                y: 34.0 - f64::from(i),
                label: "gain".to_string(),
                field: "gain".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        caption: "gain is the gain at the lowest frequency.".to_string(),
        fields: vec![FieldPlace {
            field: "gain".to_string(),
            panel: 0,
            axis: EnumValue::from(Side::Y),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn checked() -> proto::BenchView {
    let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
    let responses = Responses {
        responses: (0..3)
            .map(|i| Response {
                id: format!("response/{i}/gain/0"),
                outcome: Some(Outcome::Figure(Box::new(figure(i)))),
                ..Default::default()
            })
            .chain([Response {
                id: "response/3/gain/0".to_string(),
                outcome: Some(Outcome::Error("Traceback\nValueError: no gain".to_string())),
                ..Default::default()
            }])
            .collect(),
        ..Default::default()
    };
    found.figures = vec![responses.encode_to_vec()];
    made_with(Some(found), None)
}

#[test]
fn a_calls_figure_is_its_types_by_its_test_condition_and_measure() {
    let view = checked();
    let figures = &view.schematic.as_option().expect("results").figures;
    assert_eq!(figures.len(), 4);
    assert_eq!(
        (
            figures[1].test.as_str(),
            figures[1].condition,
            figures[1].measure.as_str()
        ),
        ("response", 1, "gain")
    );
    assert_eq!(figures[1].figure.as_option(), Some(&figure(1)));
    assert_eq!(figures[3].error, "ValueError: no gain");
    let page = html::render(&view, &html::Options::default(), true, "results");
    assert!(page.contains("\"fg\":{\"ax\":["));
    // Its frame, which the calls of its type share, written once.
    let frame = "{\"sx\":0,\"cap\":\"gain is the gain at the lowest frequency.\",\"f\":[[\"gain\",0,\"y\"]],\"a\":[";
    assert_eq!(page.matches(frame).count(), 1);
    assert!(page.contains("\"response/1/gain\":{\"e\":\"\",\"h\":0,\"p\":["));
    assert!(page.contains("\"m\":[[1,33,\"gain\",\"gain\"]]"));
    assert!(page.contains("\"response/3/gain\":{\"e\":\"ValueError: no gain\"}"));
}

#[test]
fn a_line_that_judges_a_placed_field_bare_has_its_limit_on_the_axis() {
    let view = checked();
    let page = html::render(&view, &html::Options::default(), true, "results");
    // gain.gain at least 30 dB, at each condition but the last, which
    // has no measurement, nor a figure: on its place, the first panel's y
    // axis.
    assert!(
        page.contains(",\"fl\":{\"m\":\"gain\",\"f\":\"gain\",\"at\":[[[0,\"y\",30,null]],[[0,\"y\",30,null]],[[0,\"y\",30,null]],[]]}"),
        "{page}"
    );
    // high reads a field that no figure places; spread is a statistic.
    let high = &page[page.find("\"l\":\"high\"").expect("high")..];
    assert!(!high[..high.find("]}").expect("its end")].contains("\"fl\""));
}

#[test]
fn saved_curves_of_calls_with_figures_are_omitted_by_default_and_kept_on_request() {
    let mut view = checked();
    let results = view.schematic.as_option_mut().expect("results");
    let sweep = |axis: u32| proto::AnalysisCurve {
        kind: "ac".to_string(),
        title: "AC analysis".to_string(),
        x_name: "frequency".to_string(),
        x_unit: "Hz".to_string(),
        axis,
        series: vec![proto::Series {
            vector: "v(out)".to_string(),
            unit: "dBV".to_string(),
            part: "db".to_string(),
            values: Some(proto::series::Values::Constant(30.0)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let call =
        |condition: u32, measure: &str, analyses: Vec<proto::AnalysisCurve>| proto::CallCurves {
            test: "response".to_string(),
            condition,
            measure: measure.to_string(),
            analyses,
            ..Default::default()
        };
    // Condition 0 of `gain`: has a figure AND saved analyses -> omitted by default, flagged in `om`.
    // Condition 1 of `gain`: has a figure AND saved NO analyses -> omitted, NOT flagged in `om`.
    // Condition 2 of `gain`: has a figure AND no `CallCurves` entry (e.g. dropped by budget) -> NOT in `om`.
    // Condition 3 of `gain`: `show()` errored (no figure) AND saved analyses -> kept even by default.
    // Condition 0 of `other`: type draws no figure AND saved analyses -> kept even by default.
    results.curves = MessageField::some(proto::Curves {
        axes: vec![
            1.0f32.to_le_bytes().to_vec(),
            10.0f32.to_le_bytes().to_vec(),
        ],
        calls: vec![
            call(0, "gain", vec![sweep(0)]),
            call(1, "gain", vec![]),
            call(3, "gain", vec![sweep(1)]),
            call(0, "other", vec![sweep(1)]),
        ],
        ..Default::default()
    });
    let render = |saved_curves: bool| {
        let options = html::Options {
            saved_curves,
            ..html::Options::default()
        };
        html::render(&view, &options, true, "results")
    };

    let default_page = render(false);
    // Calls with a figure drop their `cv.calls` payload; only those that saved
    // analyses appear in `cv.om`.
    assert!(!default_page.contains("\"response/0/gain\":{\"e\":\"\",\"a\":["));
    assert!(!default_page.contains("\"response/1/gain\":{\"e\":\"\",\"a\":[]}"));
    assert!(
        default_page.contains("\"om\":{\"response/gain\":[0]}"),
        "{default_page}"
    );
    // Unused axis 0 (referenced only by omitted response/0/gain) is dropped too.
    assert!(default_page.contains("\"cv\":{\"axes\":[\"AAAgQQ==\"],\"calls\":{"));
    // Calls without a figure (including an errored `show()` call) keep their saved curves.
    assert!(default_page.contains("\"response/3/gain\":{\"e\":\"\",\"a\":["));
    assert!(default_page.contains("\"response/0/other\":{\"e\":\"\",\"a\":["));
    // The figures themselves stay.
    assert!(default_page.contains("\"response/0/gain\":{\"e\":\"\",\"h\":0"));

    // With `--saved-curves`, every call's saved curves are included and `om` is absent.
    let with_curves = render(true);
    assert!(with_curves.contains("\"response/0/gain\":{\"e\":\"\",\"a\":["));
    assert!(with_curves.contains("\"response/1/gain\":{\"e\":\"\",\"a\":[]}"));
    assert!(with_curves.contains("\"response/3/gain\":{\"e\":\"\",\"a\":["));
    assert!(with_curves.contains("\"response/0/other\":{\"e\":\"\",\"a\":["));
    assert!(!with_curves.contains("\"om\":"));
}

#[test]
fn panel_less_figure_keeps_its_saved_curves_by_default() {
    let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
    let panelless = Figure {
        panels: vec![],
        caption: "No type plot at this condition.".to_string(),
        ..Default::default()
    };
    let responses = Responses {
        responses: vec![
            Response {
                id: "response/0/gain/0".to_string(),
                outcome: Some(Outcome::Figure(Box::new(figure(0)))),
                ..Default::default()
            },
            Response {
                id: "response/1/gain/0".to_string(),
                outcome: Some(Outcome::Figure(Box::new(panelless))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    found.figures = vec![responses.encode_to_vec()];
    let mut view = made_with(Some(found), None);
    let results = view.schematic.as_option_mut().expect("results");
    let sweep = |axis: u32| proto::AnalysisCurve {
        kind: "ac".to_string(),
        title: "AC analysis".to_string(),
        x_name: "frequency".to_string(),
        x_unit: "Hz".to_string(),
        axis,
        series: vec![proto::Series {
            vector: "v(out)".to_string(),
            unit: "dBV".to_string(),
            part: "db".to_string(),
            values: Some(proto::series::Values::Constant(30.0)),
            ..Default::default()
        }],
        ..Default::default()
    };
    results.curves = MessageField::some(proto::Curves {
        axes: vec![
            1.0f32.to_le_bytes().to_vec(),
            10.0f32.to_le_bytes().to_vec(),
        ],
        calls: vec![
            proto::CallCurves {
                test: "response".to_string(),
                condition: 0,
                measure: "gain".to_string(),
                analyses: vec![sweep(0)],
                ..Default::default()
            },
            proto::CallCurves {
                test: "response".to_string(),
                condition: 1,
                measure: "gain".to_string(),
                analyses: vec![sweep(1)],
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    let page = html::render(&view, &html::Options::default(), true, "results");
    // Condition 0 has a panel so its saved curves are omitted and flagged in `om`.
    assert!(!page.contains("\"response/0/gain\":{\"e\":\"\",\"a\":["));
    assert!(page.contains("\"om\":{\"response/gain\":[0]}"), "{page}");
    // Condition 1's figure has no panels: its caption stays in `fg` and its
    // saved curves stay in `cv.calls`, not flagged in `om`.
    assert!(page.contains("No type plot at this condition."), "{page}");
    assert!(
        page.contains("\"response/1/gain\":{\"e\":\"\",\"a\":["),
        "{page}"
    );
}

#[test]
fn a_curve_is_thinned_along_its_length() {
    // A gain against an output: most points where the output lingers,
    // a few where it sweeps fast through the peak.
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..2000 {
        x.push(f64::from(i) * 1e-4);
        y.push(0.0);
    }
    for i in 0..40 {
        x.push(0.2 + f64::from(i) * 0.04);
        y.push(100.0 - (f64::from(i) - 20.0).abs() * 5.0);
    }
    let n = x.len();
    let kept = along(&x, &y, 300, &[]);
    assert!(kept.len() <= 300, "{}", kept.len());
    assert_eq!((kept[0], kept[kept.len() - 1]), (0, n - 1));
    // The peak and most of the fast stretch's points survive.
    assert!(kept.contains(&(2000 + 20)));
    assert!(kept.iter().filter(|&&i| i >= 2000).count() >= 30);
    assert_eq!(along(&[1.0, 2.0], &[3.0, 4.0], 300, &[]), vec![0, 1]);
}

/// The indices that an even stride over `n` points keeps for `most`.
fn stride_indices(n: usize, most: usize) -> Vec<usize> {
    let mut found: Vec<usize> = (0..most)
        .map(|i| ((i * (n - 1)) as f64 / (most - 1) as f64).round() as usize)
        .collect();
    found.dedup();
    found
}

/// The largest vertical distance from any finite dropped point to the
/// polyline through `kept`, as a share of `y`'s finite span.
fn max_vertical_error(x: &[f64], y: &[f64], kept: &[usize]) -> f64 {
    let (lo, hi) = y
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return 0.0;
    }
    let mut worst: f64 = 0.0;
    for pair in kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !y[a].is_finite() || !y[b].is_finite() {
            continue;
        }
        let dx = x[b] - x[a];
        for i in (a + 1)..b {
            if !y[i].is_finite() {
                continue;
            }
            let expected = if dx != 0.0 {
                y[a] + (y[b] - y[a]) * (x[i] - x[a]) / dx
            } else {
                y[a]
            };
            worst = worst.max((y[i] - expected).abs() / span);
        }
    }
    worst
}

/// Evaluates the polyline through `kept` at `mx`, interpolating linearly on
/// the panel's drawn scales (`log10(x)` when `log_x`, `log10(y)` when
/// `log_y`). Returns the value closest to `target_y` across any drawable
/// segment spanning `mx`.
fn polyline_y_at(
    x: &[f64],
    y: &[f64],
    kept: &[usize],
    log_x: bool,
    log_y: bool,
    mx: f64,
    target_y: f64,
) -> Option<f64> {
    let tx = |v: f64| if log_x { v.log10() } else { v };
    let ty = |v: f64| if log_y { v.log10() } else { v };
    let ok = |i: usize| {
        x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite() && (!log_y || y[i] > 0.0)
    };
    let mut best: Option<f64> = None;
    for pair in kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !ok(a) || !ok(b) {
            continue;
        }
        let (lo, hi) = (x[a].min(x[b]), x[a].max(x[b]));
        if mx < lo || mx > hi {
            continue;
        }
        let val = if x[a] == x[b] {
            y[a]
        } else {
            let t = (tx(mx) - tx(x[a])) / (tx(x[b]) - tx(x[a]));
            if log_y {
                10f64.powf(y[a].log10() + (y[b].log10() - y[a].log10()) * t)
            } else {
                y[a] + (y[b] - y[a]) * t
            }
        };
        best = match best {
            Some(prev) if (ty(prev) - ty(target_y)).abs() <= (ty(val) - ty(target_y)).abs() => {
                Some(prev)
            }
            _ => Some(val),
        };
    }
    best
}

/// Finite vertical span of `y`.
fn finite_span(y: &[f64]) -> f64 {
    let (lo, hi) = y
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    hi - lo
}

/// Checks every structural invariant of a thinned index list: within budget,
/// strictly sorted and unique, ends kept, and no bridged non-drawable gap on
/// the panel's scales (`log_x`, `log_y`).
fn assert_valid_thinning(
    x: &[f64],
    y: &[f64],
    kept: &[usize],
    most: usize,
    log_x: bool,
    log_y: bool,
) {
    let n = x.len().min(y.len());
    assert!(kept.len() <= most, "{} > {most}", kept.len());
    assert_eq!((kept[0], *kept.last().unwrap()), (0, n - 1), "ends");
    assert!(kept.windows(2).all(|w| w[0] < w[1]), "not strictly sorted");
    let ok = |i: usize| {
        x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite() && (!log_y || y[i] > 0.0)
    };
    for pair in kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if ok(a) && ok(b) {
            assert!(
                ((a + 1)..b).all(ok),
                "thinned curve bridged a non-drawable gap between {a} and {b}"
            );
        }
    }
}

#[test]
fn an_evenly_spaced_sweep_is_thinned_alike_at_every_condition() {
    // An AC sweep's 201 frequencies, 20 a decade: every condition's
    // curve keeps the same points, so that they share their abscissae,
    // matching the even stride's formula.
    let x: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let one: Vec<f64> = x.iter().map(|f| -f.log10()).collect();
    let two: Vec<f64> = x.iter().map(|f| (f.log10() * 3.0).sin()).collect();
    let expected_log = stride_indices(201, 120);
    let kept = thinned(&x, &one, 120, true, false, &[]);
    assert_eq!(kept.kept, expected_log);
    assert!(kept.extras.is_empty());
    assert_eq!(kept, thinned(&x, &two, 120, true, false, &[]));
    assert_eq!(
        (kept.kept.len(), kept.kept[0], kept.kept[119]),
        (120, 0, 200)
    );
    // Smooth curves keep the exact same shared stride even with markers,
    // carrying every marker-pinned index (including kept neighbours) in `extras`.
    let one_m = thinned(&x, &one, 120, true, false, &[37.5, 4200.0]);
    let two_m = thinned(&x, &two, 120, true, false, &[37.5, 4200.0]);
    assert_eq!(one_m.kept, expected_log);
    assert_eq!(two_m.kept, expected_log);
    assert!(!one_m.extras.is_empty());
    assert_eq!(one_m.extras, two_m.extras);
    let mut expected_pins = super::marker_pins(&x, &one, true, false, &[37.5, 4200.0]);
    expected_pins.sort_unstable();
    expected_pins.dedup();
    assert_eq!(one_m.extras, expected_pins);
    // A smooth linear sweep of a monotonic transfer curve keeps the same stride.
    let vin: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.3 / 400.0).collect();
    let vout: Vec<f64> = vin
        .iter()
        .map(|&v| 3.3 / (1.0 + (-(v - 1.65) * 20.0).exp()))
        .collect();
    let linear = thinned(&vin, &vout, 120, false, false, &[]);
    assert_eq!(linear.kept, stride_indices(401, 120));
    assert!(linear.extras.is_empty());
    // A transient's uneven steps: along its length, as `along` keeps.
    let t: Vec<f64> = (0..400).map(|i| f64::from(i * i)).collect();
    let y: Vec<f64> = t.iter().map(|v| v.sqrt()).collect();
    let uneven = thinned(&t, &y, 120, false, false, &[]);
    assert_eq!(uneven.kept, along(&t, &y, 120, &[]));
    assert!(uneven.extras.is_empty());
}

#[test]
fn an_evenly_spaced_sweep_with_a_narrow_spike_keeps_the_peak_and_its_feet() {
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.3 / 400.0).collect();
    // Pick a peak index that the even stride drops (stride skips 189 between 188 and 192).
    let stride = stride_indices(401, 120);
    let peak = 189usize;
    assert!(!stride.contains(&peak));
    // One-sample spike.
    let mut one_wide = vec![0.0; 401];
    one_wide[peak] = 171.9;
    let kept_one = thinned(&x, &one_wide, 120, false, false, &[]);
    assert!(kept_one.extras.is_empty());
    let kept_one = kept_one.kept;
    assert!(kept_one.len() <= 120);
    assert!(kept_one.contains(&peak));
    assert!(kept_one.contains(&(peak - 1)));
    assert!(kept_one.contains(&(peak + 1)));
    let max_one = kept_one
        .iter()
        .map(|&i| one_wide[i])
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(max_one, 171.9);
    // Three-sample spike, like a buffer's gain curve.
    let mut three_wide = vec![0.0; 401];
    three_wide[peak - 1] = 42.0;
    three_wide[peak] = 171.9;
    three_wide[peak + 1] = 38.0;
    let kept_three = thinned(&x, &three_wide, 120, false, false, &[]);
    assert!(kept_three.extras.is_empty());
    let kept_three = kept_three.kept;
    assert!(kept_three.len() <= 120);
    assert!(kept_three.contains(&peak));
    assert!(kept_three.contains(&(peak - 2)));
    assert!(kept_three.contains(&(peak + 2)));
    let max_three = kept_three
        .iter()
        .map(|&i| three_wide[i])
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(max_three, 171.9);
    // Through the encoder (`super::json`), the encoded figure's curve high matches the peak.
    let mut shown = figure(0);
    shown.panels[0].x.as_option_mut().expect("x").log = false;
    shown.panels[0].markers.clear();
    shown.panels[0].curves = vec![Curve {
        name: "gain".to_string(),
        x,
        y: three_wide,
        ..Default::default()
    }];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "static_levels".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(out.contains("[\"gain\",0,\"q\",0,171.9,"), "{out}");
}

#[test]
fn even_stride_falls_back_only_past_one_percent_interpolation_error() {
    let x: Vec<f64> = (0..401).map(f64::from).collect();
    let stride = stride_indices(401, 120);
    // Index 189 sits strictly between kept neighbours 188 and 192.
    let dropped = 189usize;
    assert!(!stride.contains(&dropped));
    // A ramp from 0 to 100 gives span 100.0; bump `dropped` away from the
    // straight line between 188 and 192 (`base[dropped]`) by just under and
    // just over 1% (1.0).
    let base: Vec<f64> = (0..401).map(|i| f64::from(i) * 100.0 / 400.0).collect();
    let mut below = base.clone();
    below[dropped] = base[dropped] + 0.9;
    let kept_below = thinned(&x, &below, 120, false, false, &[]);
    assert_eq!(kept_below.kept, stride);
    assert!(kept_below.extras.is_empty());
    let mut above = base.clone();
    above[dropped] = base[dropped] + 1.1;
    let kept_above = thinned(&x, &above, 120, false, false, &[]);
    assert!(kept_above.extras.is_empty());
    assert_ne!(kept_above.kept, stride);
    assert!(kept_above.kept.contains(&dropped));
    let mut notch = base;
    notch[dropped] -= 1.1;
    let kept_notch = thinned(&x, &notch, 120, false, false, &[]);
    assert!(kept_notch.extras.is_empty());
    assert_ne!(kept_notch.kept, stride);
    assert!(kept_notch.kept.contains(&dropped));

    // On a logarithmic x axis, interpolation error is measured in log10(x):
    // a curve linear in log10(x) keeps the stride, while a >1% bend falls back.
    let fx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let fstride = stride_indices(201, 120);
    let fdropped = (0..201).find(|i| !fstride.contains(i)).expect("dropped");
    let log_line: Vec<f64> = fx.iter().map(|f| 10.0 * f.log10()).collect();
    assert_eq!(thinned(&fx, &log_line, 120, true, false, &[]).kept, fstride);
    let mut bent = log_line;
    bent[fdropped] += 1.1; // > 1% of span 100.0
    let kept_bent = thinned(&fx, &bent, 120, true, false, &[]);
    assert!(kept_bent.extras.is_empty());
    assert_ne!(kept_bent.kept, fstride);
    assert!(kept_bent.kept.contains(&fdropped));
}

#[test]
fn thinned_curve_stays_within_one_percent_of_every_marker_on_it() {
    // Buffer shape 1: a monotone step two samples wide across a 401-point
    // even sweep (0..3.63 V) with a threshold marker interpolated between
    // two transition samples, one of which the stride drops.
    let vin: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.63 / 400.0).collect();
    let stride = stride_indices(401, 120);
    // Stride keeps 195 and 198, dropping 196 and 197.
    let left = 195usize;
    assert!(stride.contains(&left));
    assert!(!stride.contains(&(left + 1)));
    assert!(!stride.contains(&(left + 2)));
    assert!(stride.contains(&(left + 3)));
    let mut vout = vec![0.0; 401];
    vout[left] = 0.05;
    vout[left + 1] = 3.58;
    for y in &mut vout[(left + 2)..] {
        *y = 3.63;
    }
    let marker_y = 1.815;
    let frac = (marker_y - vout[left]) / (vout[left + 1] - vout[left]);
    let marker_x = vin[left] + frac * (vin[left + 1] - vin[left]);
    // Without the interpolation test, the stride drops `left + 1` and reads far from 1.815 V.
    let stride_y = polyline_y_at(&vin, &vout, &stride, false, false, marker_x, marker_y).unwrap();
    assert!((stride_y - marker_y).abs() / 3.63 > 0.25);
    let kept_step = thinned(&vin, &vout, 120, false, false, &[marker_x]);
    assert!(kept_step.extras.is_empty());
    assert_valid_thinning(&vin, &vout, &kept_step.kept, 120, false, false);
    assert!(kept_step.kept.contains(&left));
    assert!(kept_step.kept.contains(&(left + 1)));
    let drawn_step = polyline_y_at(
        &vin,
        &vout,
        &kept_step.kept,
        false,
        false,
        marker_x,
        marker_y,
    )
    .unwrap();
    assert!(
        (drawn_step - marker_y).abs() <= 1e-12,
        "drawn={drawn_step} marker={marker_y}"
    );

    // Buffer shape 2: a spike whose kept neighbour sample (133.02) is
    // within 1% of the true peak (133.15) at a stride-dropped sample,
    // which an extreme-only test accepted while the drawn line missed it.
    let peak = 189usize; // stride keeps 188 and 192, drops 189..191
    assert!(stride.contains(&(peak - 1)));
    assert!(!stride.contains(&peak));
    assert!(stride.contains(&(peak + 3)));
    let mut gain = vec![0.0; 401];
    gain[peak - 2] = 10.0;
    gain[peak - 1] = 133.02;
    gain[peak] = 133.15;
    gain[peak + 1] = 25.0;
    gain[peak + 2] = 2.0;
    let peak_x = vin[peak];
    let peak_y = gain[peak];
    let stride_peak_y = polyline_y_at(&vin, &gain, &stride, false, false, peak_x, peak_y).unwrap();
    assert!((stride_peak_y - peak_y).abs() / peak_y > 0.20);
    let kept_spike = thinned(&vin, &gain, 120, false, false, &[peak_x]);
    assert!(kept_spike.extras.is_empty());
    assert_valid_thinning(&vin, &gain, &kept_spike.kept, 120, false, false);
    assert!(kept_spike.kept.contains(&peak));
    let drawn_peak =
        polyline_y_at(&vin, &gain, &kept_spike.kept, false, false, peak_x, peak_y).unwrap();
    assert!(
        (drawn_peak - peak_y).abs() <= 1e-12,
        "drawn={drawn_peak} marker={peak_y}"
    );

    // Property on a smooth log-spaced curve (keeps shared stride and carries
    // all marker pins in `extras`, so the merged polyline passes through the marker):
    let fx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let fy: Vec<f64> = fx.iter().map(|f| (f.log10() * 3.0).sin()).collect();
    let k = 73usize;
    let mx = 10f64.powf(0.5 * (fx[k].log10() + fx[k + 1].log10()));
    let my = 0.5 * (fy[k] + fy[k + 1]);
    let kept_smooth = thinned(&fx, &fy, 120, true, false, &[mx]);
    assert_eq!(kept_smooth.kept, stride_indices(201, 120));
    assert_eq!(kept_smooth.extras, vec![k, k + 1]);
    let mut merged = kept_smooth.kept.clone();
    merged.extend(&kept_smooth.extras);
    merged.sort_unstable();
    merged.dedup();
    assert!(merged.contains(&k) && merged.contains(&(k + 1)));
    let drawn_smooth = polyline_y_at(&fx, &fy, &merged, true, false, mx, my).unwrap();
    assert!(
        (drawn_smooth - my).abs() / finite_span(&fy) <= 1e-12,
        "drawn={drawn_smooth} marker={my}"
    );

    // Property on an uneven curve with markers at interpolated and exact x:
    let ux: Vec<f64> = (0..500).map(|i| (f64::from(i) / 499.0).powi(2)).collect();
    let uy: Vec<f64> = ux
        .iter()
        .map(|&v| (v * 30.0).sin() + if (v - 0.4).abs() < 0.01 { 5.0 } else { 0.0 })
        .collect();
    let umx = 0.3 * ux[210] + 0.7 * ux[211];
    let umy = 0.3 * uy[210] + 0.7 * uy[211];
    let kept_uneven = thinned(&ux, &uy, 120, false, false, &[umx, ux[350]]);
    assert!(kept_uneven.extras.is_empty());
    assert_valid_thinning(&ux, &uy, &kept_uneven.kept, 120, false, false);
    assert!(kept_uneven.kept.contains(&210) && kept_uneven.kept.contains(&211));
    assert!(kept_uneven.kept.contains(&350));
    let drawn_u = polyline_y_at(&ux, &uy, &kept_uneven.kept, false, false, umx, umy).unwrap();
    assert!((drawn_u - umy).abs() <= 1e-12);

    // Through `super::json`, panel markers reach `thinned`: on the two-sample
    // monotone step, the encoded figure keeps the crossing's bracketing samples.
    let mut shown = figure(0);
    shown.panels[0].x.as_option_mut().expect("x").log = false;
    shown.panels[0].curves = vec![Curve {
        name: "output".to_string(),
        x: vin.clone(),
        y: vout.clone(),
        ..Default::default()
    }];
    shown.panels[0].markers = vec![Marker {
        x: marker_x,
        y: marker_y,
        label: "threshold".to_string(),
        field: "threshold".to_string(),
        ..Default::default()
    }];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "static_levels".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(out.contains("\"threshold\""), "{out}");
    // The encoded x axis is not the even stride (which misses `left + 1` and `left + 2`).
    let stride_x_bytes: Vec<u8> = stride
        .iter()
        .flat_map(|&i| (vin[i] as f32).to_le_bytes())
        .collect();
    let stride_ax = crate::results_html::base64(&stride_x_bytes);
    assert!(!out.contains(&stride_ax), "expected fallback off stride");
}

#[test]
fn pins_exceeding_budget_keep_ends_and_earliest_pins_deterministically() {
    let x: Vec<f64> = (0..100).map(f64::from).collect();
    let y: Vec<f64> = x.iter().map(|&v| v.sin()).collect();
    let pins = vec![10, 11, 25, 26, 50, 51, 75, 76];
    let kept = along(&x, &y, 5, &pins);
    assert_eq!(kept, vec![0, 10, 11, 25, 99]);
    // Duplicate and end pins do not waste budget slots.
    let kept_dedup = along(&x, &y, 5, &[0, 10, 10, 99, 25, 50, 75]);
    assert_eq!(kept_dedup, vec![0, 10, 25, 50, 99]);
}

#[test]
fn an_uneven_transient_with_a_sharp_pulse_keeps_the_corners_and_peak() {
    // Flat at 0 A from 0.03 ns to 1.000 ns (80 samples), a narrow pulse from
    // 1.002 ns to 1.010 ns (10 samples), then flat at 0 A to 5.0 ns (80 samples).
    let mut t = Vec::new();
    let mut y = Vec::new();
    for i in 0..80 {
        t.push(0.03e-9 + f64::from(i) * (0.97e-9 / 79.0));
        y.push(0.0);
    }
    let last_flat_before = t.len() - 1;
    for i in 0..10 {
        t.push(1.002e-9 + f64::from(i) * (0.008e-9 / 9.0));
        let phase = std::f64::consts::PI * f64::from(i + 1) / 11.0;
        y.push(1e-3 * phase.sin());
    }
    let peak = last_flat_before + 5;
    let first_flat_after = t.len();
    for i in 0..80 {
        t.push(1.012e-9 + f64::from(i) * (3.988e-9 / 79.0));
        y.push(0.0);
    }
    assert!(t.len() > 120);
    let kept = along(&t, &y, 120, &[]);
    assert!(kept.len() <= 120);
    assert!(kept.contains(&last_flat_before), "missing pre-rise corner");
    assert!(kept.contains(&first_flat_after), "missing post-fall corner");
    assert!(kept.contains(&peak), "missing pulse peak");
    assert!(
        max_vertical_error(&t, &y, &kept) <= 1e-3,
        "err={}",
        max_vertical_error(&t, &y, &kept)
    );
}

#[test]
fn along_keeps_within_budget_sorted_unique_ends_and_close_polyline() {
    let x_lin: Vec<f64> = (0..1001).map(|i| f64::from(i) / 1000.0).collect();
    let x_uneven: Vec<f64> = (0..1001).map(|i| (f64::from(i) / 1000.0).powi(2)).collect();
    let shapes: Vec<(&str, &[f64], Vec<f64>, f64)> = vec![
        (
            "sine 5 periods",
            &x_lin,
            x_lin
                .iter()
                .map(|&v| (v * 5.0 * 2.0 * std::f64::consts::PI).sin())
                .collect(),
            0.01,
        ),
        (
            "sine 10 periods",
            &x_lin,
            x_lin
                .iter()
                .map(|&v| (v * 10.0 * 2.0 * std::f64::consts::PI).sin())
                .collect(),
            0.025,
        ),
        (
            "step",
            &x_uneven,
            (0..1001).map(|i| if i < 500 { 0.0 } else { 1.0 }).collect(),
            1e-9,
        ),
        (
            "spike",
            &x_uneven,
            (0..1001)
                .map(|i| if i == 613 { 50.0 } else { 0.0 })
                .collect(),
            1e-9,
        ),
        (
            "ramp with kink",
            &x_uneven,
            x_uneven
                .iter()
                .map(|&v| if v < 0.7 { v } else { 0.7 + 4.0 * (v - 0.7) })
                .collect(),
            1e-9,
        ),
    ];
    for (name, x, y, bound) in shapes {
        let kept = along(x, &y, 120, &[]);
        assert_valid_thinning(x, &y, &kept, 120, false, false);
        let err = max_vertical_error(x, &y, &kept);
        assert!(err <= bound, "{name}: max vertical error {err} > {bound}");
    }
}

#[test]
fn non_finite_gaps_are_never_bridged_by_thinning() {
    // Even grid 0..=1000, constant y, NaN at x = 4: stride would connect 0
    // to 8, so thinning gives up the stride and keeps index 4 (and the
    // finite shoulders 3 and 5), with no stride extras.
    let x_even: Vec<f64> = (0..=1000).map(f64::from).collect();
    let mut y_even = vec![1.0; 1001];
    y_even[4] = f64::NAN;
    let kept_even = thinned(&x_even, &y_even, 120, false, false, &[]);
    assert!(kept_even.extras.is_empty());
    assert_valid_thinning(&x_even, &y_even, &kept_even.kept, 120, false, false);
    assert!(kept_even.kept.contains(&4));
    assert!(kept_even.kept.contains(&3) && kept_even.kept.contains(&5));

    // Uneven grid, constant y, NaN at index 4: `along` preserves the gap.
    let x_uneven: Vec<f64> = (0..=1000).map(|i| f64::from(i * i)).collect();
    let kept_uneven = along(&x_uneven, &y_even, 120, &[]);
    assert_valid_thinning(&x_uneven, &y_even, &kept_uneven, 120, false, false);
    assert!(kept_uneven.contains(&4));
    assert!(kept_uneven.contains(&3) && kept_uneven.contains(&5));

    // Gap at the start, at the end, and at both ends.
    for (start_nan, end_nan) in [(true, false), (false, true), (true, true)] {
        let mut y = vec![2.0; 300];
        if start_nan {
            y[0] = f64::NAN;
        }
        if end_nan {
            y[299] = f64::NEG_INFINITY;
        }
        let kept = thinned(&x_even[..300], &y, 120, false, false, &[]);
        assert!(kept.extras.is_empty());
        assert_valid_thinning(&x_even[..300], &y, &kept.kept, 120, false, false);
        assert_eq!(y[kept.kept[0]].is_finite(), !start_nan);
        assert_eq!(y[*kept.kept.last().unwrap()].is_finite(), !end_nan);
    }

    // Several gaps (single and multi-sample) alongside a sharp peak.
    let mut multi: Vec<f64> = (0..400)
        .map(|i| if i == 250 { 10.0 } else { 0.0 })
        .collect();
    multi[0] = f64::NAN;
    multi[12] = f64::NAN;
    multi[100] = f64::NAN;
    multi[101] = f64::NAN;
    multi[102] = f64::INFINITY;
    multi[350] = f64::NEG_INFINITY;
    multi[399] = f64::NAN;
    let kept_multi = thinned(&x_uneven[..400], &multi, 120, false, false, &[]);
    assert!(kept_multi.extras.is_empty());
    assert_valid_thinning(
        &x_uneven[..400],
        &multi,
        &kept_multi.kept,
        120,
        false,
        false,
    );
    assert!(kept_multi.kept.contains(&250));
    assert!(kept_multi.kept.contains(&12));
    assert!(kept_multi.kept.iter().any(|&i| (100..=102).contains(&i)));
    assert!(kept_multi.kept.contains(&350));

    // More gaps than budget (alternating finite and NaN across 401 points):
    // still sorted, unique, within budget, ends kept, and no bridged gap.
    let alt: Vec<f64> = (0..401)
        .map(|i| if i % 2 == 0 { f64::from(i) } else { f64::NAN })
        .collect();
    let kept_alt = thinned(&x_even[..401], &alt, 120, false, false, &[]);
    assert!(kept_alt.extras.is_empty());
    assert_valid_thinning(&x_even[..401], &alt, &kept_alt.kept, 120, false, false);

    // Pins that alone fill the budget, beside a gap: markers at each
    // integer from 100 to 219 pin 120 samples, and the NaN at x = 4 still
    // parts x = 0 from the first pin; the pins that do not fit are dropped.
    let markers: Vec<f64> = (100..220).map(f64::from).collect();
    let pins = super::marker_pins(&x_even, &y_even, false, false, &markers);
    assert_eq!(pins.len(), 120);
    let kept_pinned = along(&x_even, &y_even, 120, &pins);
    assert_valid_thinning(&x_even, &y_even, &kept_pinned, 120, false, false);
    let first_pin = kept_pinned.iter().position(|&i| i >= 100).unwrap();
    assert!(
        kept_pinned[..first_pin]
            .iter()
            .any(|&i| !y_even[i].is_finite())
    );
    let from_thinned = thinned(&x_even, &y_even, 120, false, false, &markers);
    assert_eq!(kept_pinned, from_thinned.kept);
    assert!(from_thinned.extras.is_empty());

    // A pin's own gap sample counts once: two gaps and a pin fit five
    // points, so both gaps keep a sample.
    let short_x: Vec<f64> = (0..8).map(f64::from).collect();
    let mut short_y = vec![1.0; 8];
    short_y[2] = f64::NAN;
    short_y[4] = f64::NAN;
    let short = thinned(&short_x, &short_y, 5, false, false, &[6.0]);
    assert_eq!(short.kept, vec![0, 2, 4, 6, 7]);
    assert!(short.extras.is_empty());

    // All non-finite values: no panic, ends kept, sorted and unique.
    let all_nan = vec![f64::NAN; 200];
    let kept_nan = thinned(&x_uneven[..200], &all_nan, 120, false, false, &[]);
    assert!(kept_nan.extras.is_empty());
    assert_valid_thinning(
        &x_uneven[..200],
        &all_nan,
        &kept_nan.kept,
        120,
        false,
        false,
    );
}

// A figure's curve's values as the page's script decodes them
// (js/data.mjs, `valuesOf`; data_test.mjs decodes this same text).
#[test]
fn a_figures_values_are_uint16_between_their_ends_or_one_number() {
    assert_eq!(super::quantized(&[0.0, 0.5, 1.0]), "\"q\",0,1,\"AAD/f/7/\"");
    // A gap stays one: 65535.
    assert_eq!(
        super::quantized(&[0.0, f64::NAN, 1.0]),
        "\"q\",0,1,\"AAD///7/\""
    );
    assert_eq!(super::quantized(&[2.5, 2.5]), "\"c\",2.5");
    assert_eq!(super::quantized(&[f64::NAN]), "\"c\",null");
    // One value with gaps keeps its gaps: no constant fills them.
    assert_eq!(
        super::quantized(&[2.5, f64::NAN, 2.5]),
        "\"q\",2.5,2.5,\"AAD//wAA\""
    );
}

#[test]
fn a_type_that_shows_nothing_gives_its_calls_no_figure_and_an_errored_show_its_sentence() {
    let view = checked();
    let results = view.schematic.as_option().expect("results");
    // `nominal`'s calls, whose type answered no show, have none.
    assert!(results.figures.iter().all(|f| f.test != "nominal"));
    // The show that raised: its call, its error's last line, no figure.
    let errored = results
        .figures
        .iter()
        .find(|f| f.test == "response" && f.condition == 3)
        .expect("its call");
    assert!(errored.figure.as_option().is_none());
    assert_eq!(errored.error, "ValueError: no gain");
}

#[test]
fn a_discrete_points_curve_is_tagged_p_and_a_line_curve_stays_untagged() {
    let mut shown = figure(0);
    shown.panels[0].curves.push(Curve {
        name: "codes".to_string(),
        x: vec![0.0, 1.0, 2.0],
        y: vec![0.0, 0.5, 1.0],
        kind: EnumValue::from(CurveKind::POINTS),
        ..Default::default()
    });
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(out.contains("[\"gain\",0,\"q\","), "{out}");
    assert!(
        out.contains("[\"codes\",1,\"p\",\"q\",0,1,\"AAD/f/7/\"]"),
        "{out}"
    );
}

#[test]
fn a_long_discrete_points_series_is_never_thinned() {
    let n = 256usize;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i as f64) / 255.0).collect();
    let mut shown = figure(0);
    shown.panels[0].x.as_option_mut().expect("x").log = false;
    shown.panels[0].markers.clear();
    shown.panels[0].curves = vec![
        Curve {
            name: "continuous".to_string(),
            x: xs.clone(),
            y: ys.clone(),
            ..Default::default()
        },
        Curve {
            name: "codes".to_string(),
            x: xs,
            y: ys,
            kind: EnumValue::from(CurveKind::POINTS),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    // Extract the two abscissa base64 entries from `"ax":[...]`: first is the
    // thinned continuous curve (MOST_POINTS = 120 floats = 480 bytes = 640 b64),
    // second is the unthinned discrete points series (256 floats = 1024 bytes = 1368 b64).
    let ax_start = out.find("\"ax\":[").expect("ax") + 6;
    let ax_end = ax_start + out[ax_start..].find(']').expect("ax end");
    let ax_items: Vec<&str> = out[ax_start..ax_end]
        .split(',')
        .map(|s| s.trim_matches('"'))
        .collect();
    assert_eq!(ax_items.len(), 2, "{ax_items:?}");
    assert_eq!(ax_items[0].len(), (super::MOST_POINTS * 4).div_ceil(3) * 4);
    assert_eq!(ax_items[1].len(), (n * 4).div_ceil(3) * 4);
}

#[test]
fn a_collection_member_marker_keeps_its_key_as_the_seventh_entry() {
    let mut shown = figure(0);
    shown.panels[0].markers = vec![
        Marker {
            x: 1.0,
            y: 34.0,
            label: "gain".to_string(),
            field: "gain".to_string(),
            ..Default::default()
        },
        Marker {
            x: 3.5,
            y: 0.02,
            label: "dnl_3_4".to_string(),
            field: "linearity".to_string(),
            key: Some("dnl_3_4".to_string()),
            ..Default::default()
        },
        Marker {
            x: 0.0,
            y: 0.0,
            label: "empty".to_string(),
            field: "linearity".to_string(),
            key: Some(String::new()),
            ..Default::default()
        },
        Marker {
            x: 2.0,
            y: 1.0,
            label: "rate".to_string(),
            field: "rates".to_string(),
            value: Some(10.0),
            unit: "V/us".to_string(),
            key: Some("2".to_string()),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(
        out.contains("\"m\":[[1,34,\"gain\",\"gain\"],[3.5,0.02,\"dnl_3_4\",\"linearity\",null,\"\",\"dnl_3_4\"],[0,0,\"empty\",\"linearity\",null,\"\",\"\"],[2,1,\"rate\",\"rates\",10,\"V/µs\",\"2\"]]"),
        "{out}"
    );
}

#[test]
fn marker_with_infinite_explicit_value_survives_to_page_json() {
    let mut shown = figure(0);
    shown.panels[0].markers = vec![
        Marker {
            x: 39.0,
            y: 1.0,
            label: "settled".to_string(),
            field: "settling".to_string(),
            value: Some(f64::INFINITY),
            unit: "s".to_string(),
            ..Default::default()
        },
        Marker {
            x: 39.0,
            y: 1.0,
            label: "outa 0.2%".to_string(),
            field: "outputs.settling[1]".to_string(),
            value: Some(f64::INFINITY),
            unit: "s".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Marker {
            x: 10.0,
            y: 0.5,
            label: "floor".to_string(),
            field: "floor".to_string(),
            value: Some(f64::NEG_INFINITY),
            unit: "V".to_string(),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "step".to_string(),
            condition: 0,
            measure: "response".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(
        out.contains(
            "\"m\":[[39,1,\"settled\",\"settling\",\"inf\",\"s\"],[39,1,\"outa 0.2%\",\"outputs.settling[1]\",\"inf\",\"s\",\"outa\"],[10,0.5,\"floor\",\"floor\",\"−inf\",\"V\"]]"
        ),
        "{out}"
    );
}

#[test]
fn dropped_figure_places_are_shared_by_panel_and_axis() {
    let placed = |condition: u32, unit: &str| proto::CallFigurePlaces {
        test: "transfer".to_string(),
        condition,
        measure: "curve".to_string(),
        fields: vec![
            proto::PlacedField {
                field: "linearity".to_string(),
                panel: 1,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "linearity".to_string(),
                    unit: "LSB".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            proto::PlacedField {
                field: "dnl".to_string(),
                panel: 1,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "linearity".to_string(),
                    unit: "LSB".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            proto::PlacedField {
                field: "input_voltage".to_string(),
                panel: 3,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "reference input voltage".to_string(),
                    unit: unit.to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(figure(0)),
            ..Default::default()
        }],
        &[placed(1, "V"), placed(2, "V"), placed(3, "mV")],
        &mut out,
    );
    // Conditions 1 and 2 share place-set 0 (deduplicating linearity & dnl on
    // panel 1 y); condition 3 gets place-set 1 (mV).
    assert!(
        out.contains("\"dp\":{\"p\":[[[1,\"y\",[\"linearity\",\"LSB\",0]],[3,\"y\",[\"reference input voltage\",\"V\",0]]],[[1,\"y\",[\"linearity\",\"LSB\",0]],[3,\"y\",[\"reference input voltage\",\"mV\",0]]]],\"c\":{\"transfer/curve\":[[0,[1,2]],[1,[3]]]}}"),
        "{out}"
    );
}

#[test]
fn keyed_curves_append_their_collection_and_member_key_while_unkeyed_stay_unchanged() {
    let mut shown = figure(0);
    shown.panels[0].x.as_option_mut().expect("x").log = false;
    shown.panels[0].curves = vec![
        Curve {
            name: "plain".to_string(),
            x: vec![0.0, 1.0],
            y: vec![1.0, 1.0],
            ..Default::default()
        },
        Curve {
            name: "outa".to_string(),
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            collection: "outputs".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Curve {
            name: "empty".to_string(),
            x: vec![0.0, 1.0],
            y: vec![2.0, 2.0],
            kind: EnumValue::from(CurveKind::POINTS),
            collection: "outputs".to_string(),
            key: Some(String::new()),
            ..Default::default()
        },
        Curve {
            name: "orphan_key".to_string(),
            x: vec![0.0, 1.0],
            y: vec![3.0, 3.0],
            key: Some("outa".to_string()),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "output_range".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    // Unkeyed (or incomplete) curves keep their 4-element encoding; keyed
    // quantized and discrete curves append collection and key strings.
    assert!(out.contains("[\"plain\",0,\"c\",1]"), "{out}");
    assert!(
        out.contains("[\"outa\",0,\"q\",0,1,\"AAD+/w==\",\"outputs\",\"outa\"]"),
        "{out}"
    );
    assert!(
        out.contains("[\"empty\",0,\"p\",\"c\",2,\"outputs\",\"\"]"),
        "{out}"
    );
    assert!(out.contains("[\"orphan_key\",0,\"c\",3]"), "{out}");
}

/// Decodes base64 (RFC 4648 standard alphabet) for round-trip tests.
fn decode_base64(text: &str) -> Vec<u8> {
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in text.bytes() {
        if b == b'=' {
            break;
        }
        let v = val(b).expect("base64 char");
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    out
}

/// Encoded y values of one curve in `figures::json`: quantized uint16 or constant.
enum BaseValues<'a> {
    Quantized(f64, f64, &'a str),
    Constant(f64),
}

/// Decodes one curve from `figures::json` as `js/data.mjs`'s `figureCurve`
/// does: base float32 abscissa from `ax`, uint16/constant y, and optional
/// trailing `["<base64>"]` of packed little-endian `(u16 slot, f64 x, f64 y)`
/// extras placed by grid position without comparing abscissae.
fn decode_encoded_curve(
    ax_b64: &str,
    values: BaseValues<'_>,
    extras_b64: Option<&str>,
) -> (Vec<f64>, Vec<f64>) {
    let ax_bytes = decode_base64(ax_b64);
    let base_x: Vec<f64> = ax_bytes
        .chunks_exact(4)
        .map(|c| f64::from(f32::from_le_bytes(c.try_into().unwrap())))
        .collect();
    let base_y: Vec<f64> = match values {
        BaseValues::Constant(v) => vec![v; base_x.len()],
        BaseValues::Quantized(low, high, q_b64) => decode_base64(q_b64)
            .chunks_exact(2)
            .map(|c| {
                let q = u16::from_le_bytes(c.try_into().unwrap());
                if q == crate::curves::GAP {
                    f64::NAN
                } else {
                    low + (high - low) * f64::from(q) / 65534.0
                }
            })
            .collect(),
    };
    let Some(enc) = extras_b64 else {
        return (base_x, base_y);
    };
    let ex_bytes = decode_base64(enc);
    let n = base_x.len();
    let mut replace: std::collections::HashMap<usize, (f64, f64)> =
        std::collections::HashMap::new();
    let mut after: std::collections::HashMap<usize, Vec<(f64, f64)>> =
        std::collections::HashMap::new();
    let mut count = 0usize;
    for c in ex_bytes.chunks_exact(18) {
        let slot = u16::from_le_bytes(c[..2].try_into().unwrap()) as usize;
        let ex = f64::from_le_bytes(c[2..10].try_into().unwrap());
        let ey = f64::from_le_bytes(c[10..18].try_into().unwrap());
        if !ex.is_finite() || !ey.is_finite() {
            continue;
        }
        let k = slot >> 1;
        if slot & 1 == 0 {
            if k < n && !replace.contains_key(&k) {
                replace.insert(k, (ex, ey));
                count += 1;
            }
        } else if k + 1 < n {
            after.entry(k).or_default().push((ex, ey));
            count += 1;
        }
    }
    if count == 0 {
        return (base_x, base_y);
    }
    let mut mx = Vec::with_capacity(n + count);
    let mut my = Vec::with_capacity(n + count);
    for k in 0..n {
        if let Some(&(ex, ey)) = replace.get(&k) {
            mx.push(ex);
            my.push(ey);
        } else {
            mx.push(base_x[k]);
            my.push(base_y[k]);
        }
        if let Some(ins) = after.get(&k) {
            for &(ex, ey) in ins {
                mx.push(ex);
                my.push(ey);
            }
        }
    }
    (mx, my)
}

/// Parses `ax` entries out of `"fg":{"ax":[...]` in `json`.
fn parse_ax_table(json: &str) -> Vec<&str> {
    let ax_start = json.find("\"ax\":[").expect("ax") + 6;
    let ax_end = ax_start + json[ax_start..].find(']').expect("ax end");
    json[ax_start..ax_end]
        .split(',')
        .map(|s| s.trim_matches('"'))
        .collect()
}

/// Parses one continuous curve `["<name>",<ax_idx>,...]` out of `figures::json`
/// output and decodes it via `decode_encoded_curve`.
fn parse_and_decode_curve(json: &str, name: &str) -> (usize, Option<String>, Vec<f64>, Vec<f64>) {
    let ax_table = parse_ax_table(json);
    let calls_at = json.find("\"calls\":").expect("calls");
    let needle = format!("[\"{name}\",");
    let start = calls_at + json[calls_at..].find(&needle).expect("curve") + needle.len();
    let bytes = json.as_bytes();
    let mut depth = 1usize;
    let mut in_str = false;
    let mut esc = false;
    let mut end = start;
    while end < bytes.len() && depth > 0 {
        let b = bytes[end];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
        }
        end += 1;
    }
    let body = &json[start..end - 1];
    // Split top-level comma-separated tokens.
    let mut tokens = Vec::new();
    let mut tok_start = 0;
    let mut sub_depth = 0usize;
    in_str = false;
    esc = false;
    for (idx, &b) in body.as_bytes().iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' => sub_depth += 1,
                b']' => sub_depth -= 1,
                b',' if sub_depth == 0 => {
                    tokens.push(&body[tok_start..idx]);
                    tok_start = idx + 1;
                }
                _ => {}
            }
        }
    }
    tokens.push(&body[tok_start..]);
    let ax_idx: usize = tokens[0].parse().expect("ax_idx");
    let (values, val_end) = match tokens[1] {
        "\"q\"" => (
            BaseValues::Quantized(
                tokens[2].parse().expect("low"),
                tokens[3].parse().expect("high"),
                tokens[4].trim_matches('"'),
            ),
            5,
        ),
        "\"c\"" => (
            BaseValues::Constant(if tokens[2] == "null" {
                f64::NAN
            } else {
                tokens[2].parse().expect("const")
            }),
            3,
        ),
        other => panic!("unexpected encoding token: {other}"),
    };
    let extras_b64 = tokens
        .get(val_end..)
        .and_then(|rest| rest.last())
        .and_then(|tok| tok.strip_prefix("[\"").and_then(|s| s.strip_suffix("\"]")))
        .map(str::to_owned);
    let (dx, dy) = decode_encoded_curve(ax_table[ax_idx], values, extras_b64.as_deref());
    (ax_idx, extras_b64, dx, dy)
}

#[test]
fn shared_stride_extras_cover_dropped_kept_shared_outside_and_descending_markers() {
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.6 / 400.0).collect();
    let y: Vec<f64> = x.iter().map(|&v| 1.0 - 0.8 * (-v / 0.15).exp()).collect();
    let stride = stride_indices(401, 120);
    // Stride keeps 188 and 192, dropping 189, 190, 191.
    assert!(stride.contains(&188));
    assert!(!stride.contains(&189));
    assert!(!stride.contains(&190));
    assert!(!stride.contains(&191));
    assert!(stride.contains(&192));

    // Between two dropped samples (189 and 190).
    let between_dropped = thinned(&x, &y, 120, false, false, &[0.5 * (x[189] + x[190])]);
    assert_eq!(between_dropped.kept, stride);
    assert_eq!(between_dropped.extras, vec![189, 190]);

    // Between one kept (188) and one dropped (189): both samples are emitted
    // as extras so both ends of the marker's segment are full-precision doubles.
    let one_kept = thinned(&x, &y, 120, false, false, &[0.5 * (x[188] + x[189])]);
    assert_eq!(one_kept.kept, stride);
    assert_eq!(one_kept.extras, vec![188, 189]);

    // Exactly at a kept sample (188): kept sample is also emitted as an extra
    // so its exact double (x, y) replaces the quantized grid point.
    let at_kept = thinned(&x, &y, 120, false, false, &[x[188]]);
    assert_eq!(at_kept.kept, stride);
    assert_eq!(at_kept.extras, vec![188]);

    // Exactly at a dropped sample (190).
    let at_dropped = thinned(&x, &y, 120, false, false, &[x[190]]);
    assert_eq!(at_dropped.kept, stride);
    assert_eq!(at_dropped.extras, vec![190]);

    // Outside the curve's x range and non-finite.
    let outside = thinned(
        &x,
        &y,
        120,
        false,
        false,
        &[-1.0, 5.0, f64::NAN, f64::INFINITY],
    );
    assert_eq!(outside.kept, stride);
    assert!(outside.extras.is_empty());

    // Two markers sharing a pin (190), given in reverse x order: sorted and deduplicated.
    let shared_pin = thinned(
        &x,
        &y,
        120,
        false,
        false,
        &[0.5 * (x[190] + x[191]), 0.5 * (x[189] + x[190])],
    );
    assert_eq!(shared_pin.kept, stride);
    assert_eq!(shared_pin.extras, vec![189, 190, 191]);

    // Descending evenly spaced sweep keeps the stride and records pins
    // in ascending index order (which is descending x order).
    let x_desc: Vec<f64> = x.iter().rev().copied().collect();
    let y_desc: Vec<f64> = y.iter().rev().copied().collect();
    let desc = thinned(
        &x_desc,
        &y_desc,
        120,
        false,
        false,
        &[0.5 * (x_desc[189] + x_desc[190])],
    );
    assert_eq!(desc.kept, stride);
    assert_eq!(desc.extras, vec![189, 190]);

    // Non-positive markers on a logarithmic x axis produce no extras.
    let fx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let fy: Vec<f64> = fx.iter().map(|f| -f.log10()).collect();
    let log_outside = thinned(&fx, &fy, 120, true, false, &[0.0, -10.0, 0.5, 1e12]);
    assert_eq!(log_outside.kept, stride_indices(201, 120));
    assert!(log_outside.extras.is_empty());
}

#[test]
fn shared_stride_json_keeps_one_abscissa_and_byte_identity_without_extras() {
    // Smooth 401-point sweep: stride drops index 200 between kept 198 and 202
    // (x[200] = 0.5 exactly, y[200] = 0.75).
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) / 400.0).collect();
    let stride = stride_indices(401, 120);
    assert!(!stride.contains(&200));
    let kept_idx = stride[60];
    let y_ramp: Vec<f64> = x.iter().map(|&v| 0.25 + v).collect(); // y[200] = 0.75 exactly
    let y_const = vec![0.75; 401];

    let make_call = |cond: u32, curves: Vec<Curve>, markers: Vec<Marker>| proto::CallFigure {
        test: "sweep".to_string(),
        condition: cond,
        measure: "curve".to_string(),
        figure: MessageField::some(Figure {
            panels: vec![Panel {
                x: MessageField::some(Axis {
                    label: "input".to_string(),
                    unit: "V".to_string(),
                    ..Default::default()
                }),
                y: MessageField::some(Axis {
                    label: "output".to_string(),
                    unit: "V".to_string(),
                    ..Default::default()
                }),
                curves,
                markers,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    // Baseline with no markers at all.
    let mut baseline = String::new();
    super::json(
        &[make_call(
            0,
            vec![
                Curve {
                    name: "plain".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    ..Default::default()
                },
                Curve {
                    name: "outa".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    collection: "outputs".to_string(),
                    key: Some("outa".to_string()),
                    ..Default::default()
                },
                Curve {
                    name: "flat".to_string(),
                    x: x.clone(),
                    y: y_const.clone(),
                    ..Default::default()
                },
            ],
            vec![],
        )],
        &[],
        &mut baseline,
    );

    // Condition 0 has only an outside-range marker -> byte-identical curves!
    let mut no_extras = String::new();
    super::json(
        &[make_call(
            0,
            vec![
                Curve {
                    name: "plain".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    ..Default::default()
                },
                Curve {
                    name: "outa".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    collection: "outputs".to_string(),
                    key: Some("outa".to_string()),
                    ..Default::default()
                },
                Curve {
                    name: "flat".to_string(),
                    x: x.clone(),
                    y: y_const.clone(),
                    ..Default::default()
                },
            ],
            vec![Marker {
                x: 2.0,
                y: 0.0,
                label: "outside".to_string(),
                ..Default::default()
            }],
        )],
        &[],
        &mut no_extras,
    );
    fn curves_slice(json: &str) -> &str {
        let s = json.find("\"c\":[").expect("c");
        let e = json[s..].find(",\"m\":[").expect("m");
        &json[s..s + e]
    }
    assert_eq!(curves_slice(&baseline), curves_slice(&no_extras));

    // Three conditions: cond 0 has a marker at dropped sample 200 (0.5, 0.75);
    // cond 1 has a marker at kept sample `kept_idx`; cond 2 has no markers.
    // All three conditions share the one abscissa entry!
    let mut with_extras = String::new();
    super::json(
        &[
            make_call(
                0,
                vec![
                    Curve {
                        name: "plain".to_string(),
                        x: x.clone(),
                        y: y_ramp.clone(),
                        ..Default::default()
                    },
                    Curve {
                        name: "outa".to_string(),
                        x: x.clone(),
                        y: y_ramp.clone(),
                        collection: "outputs".to_string(),
                        key: Some("outa".to_string()),
                        ..Default::default()
                    },
                    Curve {
                        name: "flat".to_string(),
                        x: x.clone(),
                        y: y_const,
                        ..Default::default()
                    },
                ],
                vec![Marker {
                    x: x[200],
                    y: y_ramp[200],
                    label: "mid".to_string(),
                    ..Default::default()
                }],
            ),
            make_call(
                1,
                vec![Curve {
                    name: "at_kept".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    ..Default::default()
                }],
                vec![Marker {
                    x: x[kept_idx],
                    y: y_ramp[kept_idx],
                    label: "kept".to_string(),
                    ..Default::default()
                }],
            ),
            make_call(
                2,
                vec![Curve {
                    name: "plain".to_string(),
                    x: x.clone(),
                    y: y_ramp.clone(),
                    ..Default::default()
                }],
                vec![],
            ),
        ],
        &[],
        &mut with_extras,
    );
    // Exactly one abscissa entry shared across all conditions and curves.
    assert_eq!(parse_ax_table(&with_extras).len(), 1);
    let expected_mid =
        crate::results_html::base64(&super::pack_extras(&stride, &[200], &x, &y_ramp));
    assert!(
        with_extras.contains("[\"plain\",0,\"q\",0.25,1.25,")
            && with_extras.contains(&format!("\",[\"{expected_mid}\"]]")),
        "{with_extras}"
    );
    assert!(
        with_extras.contains(&format!(",\"outputs\",\"outa\",[\"{expected_mid}\"]]")),
        "{with_extras}"
    );
    assert!(
        with_extras.contains(&format!("[\"flat\",0,\"c\",0.75,[\"{expected_mid}\"]]")),
        "{with_extras}"
    );
    let expected_kept =
        crate::results_html::base64(&super::pack_extras(&stride, &[kept_idx], &x, &y_ramp));
    assert!(
        with_extras.contains(&format!("[\"{expected_kept}\"]")),
        "{with_extras}"
    );
    // Condition 2's curve without markers has no trailing extras array.
    let cond2 = &with_extras[with_extras.find("\"sweep/2/curve\"").expect("cond2")..];
    assert!(!cond2.contains(&expected_mid), "{cond2}");
    assert!(!cond2.contains(&expected_kept), "{cond2}");
}

#[test]
fn decoded_stride_curve_with_extras_passes_through_interpolated_markers() {
    // 1. Linear compliance-like knee (401 pts, 0..3.6 V) that keeps the stride
    // while bending ~0.17% of span off the stride chord between kept 20 and 24.
    let lin_x: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.6 / 400.0).collect();
    let lin_y: Vec<f64> = lin_x
        .iter()
        .map(|&v| 1.0 - 0.8 * (-v / 0.15).exp())
        .collect();
    let lin_stride = stride_indices(401, 120);
    assert!(lin_stride.contains(&20) && !lin_stride.contains(&21) && !lin_stride.contains(&22));
    // Two markers: one between two dropped samples (21, 22), one between kept (20) and dropped (21).
    let mx_dd = 0.35 * lin_x[21] + 0.65 * lin_x[22];
    let my_dd = 0.35 * lin_y[21] + 0.65 * lin_y[22];
    let mx_kd = 0.4 * lin_x[20] + 0.6 * lin_x[21];
    let my_kd = 0.4 * lin_y[20] + 0.6 * lin_y[21];

    // Confirm the bare stride misses `my_dd` by > 0.1% of span.
    let bare_dd = polyline_y_at(&lin_x, &lin_y, &lin_stride, false, false, mx_dd, my_dd).unwrap();
    assert!((bare_dd - my_dd).abs() / finite_span(&lin_y) > 0.001);

    // 2. Logarithmic Bode-like rolloff (201 pts, 1..1e10 Hz).
    let log_x: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let log_y: Vec<f64> = log_x
        .iter()
        .map(|&f| -20.0 * (1.0 + (f / 1e4).powi(2)).sqrt().log10())
        .collect();
    let log_stride = stride_indices(201, 120);
    let lk = (75..85).find(|i| !log_stride.contains(i)).expect("dropped");
    let lmx = 10f64.powf(0.4 * log_x[lk].log10() + 0.6 * log_x[lk + 1].log10());
    let lmy = 0.4 * log_y[lk] + 0.6 * log_y[lk + 1];

    // 3. High-offset narrow-span y curve (1000.0..1000.01).
    let off_y: Vec<f64> = lin_y.iter().map(|&v| 1000.0 + 0.01 * v).collect();
    let off_my = 0.35 * off_y[21] + 0.65 * off_y[22];

    // 4. Descending linear sweep.
    let desc_x: Vec<f64> = lin_x.iter().rev().copied().collect();
    let desc_y: Vec<f64> = lin_y.iter().rev().copied().collect();
    let dmx = 0.35 * desc_x[21] + 0.65 * desc_x[22];
    let dmy = 0.35 * desc_y[21] + 0.65 * desc_y[22];

    let check_round_trip =
        |xs: &[f64], ys: &[f64], is_log: bool, markers: &[(f64, f64)], max_share: f64| {
            let mut out = String::new();
            super::json(
                &[proto::CallFigure {
                    test: "t".to_string(),
                    condition: 0,
                    measure: "m".to_string(),
                    figure: MessageField::some(Figure {
                        panels: vec![Panel {
                            x: MessageField::some(Axis {
                                label: "x".to_string(),
                                unit: "1".to_string(),
                                log: is_log,
                                ..Default::default()
                            }),
                            y: MessageField::some(Axis {
                                label: "y".to_string(),
                                unit: "1".to_string(),
                                ..Default::default()
                            }),
                            curves: vec![Curve {
                                name: "c".to_string(),
                                x: xs.to_vec(),
                                y: ys.to_vec(),
                                ..Default::default()
                            }],
                            markers: markers
                                .iter()
                                .map(|&(mx, my)| Marker {
                                    x: mx,
                                    y: my,
                                    label: "mk".to_string(),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                &[],
                &mut out,
            );
            let (_, extras_b64, dx, dy) = parse_and_decode_curve(&out, "c");
            assert!(extras_b64.is_some());
            assert_eq!(dx.len(), dy.len());
            assert!(dx.len() > 120);
            let descending = xs[0] > *xs.last().unwrap();
            assert!(
                dx.windows(2)
                    .all(|w| if descending { w[0] > w[1] } else { w[0] < w[1] }),
                "merged x must stay strictly ordered without duplicates"
            );
            let all_idx: Vec<usize> = (0..dx.len()).collect();
            let span = finite_span(ys);
            for &(mx, my) in markers {
                let py =
                    polyline_y_at(&dx, &dy, &all_idx, is_log, false, mx, my).expect("in range");
                let err = (py - my).abs() / span;
                assert!(
                    err <= max_share,
                    "err={err} > {max_share} at mx={mx} (py={py}, my={my})"
                );
            }
        };

    // Because both bracketing samples of every marker are emitted as full
    // float64 pairs and replace matching float32 grid points, marker error is
    // floating-point rounding only (<= 1e-12 of span).
    check_round_trip(
        &lin_x,
        &lin_y,
        false,
        &[(mx_dd, my_dd), (mx_kd, my_kd)],
        1e-12,
    );
    check_round_trip(&log_x, &log_y, true, &[(lmx, lmy)], 1e-12);
    check_round_trip(&lin_x, &off_y, false, &[(mx_dd, off_my)], 1e-12);
    check_round_trip(&desc_x, &desc_y, false, &[(dmx, dmy)], 1e-12);
}

#[test]
fn non_positive_values_on_log_axes_are_gaps_in_thinning_pins_and_encoding() {
    // 401-point sweep with log_y = true, y = 2e-5 except
    // y[199]=y[200]=y[202]=-1e-6 and y[201]=1e-6, with a marker at x = 201:
    // non-positive values are gaps so thinning must not take the stride,
    // no segment joins 198->201 or 201->203, and encoding writes GAP (NaN).
    let x: Vec<f64> = (0..401).map(f64::from).collect();
    let mut y = vec![2e-5; 401];
    y[199] = -1e-6;
    y[200] = -1e-6;
    y[201] = 1e-6;
    y[202] = -1e-6;
    let res = thinned(&x, &y, 120, false, true, &[201.0]);
    assert!(
        res.extras.is_empty(),
        "must not take stride across log_y gap"
    );
    assert_valid_thinning(&x, &y, &res.kept, 120, false, true);
    assert!(res.kept.contains(&198));
    assert!(res.kept.contains(&201));
    assert!(res.kept.contains(&203));
    assert!(res.kept.iter().any(|&i| i == 199 || i == 200));
    assert!(res.kept.contains(&202));
    // Verify through `super::json` that the encoded curve isolates 201 between
    // NaN gaps (never quantizing -1e-6 up to a positive value).
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "noise".to_string(),
            condition: 0,
            measure: "density".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "index".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "density".to_string(),
                        unit: "V/sqrt(Hz)".to_string(),
                        log: true,
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "density".to_string(),
                        x: x.clone(),
                        y: y.clone(),
                        ..Default::default()
                    }],
                    markers: vec![Marker {
                        x: 201.0,
                        y: 1e-6,
                        label: "isolated".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    let (_, extras_b64, dx, dy) = parse_and_decode_curve(&out, "density");
    assert!(extras_b64.is_none());
    let pos_201 = dx.iter().position(|&v| v == 201.0).expect("201 kept");
    assert!((dy[pos_201] - 1e-6).abs() <= 1e-12);
    assert!(
        dy[pos_201 - 1].is_nan(),
        "gap before 201 must encode as NaN"
    );
    assert!(dy[pos_201 + 1].is_nan(), "gap after 201 must encode as NaN");
    assert!(
        dy.iter().all(|&v| v.is_nan() || v > 0.0),
        "no non-positive decoded value on log_y"
    );

    // An all-positive smooth log_y curve keeps the stride, whereas a >1% dip
    // in log10(y) (tiny in linear y) falls back to `along`.
    let smooth_log_y: Vec<f64> = (0..401)
        .map(|i| 10f64.powf(-10.0 + 4.0 * f64::from(i) / 400.0))
        .collect();
    let stride = stride_indices(401, 120);
    assert_eq!(
        thinned(&x, &smooth_log_y, 120, false, true, &[]).kept,
        stride
    );
    let mut dipped = smooth_log_y;
    // Index 189 is dropped by the stride; drop it by 0.2 decades (> 1% of 4 decades).
    dipped[189] *= 10f64.powf(-0.2);
    let fell_back = thinned(&x, &dipped, 120, false, true, &[]);
    assert!(fell_back.extras.is_empty());
    assert_ne!(fell_back.kept, stride);
    assert!(fell_back.kept.contains(&189));

    // Non-positive x on a log_x axis is also treated as a gap in pins, thinning
    // and encoding.
    let mut lx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    lx[100] = 0.0;
    let ly = vec![10.0; 201];
    let log_x_gap = thinned(&lx, &ly, 120, true, false, &[lx[99], lx[101]]);
    assert!(log_x_gap.extras.is_empty());
    assert_valid_thinning(&lx, &ly, &log_x_gap.kept, 120, true, false);
    assert!(log_x_gap.kept.contains(&100));
}

#[test]
fn float64_extras_keep_precision_on_high_offset_sweeps_without_adding_equal_x() {
    let encode_one = |xs: &[f64], ys: &[f64], mx: f64, my: f64| -> String {
        let mut out = String::new();
        super::json(
            &[proto::CallFigure {
                test: "offset".to_string(),
                condition: 0,
                measure: "m".to_string(),
                figure: MessageField::some(Figure {
                    panels: vec![Panel {
                        x: MessageField::some(Axis {
                            label: "x".to_string(),
                            unit: "1".to_string(),
                            ..Default::default()
                        }),
                        y: MessageField::some(Axis {
                            label: "y".to_string(),
                            unit: "1".to_string(),
                            ..Default::default()
                        }),
                        curves: vec![Curve {
                            name: "c".to_string(),
                            x: xs.to_vec(),
                            y: ys.to_vec(),
                            ..Default::default()
                        }],
                        markers: vec![Marker {
                            x: mx,
                            y: my,
                            label: "mk".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            &[],
            &mut out,
        );
        out
    };

    // Case 2A: x[i] = 1e6 + 0.1*i, y[i] = 1e8 + 1e-6*i, marker at 1000019.95
    // (between dropped samples 199 and 200). With float64 extras, marker error
    // drops to floating-point rounding (~0 %) instead of worsening past the
    // bare stride's 0.00627 %.
    let x_a: Vec<f64> = (0..401).map(|i| 1e6 + 0.1 * f64::from(i)).collect();
    let y_a: Vec<f64> = (0..401).map(|i| 1e8 + 1e-6 * f64::from(i)).collect();
    let mx_a = 1_000_019.95_f64;
    let my_a = 1e8 + 199.5e-6;
    let out_a = encode_one(&x_a, &y_a, mx_a, my_a);
    let (_, ex_a, dx_a, dy_a) = parse_and_decode_curve(&out_a, "c");
    assert!(ex_a.is_some());
    assert!(dx_a.windows(2).all(|w| w[0] < w[1]));
    let all_a: Vec<usize> = (0..dx_a.len()).collect();
    let py_a = polyline_y_at(&dx_a, &dy_a, &all_a, false, false, mx_a, my_a).unwrap();
    let err_a = (py_a - my_a).abs() / finite_span(&y_a);
    assert!(err_a <= 1e-12, "case 2A err={err_a}");

    // Case 2B: x[i] = 1e6 + 0.02*i, constant y = 7, marker at sample 22.
    // The base 120-point float32 grid already holds 4 equal pairs (116 distinct
    // abscissae); merging sample 22 gives 121 points / 117 distinct (zero new
    // equal points added, monotonic non-decreasing).
    let x_b: Vec<f64> = (0..401).map(|i| 1e6 + 0.02 * f64::from(i)).collect();
    let y_b = vec![7.0; 401];
    let stride = stride_indices(401, 120);
    let base_f32: Vec<f64> = stride.iter().map(|&i| f64::from(x_b[i] as f32)).collect();
    let mut base_dedup = base_f32.clone();
    base_dedup.dedup();
    assert_eq!(base_f32.len(), 120);
    assert_eq!(base_dedup.len(), 116);
    let out_b = encode_one(&x_b, &y_b, x_b[22], 7.0);
    let (_, ex_b, dx_b, dy_b) = parse_and_decode_curve(&out_b, "c");
    assert!(ex_b.is_some());
    assert_eq!(dx_b.len(), 121);
    assert_eq!(dy_b.len(), 121);
    assert!(dx_b.windows(2).all(|w| w[0] <= w[1]));
    let mut merged_dedup = dx_b.clone();
    merged_dedup.dedup();
    assert_eq!(merged_dedup.len(), 117);
    assert!(dx_b.contains(&x_b[22]));

    // Marker between kept 61 and dropped 62, when kept 61 and kept 64 both
    // round to 1000001.25_f32: positional merge replaces ONLY kept 61 with
    // exact x[61], inserts exact x[62] after it, and keeps grid point 64
    // (1000001.25_f32) intact without discarding any neighbour sample.
    let mx_b2 = 0.5 * (x_b[61] + x_b[62]);
    let out_b2 = encode_one(&x_b, &y_b, mx_b2, 7.0);
    let (_, _, dx_b2, _) = parse_and_decode_curve(&out_b2, "c");
    assert_eq!(dx_b2.len(), 121);
    assert!(dx_b2.windows(2).all(|w| w[0] <= w[1]));
    let p61 = dx_b2.iter().position(|&v| v == x_b[61]).expect("61");
    assert_eq!(dx_b2[p61 + 1], x_b[62]);
    assert_eq!(dx_b2[p61 + 2], 1_000_001.25_f64);

    // Reviewer case 1: x[i] = 1e6 + 0.02*i with markers at dropped samples 1
    // and 399 must preserve both unmarked endpoints (0 and 400) even though
    // x[1] rounds to x[0]'s float32 and x[399] rounds to x[400]'s float32.
    let mut out_ends = String::new();
    super::json(
        &[proto::CallFigure {
            test: "offset".to_string(),
            condition: 0,
            measure: "m".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "x".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "y".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "c".to_string(),
                        x: x_b.clone(),
                        y: (0..401).map(f64::from).collect(),
                        ..Default::default()
                    }],
                    markers: vec![
                        Marker {
                            x: x_b[1],
                            y: 1.0,
                            label: "m1".to_string(),
                            ..Default::default()
                        },
                        Marker {
                            x: x_b[399],
                            y: 399.0,
                            label: "m399".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out_ends,
    );
    let (_, _, dx_ends, dy_ends) = parse_and_decode_curve(&out_ends, "c");
    assert_eq!(dx_ends.len(), 122);
    assert_eq!(dx_ends[0], 1e6);
    assert_eq!(dy_ends[0], 0.0);
    assert_eq!(dx_ends[1], x_b[1]);
    assert_eq!(dy_ends[1], 1.0);
    assert_eq!(dx_ends[120], x_b[399]);
    assert_eq!(dy_ends[120], 399.0);
    assert_eq!(dx_ends[121], 1_000_008.0);
    assert_eq!(dy_ends[121], 400.0);

    // Reviewer case 2: descending sweep x[i] = 1e6 + 0.00001*(400 - i) where
    // all 120 grid samples round to 1e6_f32; a marker between dropped 21 and
    // 22 keeps all 120 grid points plus both extras in descending sweep order.
    let x_desc_fine: Vec<f64> = (0..401)
        .map(|i| 1e6 + 0.00001 * f64::from(400 - i))
        .collect();
    let y_desc_fine: Vec<f64> = (0..401).map(f64::from).collect();
    assert!(x_desc_fine.iter().all(|&v| v as f32 == 1e6_f32));
    let mx_df = 0.5 * (x_desc_fine[21] + x_desc_fine[22]);
    let out_df = encode_one(&x_desc_fine, &y_desc_fine, mx_df, 21.5);
    let (_, _, dx_df, dy_df) = parse_and_decode_curve(&out_df, "c");
    assert_eq!(dx_df.len(), 122);
    assert_eq!(dy_df[0], 0.0);
    assert_eq!(dx_df[7], x_desc_fine[21]);
    assert_eq!(dy_df[7], 21.0);
    assert_eq!(dx_df[8], x_desc_fine[22]);
    assert_eq!(dy_df[8], 22.0);
    assert!(dx_df[7] > dx_df[8], "must keep descending sweep order");
    assert_eq!(dy_df[121], 400.0);

    // Reviewer case 3: log_x sweep whose early positive samples underflow to
    // 0 in float32 (including 7.08e-46 at sample 17): positional merge keeps
    // every grid point in place and places pinned samples at exact float64.
    let x_tiny: Vec<f64> = (0..201)
        .map(|i| 10f64.powf(-46.0 + 0.05 * f64::from(i)))
        .collect();
    let y_tiny: Vec<f64> = (0..201).map(f64::from).collect();
    assert_eq!(x_tiny[15] as f32, 0.0);
    assert_eq!(x_tiny[16] as f32, 0.0);
    assert!((x_tiny[17] - 7.08e-46).abs() < 1e-48);
    let mut out_tiny = String::new();
    super::json(
        &[proto::CallFigure {
            test: "tiny".to_string(),
            condition: 0,
            measure: "m".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "x".to_string(),
                        unit: "1".to_string(),
                        log: true,
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "y".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "c".to_string(),
                        x: x_tiny.clone(),
                        y: y_tiny.clone(),
                        ..Default::default()
                    }],
                    markers: vec![
                        Marker {
                            x: 10f64.powf(0.5 * (x_tiny[15].log10() + x_tiny[16].log10())),
                            y: 15.5,
                            label: "underflow".to_string(),
                            ..Default::default()
                        },
                        Marker {
                            x: x_tiny[17],
                            y: 17.0,
                            label: "at17".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out_tiny,
    );
    let (_, _, dx_tiny, dy_tiny) = parse_and_decode_curve(&out_tiny, "c");
    assert_eq!(dx_tiny.len(), 121); // 15 replaces k=9, 16 inserts after k=9, 17 replaces k=10
    assert!(dx_tiny[..9].iter().all(|&v| v == 0.0));
    assert_eq!(dx_tiny[9], x_tiny[15]);
    assert_eq!(dy_tiny[9], 15.0);
    assert_eq!(dx_tiny[10], x_tiny[16]);
    assert_eq!(dy_tiny[10], 16.0);
    assert_eq!(dx_tiny[11], x_tiny[17]);
    assert_eq!(dy_tiny[11], 17.0);
    assert!(dx_tiny.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn both_bracketing_samples_stay_full_precision_on_multi_decade_log_y_curves() {
    // 12-decade log_y curve (1e-12 to 1.0, linear in log10(y) so stride passes
    // cleanly) with a marker at x = 198.5 between kept stride sample 198 and
    // dropped sample 199 (near 1e-6). Linear uint16 quantization collapses
    // y[198] (~8.71e-7) to 1e-12, which would put the midpoint ~25 % of the
    // 12-decade drawn span off; keeping both 198 and 199 in float64 extras
    // replaces the quantized grid point 198 and keeps error <= 1e-12.
    let x: Vec<f64> = (0..401).map(f64::from).collect();
    let y: Vec<f64> = (0..401)
        .map(|i| 10f64.powf(-12.0 + 12.0 * f64::from(i) / 400.0))
        .collect();
    let stride = stride_indices(401, 120);
    assert!(stride.contains(&198) && !stride.contains(&199));
    let mx = 198.5_f64;
    let my = 10f64.powf(0.5 * (y[198].log10() + y[199].log10()));
    let th = thinned(&x, &y, 120, false, true, &[mx]);
    assert_eq!(th.kept, stride);
    assert_eq!(th.extras, vec![198, 199]);

    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "noise".to_string(),
            condition: 0,
            measure: "density".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "index".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "density".to_string(),
                        unit: "V/sqrt(Hz)".to_string(),
                        log: true,
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "density".to_string(),
                        x,
                        y,
                        ..Default::default()
                    }],
                    markers: vec![Marker {
                        x: mx,
                        y: my,
                        label: "mid".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    let (_, ex, dx, dy) = parse_and_decode_curve(&out, "density");
    assert_eq!(decode_base64(ex.as_deref().unwrap()).len(), 36); // 2 x 18 bytes
    assert_eq!(dx.len(), 121); // 198 replaced, 199 inserted
    assert!(dx.windows(2).all(|w| w[0] < w[1]));
    let all_idx: Vec<usize> = (0..dx.len()).collect();
    let py = polyline_y_at(&dx, &dy, &all_idx, false, true, mx, my).unwrap();
    let log_err = (py.log10() - my.log10()).abs() / 12.0;
    assert!(log_err <= 1e-12, "12-decade log_y err={log_err}");
}

#[test]
fn marker_at_curve_end_replaces_rounded_f32_abscissa() {
    // Mirror-bank shape: sweep ends at 3.2999999999999736 V, whose f32 rounding
    // falls short at 3.299999952316284 V. With the kept end sample in float64
    // extras, the merged curve reaches the exact double marker with 0 distance.
    let end_x = 3.2999999999999736_f64;
    assert!((end_x as f32 as f64) < end_x);
    let x: Vec<f64> = (0..401)
        .map(|i| {
            if i == 400 {
                end_x
            } else {
                f64::from(i) * end_x / 400.0
            }
        })
        .collect();
    let y: Vec<f64> = x.iter().map(|&v| 0.95 + 0.025 * v).collect();
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "output_range".to_string(),
            condition: 7,
            measure: "curve".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "output voltage".to_string(),
                        unit: "V".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "current / nominal".to_string(),
                        unit: "A/A".to_string(),
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "outd".to_string(),
                        x,
                        y: y.clone(),
                        collection: "outputs".to_string(),
                        key: Some("outd".to_string()),
                        ..Default::default()
                    }],
                    markers: vec![Marker {
                        x: end_x,
                        y: y[400],
                        label: "outd high".to_string(),
                        field: "outputs.high".to_string(),
                        key: Some("outd".to_string()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    let (_, ex, dx, dy) = parse_and_decode_curve(&out, "outd");
    assert_eq!(decode_base64(ex.as_deref().unwrap()).len(), 18);
    assert_eq!(dx.len(), 120); // replaced the end grid point without duplicating it
    assert_eq!(dx.last().copied(), Some(end_x));
    assert_eq!(dy.last().copied(), Some(y[400]));
    assert!(dx.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn keyed_curves_pin_only_their_own_members_and_unkeyed_markers() {
    // 1. Shared-stride panel: two collections sharing key "outa", sibling "outb",
    // empty key "", a member "outc" with no marker, and an unkeyed curve.
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) / 400.0).collect();
    let y: Vec<f64> = x.iter().map(|&v| 0.5 + 0.5 * v).collect();
    let stride = stride_indices(401, 120);
    // Pick distinct dropped sample indices for each marker.
    let (ia, ib, ialt, iempty, iunkeyed) = (21, 51, 102, 152, 200);
    for &i in &[ia, ib, ialt, iempty, iunkeyed] {
        assert!(!stride.contains(&i), "expected dropped index {i}");
    }
    let markers = vec![
        Marker {
            x: x[ia],
            y: y[ia],
            label: "outa".to_string(),
            field: "outputs.low".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Marker {
            x: x[ib],
            y: y[ib],
            label: "outb".to_string(),
            field: "outputs.low".to_string(),
            key: Some("outb".to_string()),
            ..Default::default()
        },
        Marker {
            x: x[ialt],
            y: y[ialt],
            label: "alt outa".to_string(),
            field: "alt_outputs.low".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Marker {
            x: x[iempty],
            y: y[iempty],
            label: "empty".to_string(),
            field: "outputs".to_string(),
            key: Some(String::new()),
            ..Default::default()
        },
        Marker {
            x: x[iunkeyed],
            y: y[iunkeyed],
            label: "shared".to_string(),
            field: "gain".to_string(),
            ..Default::default()
        },
    ];
    let make_curves = |xs: &[f64], ys: &[f64]| {
        vec![
            Curve {
                name: "plain".to_string(),
                x: xs.to_vec(),
                y: ys.to_vec(),
                ..Default::default()
            },
            Curve {
                name: "outa".to_string(),
                x: xs.to_vec(),
                y: ys.to_vec(),
                collection: "outputs".to_string(),
                key: Some("outa".to_string()),
                ..Default::default()
            },
            Curve {
                name: "outb".to_string(),
                x: xs.to_vec(),
                y: ys.to_vec(),
                collection: "outputs".to_string(),
                key: Some("outb".to_string()),
                ..Default::default()
            },
            Curve {
                name: "alt_outa".to_string(),
                x: xs.to_vec(),
                y: ys.to_vec(),
                collection: "alt_outputs".to_string(),
                key: Some("outa".to_string()),
                ..Default::default()
            },
            Curve {
                name: "empty_key".to_string(),
                x: xs.to_vec(),
                y: ys.to_vec(),
                collection: "outputs".to_string(),
                key: Some(String::new()),
                ..Default::default()
            },
        ]
    };
    let mut out_stride = String::new();
    super::json(
        &[proto::CallFigure {
            test: "range".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![
                    Panel {
                        x: MessageField::some(Axis {
                            label: "x".to_string(),
                            unit: "V".to_string(),
                            ..Default::default()
                        }),
                        y: MessageField::some(Axis {
                            label: "y".to_string(),
                            unit: "1".to_string(),
                            ..Default::default()
                        }),
                        curves: make_curves(&x, &y),
                        markers: markers.clone(),
                        ..Default::default()
                    },
                    // Panel with only keyed markers for outb: outc gets no extras at all.
                    Panel {
                        x: MessageField::some(Axis {
                            label: "x".to_string(),
                            unit: "V".to_string(),
                            ..Default::default()
                        }),
                        y: MessageField::some(Axis {
                            label: "y".to_string(),
                            unit: "1".to_string(),
                            ..Default::default()
                        }),
                        curves: vec![Curve {
                            name: "outc".to_string(),
                            x: x.clone(),
                            y: y.clone(),
                            collection: "outputs".to_string(),
                            key: Some("outc".to_string()),
                            ..Default::default()
                        }],
                        markers: vec![markers[1].clone()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out_stride,
    );
    let extra_xs = |json: &str, name: &str| -> Vec<f64> {
        let (_, ex, _, _) = parse_and_decode_curve(json, name);
        let Some(b64) = ex else {
            return Vec::new();
        };
        decode_base64(&b64)
            .chunks_exact(18)
            .map(|c| f64::from_le_bytes(c[2..10].try_into().unwrap()))
            .collect()
    };
    assert_eq!(
        extra_xs(&out_stride, "plain"),
        vec![x[ia], x[ib], x[ialt], x[iempty], x[iunkeyed]]
    );
    assert_eq!(extra_xs(&out_stride, "outa"), vec![x[ia], x[iunkeyed]]);
    assert_eq!(extra_xs(&out_stride, "outb"), vec![x[ib], x[iunkeyed]]);
    assert_eq!(
        extra_xs(&out_stride, "alt_outa"),
        vec![x[ialt], x[iunkeyed]]
    );
    assert_eq!(
        extra_xs(&out_stride, "empty_key"),
        vec![x[iempty], x[iunkeyed]]
    );
    assert_eq!(extra_xs(&out_stride, "outc"), Vec::<f64>::new());

    // 2. `along` fallback (uneven x ramp): keyed curves pin only their own
    // member's marker and unkeyed markers, never sibling members' or other
    // collections' markers.
    let ux: Vec<f64> = (0..401).map(|i| (f64::from(i) / 400.0).powi(2)).collect();
    let uy = ux.clone();
    let unpinned = along(&ux, &uy, 120, &[]);
    let free: Vec<usize> = (10..390).filter(|i| !unpinned.contains(i)).collect();
    let (ua, ub, ualt, uunkeyed) = (free[0], free[20], free[40], free[60]);
    let along_markers = vec![
        Marker {
            x: ux[ua],
            y: uy[ua],
            label: "outa".to_string(),
            field: "outputs.low".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Marker {
            x: ux[ub],
            y: uy[ub],
            label: "outb".to_string(),
            field: "outputs.low".to_string(),
            key: Some("outb".to_string()),
            ..Default::default()
        },
        Marker {
            x: ux[ualt],
            y: uy[ualt],
            label: "alt outa".to_string(),
            field: "alt_outputs.low".to_string(),
            key: Some("outa".to_string()),
            ..Default::default()
        },
        Marker {
            x: ux[uunkeyed],
            y: uy[uunkeyed],
            label: "shared".to_string(),
            field: "gain".to_string(),
            ..Default::default()
        },
    ];
    let mut out_along = String::new();
    super::json(
        &[proto::CallFigure {
            test: "range".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "x".to_string(),
                        unit: "V".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "y".to_string(),
                        unit: "1".to_string(),
                        ..Default::default()
                    }),
                    curves: make_curves(&ux, &uy),
                    markers: along_markers,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out_along,
    );
    let has_f32 = |xs: &[f64], idx: usize| xs.contains(&f64::from(ux[idx] as f32));
    let (_, ex_p, dx_p, _) = parse_and_decode_curve(&out_along, "plain");
    let (_, ex_a, dx_a, _) = parse_and_decode_curve(&out_along, "outa");
    let (_, ex_b, dx_b, _) = parse_and_decode_curve(&out_along, "outb");
    let (_, ex_alt, dx_alt, _) = parse_and_decode_curve(&out_along, "alt_outa");
    assert!(ex_p.is_none() && ex_a.is_none() && ex_b.is_none() && ex_alt.is_none());
    // Plain unkeyed curve pins all four markers.
    assert!(
        has_f32(&dx_p, ua)
            && has_f32(&dx_p, ub)
            && has_f32(&dx_p, ualt)
            && has_f32(&dx_p, uunkeyed)
    );
    // Keyed curves pin only their own member + unkeyed marker.
    assert!(has_f32(&dx_a, ua) && has_f32(&dx_a, uunkeyed));
    assert!(!has_f32(&dx_a, ub) && !has_f32(&dx_a, ualt));
    assert!(has_f32(&dx_b, ub) && has_f32(&dx_b, uunkeyed));
    assert!(!has_f32(&dx_b, ua) && !has_f32(&dx_b, ualt));
    assert!(has_f32(&dx_alt, ualt) && has_f32(&dx_alt, uunkeyed));
    assert!(!has_f32(&dx_alt, ua) && !has_f32(&dx_alt, ub));
}

#[test]
fn keyed_curve_pins_markers_on_indexed_paths_after_its_collection() {
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) * 100.0 / 400.0).collect();
    let y: Vec<f64> = x.iter().map(|&v| (-v / 20.0).exp()).collect();
    let stride = stride_indices(401, 120);
    let dropped: Vec<usize> = (10..390).filter(|i| !stride.contains(i)).collect();
    let (ia, ib) = (dropped[0], dropped[20]);
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "step".to_string(),
            condition: 0,
            measure: "response".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "time".to_string(),
                        unit: "ns".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "error".to_string(),
                        unit: "%".to_string(),
                        ..Default::default()
                    }),
                    curves: vec![
                        Curve {
                            name: "outa".to_string(),
                            x: x.clone(),
                            y: y.clone(),
                            collection: "outputs".to_string(),
                            key: Some("outa".to_string()),
                            ..Default::default()
                        },
                        Curve {
                            name: "outb".to_string(),
                            x: x.clone(),
                            y: y.clone(),
                            collection: "outputs".to_string(),
                            key: Some("outb".to_string()),
                            ..Default::default()
                        },
                    ],
                    markers: vec![
                        Marker {
                            x: x[ia],
                            y: y[ia],
                            label: "0.2%".to_string(),
                            field: "outputs.settling[1]".to_string(),
                            key: Some("outa".to_string()),
                            ..Default::default()
                        },
                        Marker {
                            x: x[ib],
                            y: y[ib],
                            label: "0.2%".to_string(),
                            field: "outputs.settling[1]".to_string(),
                            key: Some("outb".to_string()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    let extra_xs = |name: &str| -> Vec<f64> {
        let (_, ex, _, _) = parse_and_decode_curve(&out, name);
        let Some(b64) = ex else {
            return Vec::new();
        };
        decode_base64(&b64)
            .chunks_exact(18)
            .map(|c| f64::from_le_bytes(c[2..10].try_into().unwrap()))
            .collect()
    };
    assert_eq!(extra_xs("outa"), vec![x[ia]]);
    assert_eq!(extra_xs("outb"), vec![x[ib]]);
}

#[test]
fn opening_ranges_reach_json_and_absence_is_byte_identical() {
    // Without opening ranges, encoding is byte-identical to the pre-opening-range
    // wire format (pinned full JSON payload).
    const PINNED_WITHOUT_OPEN: &str = concat!(
        ",\"fg\":{",
        "\"ax\":[\"AACAPwAAIEEAAMhC\"],",
        "\"h\":[{\"sx\":0,\"cap\":\"gain is the gain at the lowest frequency.\",",
        "\"f\":[[\"gain\",0,\"y\"]],\"a\":[[[\"frequency\",\"Hz\",1],[\"gain\",\"dB\",0]]]}],",
        "\"calls\":{\"response/0/gain\":{\"e\":\"\",\"h\":0,\"p\":[{",
        "\"c\":[[\"gain\",0,\"q\",0,34,\"/v+VlgAA\"]],",
        "\"m\":[[1,34,\"gain\",\"gain\"]],\"r\":[]}]}}}"
    );
    let base_fig = figure(0);
    let mut base_out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "response".to_string(),
            condition: 0,
            measure: "gain".to_string(),
            figure: MessageField::some(base_fig.clone()),
            ..Default::default()
        }],
        &[],
        &mut base_out,
    );
    assert_eq!(base_out, PINNED_WITHOUT_OPEN);

    // Per-panel opening ranges sit on each panel and vary across conditions
    // without breaking shared-frame deduplication (`h`).
    let mut c0 = base_fig.clone();
    c0.panels[0].open_x = MessageField::some(OpenRange {
        low: 1.0,
        high: 10.0,
        ..Default::default()
    });
    c0.panels[0].open_y = MessageField::some(OpenRange {
        low: 18.0,
        high: 36.0,
        ..Default::default()
    });
    let mut c1 = figure(1);
    c1.panels[0].open_y = MessageField::some(OpenRange {
        low: 15.0,
        high: 35.0,
        ..Default::default()
    });
    let mut per_panel = String::new();
    super::json(
        &[
            proto::CallFigure {
                test: "response".to_string(),
                condition: 0,
                measure: "gain".to_string(),
                figure: MessageField::some(c0),
                ..Default::default()
            },
            proto::CallFigure {
                test: "response".to_string(),
                condition: 1,
                measure: "gain".to_string(),
                figure: MessageField::some(c1),
                ..Default::default()
            },
        ],
        &[],
        &mut per_panel,
    );
    // Both conditions share one frame entry `h: 0`.
    assert_eq!(per_panel.matches("\"h\":0").count(), 2, "{per_panel}");
    assert!(per_panel.contains("\"ox\":[1,10]"), "{per_panel}");
    assert!(per_panel.contains("\"oy\":[18,36]"), "{per_panel}");
    assert!(per_panel.contains("\"oy\":[15,35]"), "{per_panel}");

    // Shared-x opening range lives on the call object (`"ox":[lo,hi]`).
    let mut sx = base_fig;
    sx.shared_x = true;
    sx.open_x = MessageField::some(OpenRange {
        low: 1.0,
        high: 10.0,
        ..Default::default()
    });
    let mut shared_out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "response".to_string(),
            condition: 0,
            measure: "gain".to_string(),
            figure: MessageField::some(sx),
            ..Default::default()
        }],
        &[],
        &mut shared_out,
    );
    assert!(
        shared_out.contains("\"response/0/gain\":{\"e\":\"\",\"h\":0,\"p\":["),
        "{shared_out}"
    );
    assert!(shared_out.contains("],\"ox\":[1,10]}"), "{shared_out}");
}

#[test]
fn thinning_inside_opening_x_range_keeps_fine_detail_and_exact_markers() {
    // 2000 samples over [0, 600] ns: 400 samples dense in [0, 5] ns with a
    // damped oscillation (less than 1 % of the x span), then sparse out to 600 ns.
    let mut x = Vec::with_capacity(2000);
    let mut y = Vec::with_capacity(2000);
    for i in 0..400 {
        let t = f64::from(i) * 5.0 / 399.0;
        x.push(t);
        y.push((-t / 1.2).exp() * (t * 4.0).cos());
    }
    for i in 1..=1600 {
        let t = 5.0 + f64::from(i) * 595.0 / 1600.0;
        x.push(t);
        y.push((-t / 1.2).exp() * (t * 4.0).cos());
    }
    let n = x.len();
    // Without open_x, thinning_with_open matches thinned identically.
    let plain = thinned(&x, &y, 120, false, false, &[1.234]);
    assert_eq!(
        thinned_with_open(&x, &y, 120, false, false, &[1.234], None, None),
        plain
    );
    // An opening range covering the whole sweep also matches thinned identically.
    assert_eq!(
        thinned_with_open(
            &x,
            &y,
            120,
            false,
            false,
            &[1.234],
            Some((0.0, 600.0)),
            None
        ),
        plain
    );

    // With open_x = (0, 5), the opened window gets its own 120-point detail,
    // while the whole sweep keeps its ends and structure and marker pins stay exact.
    let marker_x = 1.234;
    let opened = thinned_with_open(
        &x,
        &y,
        120,
        false,
        false,
        &[marker_x],
        Some((0.0, 5.0)),
        None,
    );
    assert_valid_thinning(&x, &y, &opened.kept, 240, false, false);
    assert_eq!((opened.kept[0], *opened.kept.last().unwrap()), (0, n - 1));
    let in_open = opened
        .kept
        .iter()
        .filter(|&&i| x[i] >= 0.0 && x[i] <= 5.0)
        .count();
    assert!(
        in_open >= 80,
        "expected dense detail inside 1 % open_x, got {in_open} points"
    );
    // Marker's bracketing samples are present in kept + extras.
    let mut merged = opened.kept.clone();
    merged.extend(&opened.extras);
    merged.sort_unstable();
    merged.dedup();
    let expected_pins = super::marker_pins(&x, &y, false, false, &[marker_x]);
    for p in expected_pins {
        assert!(merged.contains(&p), "missing marker pin {p}");
    }

    // Non-finite gap outside and inside open_x is never bridged.
    let mut with_gap = y.clone();
    with_gap[150] = f64::NAN;
    with_gap[900] = f64::NAN;
    let gapped = thinned_with_open(
        &x,
        &with_gap,
        120,
        false,
        false,
        &[],
        Some((0.0, 5.0)),
        None,
    );
    assert_valid_thinning(&x, &with_gap, &gapped.kept, 240, false, false);
    assert!(gapped.kept.contains(&150));
    assert!(gapped.kept.contains(&900));

    // Logarithmic x axis with narrow opening range keeps fine detail inside it.
    let lx: Vec<f64> = (0..1000)
        .map(|i| 10f64.powf(f64::from(i) * 6.0 / 999.0))
        .collect();
    let ly: Vec<f64> = lx.iter().map(|&f| (f.log10() * 8.0).sin()).collect();
    let log_opened = thinned_with_open(&lx, &ly, 120, true, false, &[], Some((100.0, 300.0)), None);
    assert_valid_thinning(&lx, &ly, &log_opened.kept, 240, true, false);
    let in_log_open = log_opened
        .kept
        .iter()
        .filter(|&&i| lx[i] >= 100.0 && lx[i] <= 300.0)
        .count();
    assert!(
        in_log_open >= 50,
        "expected dense detail inside log open_x, got {in_log_open}"
    );
}

#[test]
fn thinning_inside_opening_y_range_keeps_flat_stretches_and_small_settling_faithful() {
    // Preamp recovery shape on an uneven transient grid:
    // - 0..5 ns: flat at 0 V (with tiny 1e-9 V solver noise)
    // - 5..10 ns: large -0.93 V swing (whole span ~0.94 V)
    // - 10..50 ns: small settling from +12 mV toward +10 mV with a 1.5 mV dip
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..80 {
        let t = f64::from(i) * 5.0 / 79.0;
        x.push(t);
        y.push(if i % 2 == 0 { 1e-9 } else { -1e-9 });
    }
    // Steep drop and recovery pulse spanning -0.93 V with dense adaptive steps.
    for i in 1..=350 {
        let u = f64::from(i) / 350.0;
        let t = 5.0 + 5.0 * u;
        let pulse = -(std::f64::consts::PI * u).sin().powf(0.45) * 0.93;
        x.push(t);
        y.push(pulse);
    }
    // Recovery tail inside [-5 mV, 16 mV]: smooth exponential + small ripple.
    for i in 1..=200 {
        let u = f64::from(i) / 200.0;
        let t = 10.0 + 40.0 * u * u;
        let settle = 0.010 + 0.004 * (-(t - 10.0) / 8.0).exp() * ((t - 10.0) * 0.7).cos();
        x.push(t);
        y.push(settle);
    }
    let open_y = (-0.005, 0.016);
    let win_sy = open_y.1 - open_y.0;
    let marker_x = 12.5;
    let marker_y = polyline_y_at(
        &x,
        &y,
        &(0..x.len()).collect::<Vec<_>>(),
        false,
        false,
        marker_x,
        0.01,
    )
    .unwrap();

    // Whole-curve thinning alone allows multi-mV error inside the 21 mV window.
    let plain = thinned(&x, &y, 120, false, false, &[marker_x]);
    // Opening range covering the whole curve stays identical to `thinned`.
    assert_eq!(
        thinned_with_open(
            &x,
            &y,
            120,
            false,
            false,
            &[marker_x],
            None,
            Some((-1.0, 0.1))
        ),
        plain
    );

    let opened = thinned_with_open(&x, &y, 120, false, false, &[marker_x], None, Some(open_y));
    assert_valid_thinning(&x, &y, &opened.kept, 240, false, false);

    // Every sample inside `open_y` stays well within 1 % of `open_y`'s span of
    // the kept polyline.
    let mut worst_in_win = 0.0_f64;
    for pair in opened.kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let dx = x[b] - x[a];
        for i in (a + 1)..b {
            if y[i] >= open_y.0 && y[i] <= open_y.1 {
                let expected = y[a] + (y[b] - y[a]) * (x[i] - x[a]) / dx;
                worst_in_win = worst_in_win.max((y[i] - expected).abs() / win_sy);
            }
        }
    }
    assert!(
        worst_in_win <= 0.01,
        "max error inside open_y = {worst_in_win} > 1 % of window span"
    );

    // The 0..5 ns flat stretch stays flat at 0 V (no false ramp into the pulse).
    for &t_probe in &[0.5, 1.5, 2.5, 3.5, 4.5, 4.95] {
        let drawn = polyline_y_at(&x, &y, &opened.kept, false, false, t_probe, 0.0).unwrap();
        assert!(
            drawn.abs() <= 1e-5,
            "flat stretch drifted at t={t_probe}: drawn={drawn}"
        );
    }

    // Marker neighbours stay exact.
    let drawn_mk = polyline_y_at(&x, &y, &opened.kept, false, false, marker_x, marker_y).unwrap();
    assert!((drawn_mk - marker_y).abs() <= 1e-12);

    // Through `super::json`, Panel.open_y drives opening-window thinning end to end.
    let mut shown = figure(0);
    shown.panels[0].x.as_option_mut().expect("x").log = false;
    shown.panels[0].open_y = MessageField::some(OpenRange {
        low: open_y.0,
        high: open_y.1,
        ..Default::default()
    });
    shown.panels[0].markers.clear();
    shown.panels[0].curves = vec![Curve {
        name: "output".to_string(),
        x: x.clone(),
        y: y.clone(),
        ..Default::default()
    }];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "recovery".to_string(),
            condition: 0,
            measure: "output".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    let (_, _, dec_x, dec_y) = parse_and_decode_curve(&out, "output");
    let dec_all: Vec<usize> = (0..dec_x.len()).collect();
    for &t_probe in &[1.0, 2.5, 4.5] {
        let v = polyline_y_at(&dec_x, &dec_y, &dec_all, false, false, t_probe, 0.0).unwrap();
        assert!(
            v.abs() < 1e-4,
            "encoded flat stretch drifted at {t_probe}: {v}"
        );
    }

    // Even sweep: a 3 mV bump on a 1 V ramp (0.3 % of whole span) keeps the
    // shared stride without `open_y`, but refines when opened on [-5 mV, 20 mV]
    // (12 % of window span) while preserving exact marker extras; a clean ramp
    // without the bump keeps the shared stride untouched.
    let ex: Vec<f64> = (0..401).map(|i| f64::from(i) / 400.0).collect();
    let clean_y: Vec<f64> = ex.clone();
    let stride = stride_indices(401, 120);
    let bump_idx = (1..20)
        .find(|i| !stride.contains(i))
        .expect("dropped in window");
    let mut bumped_y = clean_y.clone();
    bumped_y[bump_idx] += 0.003;
    let clean_plain = thinned(&ex, &clean_y, 120, false, false, &[0.501]);
    assert_eq!(
        thinned_with_open(
            &ex,
            &clean_y,
            120,
            false,
            false,
            &[0.501],
            None,
            Some((-0.005, 0.020))
        ),
        clean_plain
    );
    let bump_plain = thinned(&ex, &bumped_y, 120, false, false, &[0.501]);
    assert_eq!(bump_plain.kept, stride, "0.3 % bump stays on whole stride");
    let bump_open = thinned_with_open(
        &ex,
        &bumped_y,
        120,
        false,
        false,
        &[0.501],
        None,
        Some((-0.005, 0.020)),
    );
    assert!(bump_open.kept.contains(&bump_idx), "12 % window bump kept");
    assert_eq!(bump_open.extras, bump_plain.extras);

    // Shoot-through segment with no sample inside `open_y`: crossing endpoints
    // are still kept.
    let sx: Vec<f64> = (0..300).map(|i| f64::from(i) / 299.0).collect();
    let mut sy = vec![1.0; 300];
    sy[150] = -1.0;
    sy[151] = -1.0;
    let shoot = thinned_with_open(&sx, &sy, 120, false, false, &[], None, Some((-0.01, 0.01)));
    assert_valid_thinning(&sx, &sy, &shoot.kept, 240, false, false);
    assert!(shoot.kept.contains(&149) && shoot.kept.contains(&150));
    assert!(shoot.kept.contains(&151) && shoot.kept.contains(&152));

    // Logarithmic y axis with `open_y` and a non-positive gap: never bridges
    // the gap and stays within 1 % of the opening log decade.
    let lx: Vec<f64> = (0..500).map(|i| (f64::from(i) / 499.0).powi(2)).collect();
    let mut ly: Vec<f64> = (0..500)
        .map(|i| {
            let u = f64::from(i) / 499.0;
            let dec = -6.0
                + 6.0 * u
                + if u > 0.3 && u < 0.6 {
                    0.08 * (u * 50.0).sin()
                } else {
                    0.0
                };
            10f64.powf(dec)
        })
        .collect();
    ly[220] = 0.0; // non-positive gap on log y
    let log_y_open = thinned_with_open(&lx, &ly, 120, false, true, &[], None, Some((1e-4, 1e-3)));
    assert_valid_thinning(&lx, &ly, &log_y_open.kept, 240, false, true);
    assert!(log_y_open.kept.contains(&220));
    let mut worst_log = 0.0_f64;
    for pair in log_y_open.kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if ly[a] <= 0.0 || ly[b] <= 0.0 {
            continue;
        }
        let dx = lx[b] - lx[a];
        let (ya, yb) = (ly[a].log10(), ly[b].log10());
        for i in (a + 1)..b {
            if ly[i] >= 1e-4 && ly[i] <= 1e-3 {
                let expected = ya + (yb - ya) * (lx[i] - lx[a]) / dx;
                worst_log = worst_log.max((ly[i].log10() - expected).abs() / 1.0);
            }
        }
    }
    assert!(worst_log <= 0.01, "worst log-y window err={worst_log}");

    // Combined open_x and open_y: keeps dense detail inside open_x and stays
    // within 1 % of open_y inside the 2D box.
    let mut bx = Vec::with_capacity(600);
    let mut by = Vec::with_capacity(600);
    for i in 0..200 {
        let t = f64::from(i) * 20.0 / 199.0;
        bx.push(t);
        by.push(0.005 + 0.004 * (t * 0.6).sin());
    }
    for i in 1..=400 {
        let u = f64::from(i) / 400.0;
        let t = 20.0 + 580.0 * u;
        bx.push(t);
        by.push(-0.9 * (std::f64::consts::PI * u).sin());
    }
    let both = thinned_with_open(
        &bx,
        &by,
        120,
        false,
        false,
        &[],
        Some((0.0, 20.0)),
        Some((-0.01, 0.02)),
    );
    assert_valid_thinning(&bx, &by, &both.kept, 240, false, false);
    let in_box = both.kept.iter().filter(|&&i| bx[i] <= 20.0).count();
    assert!(
        in_box >= 50,
        "expected dense detail in 2D window, got {in_box}"
    );
    let mut worst_2d = 0.0_f64;
    for pair in both.kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let dx = bx[b] - bx[a];
        for i in (a + 1)..b {
            if bx[i] <= 20.0 && by[i] >= -0.01 && by[i] <= 0.02 {
                let expected = by[a] + (by[b] - by[a]) * (bx[i] - bx[a]) / dx;
                worst_2d = worst_2d.max((by[i] - expected).abs() / 0.03);
            }
        }
    }
    assert!(worst_2d <= 0.01, "worst 2D window err={worst_2d}");
}

#[test]
fn opening_window_refinement_rejects_false_shortcuts_and_prioritizes_largest_errors_at_exhaustion()
{
    // Finding 3(a): reviewer's exact construction. Evenly spaced x = 0..=238,
    // y = 0 except y[3] = 0.005 (outside open_y = [-20e-6, 0]), y[10] = -1/65533,
    // y[9] = y[11] = y[10]/2, y[237] = 0.5, y[238] = 1.0.
    // Whole-curve thinning keeps the even stride (0, 2, 4, ...), which drops
    // index 3 and draws a flat line at y = 0 across x in [2, 4] even though
    // the real curve leaves open_y up to +5 mV between x = 2 and x = 4.
    let x: Vec<f64> = (0..=238).map(f64::from).collect();
    let mut y = vec![0.0; 239];
    y[3] = 0.005;
    y[10] = -1.0 / 65533.0;
    y[9] = y[10] / 2.0;
    y[11] = y[10] / 2.0;
    y[237] = 0.5;
    y[238] = 1.0;
    let open_y = (-20e-6, 0.0);
    let plain = thinned(&x, &y, 120, false, false, &[]);
    assert!(!plain.kept.contains(&3), "whole-curve stride drops index 3");
    let opened = thinned_with_open(&x, &y, 120, false, false, &[], None, Some(open_y));
    assert_valid_thinning(&x, &y, &opened.kept, 240, false, false);
    assert!(
        opened.kept.contains(&3),
        "refinement must break the false flat shortcut across x=2..4 (kept={:?})",
        &opened.kept[..opened.kept.len().min(10)]
    );

    // Multi-sample excursion out of open_y where middle point is farthest out:
    // the flat shortcut between in-window endpoints must still be broken.
    let mut y_wide = vec![0.0; 239];
    y_wide[2] = 0.001;
    y_wide[3] = 0.005;
    y_wide[4] = 0.001;
    y_wide[237] = 0.5;
    y_wide[238] = 1.0;
    let opened_wide = thinned_with_open(&x, &y_wide, 120, false, false, &[], None, Some(open_y));
    assert_valid_thinning(&x, &y_wide, &opened_wide.kept, 240, false, false);
    // No kept segment may lie flat at y = 0 across x = 3 where the real curve is +5 mV.
    let at_3 = polyline_y_at(&x, &y_wide, &opened_wide.kept, false, false, 3.0, 0.005).unwrap();
    assert!(
        at_3 > 0.0,
        "shortcut stayed inside open_y at x=3 where real curve is +5 mV: at_3={at_3}"
    );

    // Shallow exit out of open_y between two boundary points: real curve is
    // absent from open_y across x=2..4 while shortcut lies along y=0, so error
    // is at least the full window span (1.0) and the shortcut is still broken.
    let mut y_shallow = vec![0.0; 239];
    y_shallow[3] = 0.005;
    y_shallow[237] = 0.5;
    y_shallow[238] = 1.0;
    let opened_shallow = thinned_with_open(
        &x,
        &y_shallow,
        120,
        false,
        false,
        &[],
        None,
        Some((-1.0, 0.0)),
    );
    assert!(
        opened_shallow.kept.contains(&3),
        "shallow excursion leaving open_y must break false visible shortcut"
    );

    // Sneaky exit where the shortcut stays inside open_y far past the real
    // curve's exit even though the dropped sample's own shortcut point is just
    // outside open_y.
    let mut y_sneaky = vec![0.006; 239];
    y_sneaky[2] = -0.005;
    y_sneaky[3] = 0.5;
    y_sneaky[4] = 0.006;
    y_sneaky[238] = 1.0;
    let opened_sneaky = thinned_with_open(
        &x,
        &y_sneaky,
        120,
        false,
        false,
        &[],
        None,
        Some((-1.0, 0.0)),
    );
    assert!(
        opened_sneaky.kept.contains(&3),
        "shortcut staying visible past real exit must be broken"
    );

    // 2D opening box where the real curve goes cleanly around the box while a
    // whole-curve shortcut cuts straight across it. With x = 0..=238, y = 5
    // everywhere except y[101] = 100 and y[238] = 20000, the whole-curve stride
    // drops 101 and draws (100, 5) -> (102, 5) straight through [100.5, 101.5]
    // x [2, 8] while the real segments miss the box completely.
    let mut y_over = vec![5.0; 239];
    y_over[101] = 100.0;
    y_over[237] = 10002.5;
    y_over[238] = 20000.0;
    let plain_over = thinned(&x, &y_over, 120, false, false, &[]);
    assert!(
        !plain_over.kept.contains(&101),
        "whole-curve stride should drop index 101"
    );
    let opened_over = thinned_with_open(
        &x,
        &y_over,
        120,
        false,
        false,
        &[],
        Some((100.5, 101.5)),
        Some((2.0, 8.0)),
    );
    assert!(
        opened_over.kept.contains(&101),
        "2D jump-over curve must break the false shortcut across the opening box"
    );
    let crosses_box = opened_over.kept.windows(2).any(|w| {
        super::clip_segment_to_box(
            x[w[0]],
            y_over[w[0]],
            x[w[1]],
            y_over[w[1]],
            (100.5, 101.5),
            (2.0, 8.0),
        )
        .is_some()
    });
    assert!(
        !crosses_box,
        "2D jump-over curve must not draw a false shortcut across the opening box"
    );

    // Finding 3(b): a dense oscillation that exhausts the second pass's 120-point
    // allowance stays within the 240-point cap, spends its allowance on the
    // largest errors first (large half before small half), and may leave error
    // above 1 % once the allowance is exhausted.
    let n = 1001usize;
    let ox: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let mut oy = Vec::with_capacity(n);
    for i in 0..n {
        if i >= 900 {
            oy.push(-((i - 900) as f64 / 100.0));
        } else if i < 450 {
            // 150 cycles of +/- 8 mV (large error in [-10 mV, 10 mV]).
            oy.push(0.008 * if i % 3 == 0 { 1.0 } else { -1.0 });
        } else {
            // 150 cycles of +/- 1 mV (smaller error in [-10 mV, 10 mV]).
            oy.push(0.001 * if i % 3 == 0 { 1.0 } else { -1.0 });
        }
    }
    let whole_osc = thinned(&ox, &oy, 120, false, false, &[]);
    let open_osc = thinned_with_open(
        &ox,
        &oy,
        120,
        false,
        false,
        &[],
        None,
        Some((-0.010, 0.010)),
    );
    assert_valid_thinning(&ox, &oy, &open_osc.kept, 240, false, false);
    assert_eq!(
        open_osc.kept.len(),
        whole_osc.kept.len() + 120,
        "dense oscillation should exhaust the 120-point second-pass allowance"
    );
    let added_large = open_osc
        .kept
        .iter()
        .filter(|&&i| i < 450 && !whole_osc.kept.contains(&i))
        .count();
    let added_small = open_osc
        .kept
        .iter()
        .filter(|&&i| (450..900).contains(&i) && !whole_osc.kept.contains(&i))
        .count();
    assert!(
        added_large > added_small * 4,
        "allowance must go to largest errors first: large={added_large}, small={added_small}"
    );
}

#[test]
fn curve_of_several_collections_encodes_and_pins_markers_for_all_collections() {
    let x: Vec<f64> = (0..401).map(|i| f64::from(i) * 100.0 / 400.0).collect();
    let y: Vec<f64> = x.iter().map(|&v| (-v / 20.0).exp()).collect();
    let stride = stride_indices(401, 120);
    let dropped: Vec<usize> = (10..390).filter(|i| !stride.contains(i)).collect();
    let (ia, ib, ic) = (dropped[0], dropped[15], dropped[30]);
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "range".to_string(),
            condition: 0,
            measure: "gain".to_string(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "time".to_string(),
                        unit: "ns".to_string(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "voltage".to_string(),
                        unit: "V".to_string(),
                        ..Default::default()
                    }),
                    curves: vec![
                        Curve {
                            name: "outa".to_string(),
                            x: x.clone(),
                            y: y.clone(),
                            collection: "outputs".to_string(),
                            more_collections: vec!["alt_outputs".to_string()],
                            key: Some("outa".to_string()),
                            ..Default::default()
                        },
                        Curve {
                            name: "outb".to_string(),
                            x: x.clone(),
                            y: y.clone(),
                            collection: "outputs".to_string(),
                            key: Some("outb".to_string()),
                            ..Default::default()
                        },
                    ],
                    markers: vec![
                        Marker {
                            x: x[ia],
                            y: y[ia],
                            label: "low".to_string(),
                            field: "outputs.low".to_string(),
                            key: Some("outa".to_string()),
                            ..Default::default()
                        },
                        Marker {
                            x: x[ib],
                            y: y[ib],
                            label: "alt".to_string(),
                            field: "alt_outputs.high".to_string(),
                            key: Some("outa".to_string()),
                            ..Default::default()
                        },
                        Marker {
                            x: x[ic],
                            y: y[ic],
                            label: "b".to_string(),
                            field: "outputs.low".to_string(),
                            key: Some("outb".to_string()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    // Multi-collection curve encodes its collections as an array; single-collection
    // curve keeps the plain string form unchanged.
    assert!(
        out.contains("[\"outputs\",\"alt_outputs\"],\"outa\""),
        "{out}"
    );
    assert!(out.contains(",\"outputs\",\"outb\""), "{out}");
    // outa pins markers from BOTH outputs and alt_outputs, and not outb's.
    let extra_xs = |name: &str| -> Vec<f64> {
        let (_, ex, _, _) = parse_and_decode_curve(&out, name);
        let Some(b64) = ex else {
            return Vec::new();
        };
        decode_base64(&b64)
            .chunks_exact(18)
            .map(|c| f64::from_le_bytes(c[2..10].try_into().unwrap()))
            .collect()
    };
    assert_eq!(extra_xs("outa"), vec![x[ia], x[ib]]);
    assert_eq!(extra_xs("outb"), vec![x[ic]]);
}

#[test]
fn shared_open_x_requires_identical_x_unit_and_scale() {
    let fig = Figure {
        shared_x: true,
        open_x: MessageField::some(OpenRange {
            low: 1.0,
            high: 2.0,
            ..Default::default()
        }),
        panels: vec![
            Panel {
                x: MessageField::some(Axis {
                    label: "vin".to_string(),
                    unit: "V".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Panel {
                x: MessageField::some(Axis {
                    label: "vin".to_string(),
                    unit: "mV".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Panel {
                x: MessageField::some(Axis {
                    label: "vin".to_string(),
                    unit: "V".to_string(),
                    log: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        super::panel_open_x(&fig, &fig.panels[0], false),
        Some((1.0, 2.0))
    );
    assert_eq!(super::panel_open_x(&fig, &fig.panels[1], false), None);
    assert_eq!(super::panel_open_x(&fig, &fig.panels[2], true), None);
}
