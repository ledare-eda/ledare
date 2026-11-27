//! The types' figures in the page's data.

use buffa::{EnumValue, Message, MessageField};
use figure_rust_proto::ledare::measurements::{
    Axis, Curve, CurveKind, FieldPlace, Figure, Marker, Panel, Side,
};
use spec_fixtures::protocol::response::Outcome;
use spec_fixtures::protocol::{Response, Responses};

use crate::figures::{along, thinned};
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
fn past_its_size_target_a_page_keeps_saved_curves_only_of_calls_without_a_figure() {
    let mut view = checked();
    let results = view.schematic.as_option_mut().expect("results");
    let call = |condition: u32, measure: &str| proto::CallCurves {
        test: "response".to_string(),
        condition,
        measure: measure.to_string(),
        ..Default::default()
    };
    results.curves = MessageField::some(proto::Curves {
        calls: vec![call(0, "gain"), call(0, "other")],
        ..Default::default()
    });
    let render = |target: usize| {
        let options = html::Options {
            size_target: Some(target),
            ..html::Options::default()
        };
        html::render(&view, &options, true, "results")
    };
    let whole = render(usize::MAX);
    assert!(whole.contains("\"response/0/gain\":{\"e\":\"\",\"a\":[]}"));
    let lean = render(1);
    assert!(!lean.contains("\"response/0/gain\":{\"e\":\"\",\"a\":[]}"));
    assert!(lean.contains("\"response/0/other\":{\"e\":\"\",\"a\":[]}"));
    // The figures stay.
    assert!(lean.contains("\"response/0/gain\":{\"e\":\"\",\"h\":0"));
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
/// `x` (or `log10(x)` when `log_x` is set). Returns the value closest to
/// `target_y` across any finite segment spanning `mx`.
fn polyline_y_at(
    x: &[f64],
    y: &[f64],
    kept: &[usize],
    log_x: bool,
    mx: f64,
    target_y: f64,
) -> Option<f64> {
    let tx = |v: f64| if log_x { v.log10() } else { v };
    let ok = |i: usize| x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite();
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
            y[a] + (y[b] - y[a]) * t
        };
        best = match best {
            Some(prev) if (prev - target_y).abs() <= (val - target_y).abs() => Some(prev),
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
/// strictly sorted and unique, ends kept, and no bridged non-finite gap.
fn assert_valid_thinning(x: &[f64], y: &[f64], kept: &[usize], most: usize, log_x: bool) {
    let n = x.len().min(y.len());
    assert!(kept.len() <= most, "{} > {most}", kept.len());
    assert_eq!((kept[0], *kept.last().unwrap()), (0, n - 1), "ends");
    assert!(kept.windows(2).all(|w| w[0] < w[1]), "not strictly sorted");
    let ok = |i: usize| x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite();
    for pair in kept.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if ok(a) && ok(b) {
            assert!(
                ((a + 1)..b).all(ok),
                "thinned curve bridged a non-finite gap between {a} and {b}"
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
    let kept = thinned(&x, &one, 120, true, &[]);
    assert_eq!(kept, expected_log);
    assert_eq!(kept, thinned(&x, &two, 120, true, &[]));
    assert_eq!((kept.len(), kept[0], kept[119]), (120, 0, 200));
    // Smooth curves keep the exact same shared stride even with markers.
    assert_eq!(thinned(&x, &one, 120, true, &[37.5, 4200.0]), expected_log);
    assert_eq!(thinned(&x, &two, 120, true, &[37.5, 4200.0]), expected_log);
    // A smooth linear sweep of a monotonic transfer curve keeps the same stride.
    let vin: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.3 / 400.0).collect();
    let vout: Vec<f64> = vin
        .iter()
        .map(|&v| 3.3 / (1.0 + (-(v - 1.65) * 20.0).exp()))
        .collect();
    assert_eq!(
        thinned(&vin, &vout, 120, false, &[]),
        stride_indices(401, 120)
    );
    // A transient's uneven steps: along its length, as `along` keeps.
    let t: Vec<f64> = (0..400).map(|i| f64::from(i * i)).collect();
    let y: Vec<f64> = t.iter().map(|v| v.sqrt()).collect();
    assert_eq!(thinned(&t, &y, 120, false, &[]), along(&t, &y, 120, &[]));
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
    let kept_one = thinned(&x, &one_wide, 120, false, &[]);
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
    let kept_three = thinned(&x, &three_wide, 120, false, &[]);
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
    assert_eq!(thinned(&x, &below, 120, false, &[]), stride);
    let mut above = base.clone();
    above[dropped] = base[dropped] + 1.1;
    let kept_above = thinned(&x, &above, 120, false, &[]);
    assert_ne!(kept_above, stride);
    assert!(kept_above.contains(&dropped));
    let mut notch = base;
    notch[dropped] -= 1.1;
    let kept_notch = thinned(&x, &notch, 120, false, &[]);
    assert_ne!(kept_notch, stride);
    assert!(kept_notch.contains(&dropped));

    // On a logarithmic x axis, interpolation error is measured in log10(x):
    // a curve linear in log10(x) keeps the stride, while a >1% bend falls back.
    let fx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let fstride = stride_indices(201, 120);
    let fdropped = (0..201).find(|i| !fstride.contains(i)).expect("dropped");
    let log_line: Vec<f64> = fx.iter().map(|f| 10.0 * f.log10()).collect();
    assert_eq!(thinned(&fx, &log_line, 120, true, &[]), fstride);
    let mut bent = log_line;
    bent[fdropped] += 1.1; // > 1% of span 100.0
    let kept_bent = thinned(&fx, &bent, 120, true, &[]);
    assert_ne!(kept_bent, fstride);
    assert!(kept_bent.contains(&fdropped));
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
    let stride_y = polyline_y_at(&vin, &vout, &stride, false, marker_x, marker_y).unwrap();
    assert!((stride_y - marker_y).abs() / 3.63 > 0.25);
    let kept_step = thinned(&vin, &vout, 120, false, &[marker_x]);
    assert_valid_thinning(&vin, &vout, &kept_step, 120, false);
    assert!(kept_step.contains(&left));
    assert!(kept_step.contains(&(left + 1)));
    let drawn_step = polyline_y_at(&vin, &vout, &kept_step, false, marker_x, marker_y).unwrap();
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
    let stride_peak_y = polyline_y_at(&vin, &gain, &stride, false, peak_x, peak_y).unwrap();
    assert!((stride_peak_y - peak_y).abs() / peak_y > 0.20);
    let kept_spike = thinned(&vin, &gain, 120, false, &[peak_x]);
    assert_valid_thinning(&vin, &gain, &kept_spike, 120, false);
    assert!(kept_spike.contains(&peak));
    let drawn_peak = polyline_y_at(&vin, &gain, &kept_spike, false, peak_x, peak_y).unwrap();
    assert!(
        (drawn_peak - peak_y).abs() <= 1e-12,
        "drawn={drawn_peak} marker={peak_y}"
    );

    // Property on a smooth log-spaced curve (keeps shared stride, within 1%):
    let fx: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let fy: Vec<f64> = fx.iter().map(|f| (f.log10() * 3.0).sin()).collect();
    let k = 73usize;
    let mx = 10f64.powf(0.5 * (fx[k].log10() + fx[k + 1].log10()));
    let my = 0.5 * (fy[k] + fy[k + 1]);
    let kept_smooth = thinned(&fx, &fy, 120, true, &[mx]);
    assert_eq!(kept_smooth, stride_indices(201, 120));
    let drawn_smooth = polyline_y_at(&fx, &fy, &kept_smooth, true, mx, my).unwrap();
    assert!((drawn_smooth - my).abs() / finite_span(&fy) <= 0.01);

    // Property on an uneven curve with markers at interpolated and exact x:
    let ux: Vec<f64> = (0..500).map(|i| (f64::from(i) / 499.0).powi(2)).collect();
    let uy: Vec<f64> = ux
        .iter()
        .map(|&v| (v * 30.0).sin() + if (v - 0.4).abs() < 0.01 { 5.0 } else { 0.0 })
        .collect();
    let umx = 0.3 * ux[210] + 0.7 * ux[211];
    let umy = 0.3 * uy[210] + 0.7 * uy[211];
    let kept_uneven = thinned(&ux, &uy, 120, false, &[umx, ux[350]]);
    assert_valid_thinning(&ux, &uy, &kept_uneven, 120, false);
    assert!(kept_uneven.contains(&210) && kept_uneven.contains(&211));
    assert!(kept_uneven.contains(&350));
    let drawn_u = polyline_y_at(&ux, &uy, &kept_uneven, false, umx, umy).unwrap();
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
        assert_valid_thinning(x, &y, &kept, 120, false);
        let err = max_vertical_error(x, &y, &kept);
        assert!(err <= bound, "{name}: max vertical error {err} > {bound}");
    }
}

#[test]
fn non_finite_gaps_are_never_bridged_by_thinning() {
    // Even grid 0..=1000, constant y, NaN at x = 4: stride would connect 0
    // to 8, so thinning gives up the stride and keeps index 4 (and the
    // finite shoulders 3 and 5).
    let x_even: Vec<f64> = (0..=1000).map(f64::from).collect();
    let mut y_even = vec![1.0; 1001];
    y_even[4] = f64::NAN;
    let kept_even = thinned(&x_even, &y_even, 120, false, &[]);
    assert_valid_thinning(&x_even, &y_even, &kept_even, 120, false);
    assert!(kept_even.contains(&4));
    assert!(kept_even.contains(&3) && kept_even.contains(&5));

    // Uneven grid, constant y, NaN at index 4: `along` preserves the gap.
    let x_uneven: Vec<f64> = (0..=1000).map(|i| f64::from(i * i)).collect();
    let kept_uneven = along(&x_uneven, &y_even, 120, &[]);
    assert_valid_thinning(&x_uneven, &y_even, &kept_uneven, 120, false);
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
        let kept = thinned(&x_even[..300], &y, 120, false, &[]);
        assert_valid_thinning(&x_even[..300], &y, &kept, 120, false);
        assert_eq!(y[kept[0]].is_finite(), !start_nan);
        assert_eq!(y[*kept.last().unwrap()].is_finite(), !end_nan);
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
    let kept_multi = thinned(&x_uneven[..400], &multi, 120, false, &[]);
    assert_valid_thinning(&x_uneven[..400], &multi, &kept_multi, 120, false);
    assert!(kept_multi.contains(&250));
    assert!(kept_multi.contains(&12));
    assert!(kept_multi.iter().any(|&i| (100..=102).contains(&i)));
    assert!(kept_multi.contains(&350));

    // More gaps than budget (alternating finite and NaN across 401 points):
    // still sorted, unique, within budget, ends kept, and no bridged gap.
    let alt: Vec<f64> = (0..401)
        .map(|i| if i % 2 == 0 { f64::from(i) } else { f64::NAN })
        .collect();
    let kept_alt = thinned(&x_even[..401], &alt, 120, false, &[]);
    assert_valid_thinning(&x_even[..401], &alt, &kept_alt, 120, false);

    // Pins that alone fill the budget, beside a gap: markers at each
    // integer from 100 to 219 pin 120 samples, and the NaN at x = 4 still
    // parts x = 0 from the first pin; the pins that do not fit are dropped.
    let markers: Vec<f64> = (100..220).map(f64::from).collect();
    let pins = super::marker_pins(&x_even, &y_even, false, &markers);
    assert_eq!(pins.len(), 120);
    let kept_pinned = along(&x_even, &y_even, 120, &pins);
    assert_valid_thinning(&x_even, &y_even, &kept_pinned, 120, false);
    let first_pin = kept_pinned.iter().position(|&i| i >= 100).unwrap();
    assert!(
        kept_pinned[..first_pin]
            .iter()
            .any(|&i| !y_even[i].is_finite())
    );
    assert_eq!(kept_pinned, thinned(&x_even, &y_even, 120, false, &markers));

    // A pin's own gap sample counts once: two gaps and a pin fit five
    // points, so both gaps keep a sample.
    let short_x: Vec<f64> = (0..8).map(f64::from).collect();
    let mut short_y = vec![1.0; 8];
    short_y[2] = f64::NAN;
    short_y[4] = f64::NAN;
    assert_eq!(
        thinned(&short_x, &short_y, 5, false, &[6.0]),
        vec![0, 2, 4, 6, 7]
    );

    // All non-finite values: no panic, ends kept, sorted and unique.
    let all_nan = vec![f64::NAN; 200];
    let kept_nan = thinned(&x_uneven[..200], &all_nan, 120, false, &[]);
    assert_valid_thinning(&x_uneven[..200], &all_nan, &kept_nan, 120, false);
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
