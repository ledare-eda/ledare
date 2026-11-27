//! The figures that measurement types show of their calls (figure.proto,
//! measurement_type.py's `show`), as the page's data holds them: each
//! continuous curve thinned to at most `MOST_POINTS` points along its length
//! (`along`), while discrete point series (`CurveKind::POINTS`) are never
//! thinned and keep every point; each abscissa float32 once a table and its
//! values uint16 between their least and greatest, as the saved curves' are;
//! markers and reference lines as they are, which the page writes in its own
//! number format, and the axes' units for the reader (`display`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use crate::curves::kept;

/// The most points that a figure's curve keeps (`along`): fewer than a
/// saved curve's, as a page of many conditions holds many figures, and as
/// many as a plot 470 pixels wide shows apart.
pub const MOST_POINTS: usize = 120;
use crate::display;
use crate::proto;
use crate::results_html::base64;

pub use figure_rust_proto::ledare::measurements::{Axis, CurveKind, Figure, Side};

fn js(text: &str) -> String {
    crate::html::json_string(text)
}

fn num(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        "null".to_string()
    }
}

fn side(side: &buffa::EnumValue<Side>) -> &'static str {
    match side.as_known() {
        Some(Side::X) => "x",
        Some(Side::Y) => "y",
        _ => "",
    }
}

fn axis_json(axis: Option<&Axis>) -> String {
    match axis {
        Some(axis) => format!(
            "[{},{},{}]",
            js(&axis.label),
            js(&display::unit(&axis.unit)),
            u8::from(axis.log)
        ),
        None => "[\"\",\"\",0]".to_string(),
    }
}

/// Which points of a curve of `n` points a page keeps: all of them up to
/// `most`, else of each of `most / 2` stretches of equal length along the
/// curve, each axis scaled to its span, its least and greatest values, and
/// the ends; so that a curve that sweeps fast through some of its points,
/// as a gain against an output does where it amplifies, keeps as many
/// there as where it lingers.
pub fn along(x: &[f64], y: &[f64], most: usize) -> Vec<usize> {
    let n = x.len().min(y.len());
    if n <= most {
        return (0..n).collect();
    }
    let span = |v: &[f64]| {
        let finite = v.iter().copied().filter(|v| v.is_finite());
        let (lo, hi) = finite.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
        if hi > lo { hi - lo } else { 1.0 }
    };
    let (sx, sy) = (span(x), span(y));
    let mut length = vec![0.0; n];
    for i in 1..n {
        let step = ((x[i] - x[i - 1]) / sx).hypot((y[i] - y[i - 1]) / sy);
        length[i] = length[i - 1] + if step.is_finite() { step } else { 0.0 };
    }
    let total = length[n - 1];
    if total.is_nan() || total <= 0.0 {
        return kept(&[y[..n].to_vec()], n, most);
    }
    let buckets = most / 2;
    let mut chosen = std::collections::BTreeSet::from([0, n - 1]);
    let mut start = 0;
    for b in 1..=buckets {
        let end_at = total * b as f64 / buckets as f64;
        let mut end = start;
        while end + 1 < n && length[end + 1] <= end_at {
            end += 1;
        }
        let range = start..=end.max(start);
        let pick = |better: fn(f64, f64) -> bool| {
            range
                .clone()
                .filter(|&i| y[i].is_finite())
                .reduce(|a, i| if better(y[i], y[a]) { i } else { a })
        };
        if let Some(i) = pick(|a, b| a < b) {
            chosen.insert(i);
        }
        if let Some(i) = pick(|a, b| a > b) {
            chosen.insert(i);
        }
        start = end + 1;
        if start >= n {
            break;
        }
    }
    chosen.into_iter().collect()
}

/// Which points of a curve of abscissae `x` a page keeps: of a sweep evenly
/// spaced, on a linear or a logarithmic scale, as an AC analysis's
/// frequencies are, points at an even stride, the same of every condition
/// of one sweep, so that their abscissae are written once; else `along`'s.
pub fn thinned(x: &[f64], y: &[f64], most: usize) -> Vec<usize> {
    let n = x.len().min(y.len());
    if n <= most {
        return (0..n).collect();
    }
    let even = |values: &[f64]| {
        let steps: Vec<f64> = values.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = steps.iter().sum::<f64>() / steps.len() as f64;
        mean.is_finite() && mean != 0.0 && steps.iter().all(|s| ((s - mean) / mean).abs() < 1e-3)
    };
    let logs: Vec<f64> = x[..n].iter().map(|v| v.log10()).collect();
    if even(&x[..n]) || (x[..n].iter().all(|v| *v > 0.0) && even(&logs)) {
        let mut found: Vec<usize> = (0..most)
            .map(|i| ((i * (n - 1)) as f64 / (most - 1) as f64).round() as usize)
            .collect();
        found.dedup();
        return found;
    }
    along(x, y, most)
}

/// `values` as uint16 between their least and greatest finite values, 0 to
/// 65534, one that isn't finite a gap (`curves::GAP`),
/// `["q",<low>,<high>,<base64>]`, or one number, `["c",<value>]`.
fn quantized(values: &[f64]) -> String {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if finite.is_empty() {
        return "\"c\",null".to_string();
    }
    // One number only of values that are all it, no gap among them.
    if low == high && finite.len() == values.len() {
        return format!("\"c\",{}", num(low));
    }
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|v| {
            let q = if !v.is_finite() {
                crate::curves::GAP
            } else if high > low {
                ((v - low) / (high - low) * 65534.0)
                    .round()
                    .clamp(0.0, 65534.0) as u16
            } else {
                // Every value one, but for gaps: the low end.
                0
            };
            q.to_le_bytes()
        })
        .collect();
    format!("\"q\",{},{},{}", num(low), num(high), js(&base64(&bytes)))
}

/// A check's figures: `"fg":{"ax":[...],"h":[...],"calls":{"<test>/<index>/
/// <measure>":{...}},"dp":{"p":[...],"c":{...}}}`, each call's figure's
/// panels, each panel's curves `[name, abscissa, values...]` (or
/// `[name, abscissa, "p", values...]` for discrete points, kept unthinned),
/// markers `[x, y, label, field]` and references `[side, value, label]`; and
/// its frame, `h`, an index into the frames that the calls share: whether its
/// panels share their x axis, its caption, where its result's fields lie,
/// `[field, panel, side]`, and each panel's axes, `[x, y]` each
/// `[label, unit, log]`; or its error. A marker of a field that is no position
/// on its panel's axes has its value and unit after its field; a marker of a
/// collection member adds its key (possibly empty) as the seventh element
/// (`[x, y, label, field, value_or_null, unit, key]`). Where the budget
/// dropped some figures, `"dp"` shares their placed axes (`"p"`, each a list
/// of `[panel, side, [label, unit, log]]`) across dropped calls (`"c"`, by
/// `<test>/<measure>` to `[[place_set_index, [condition, ...]], ...]`).
pub fn json(figures: &[proto::CallFigure], dropped: &[proto::CallFigurePlaces], out: &mut String) {
    if figures.is_empty() && dropped.is_empty() {
        return;
    }
    let mut axes: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut frames: Vec<String> = Vec::new();
    let mut framed: HashMap<String, usize> = HashMap::new();
    let mut calls: Vec<String> = Vec::new();
    for call in figures {
        let key = js(&format!(
            "{}/{}/{}",
            call.test, call.condition, call.measure
        ));
        let Some(figure) = call.figure.as_option() else {
            calls.push(format!("{key}:{{\"e\":{}}}", js(&call.error)));
            continue;
        };
        let mut panels = Vec::new();
        let mut panel_axes = Vec::new();
        for panel in &figure.panels {
            panel_axes.push(format!(
                "[{},{}]",
                axis_json(panel.x.as_option()),
                axis_json(panel.y.as_option())
            ));
            let mut curves = Vec::new();
            for curve in &panel.curves {
                let n = curve.x.len().min(curve.y.len());
                let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
                let (xs, ys): (Vec<f64>, Vec<f64>) = if discrete {
                    (curve.x[..n].to_vec(), curve.y[..n].to_vec())
                } else {
                    let points = thinned(&curve.x[..n], &curve.y[..n], MOST_POINTS);
                    (
                        points.iter().map(|&i| curve.x[i]).collect(),
                        points.iter().map(|&i| curve.y[i]).collect(),
                    )
                };
                let bytes: Vec<u8> = xs.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
                let text = base64(&bytes);
                let at = match index.get(&text) {
                    Some(&at) => at,
                    None => {
                        index.insert(text.clone(), axes.len());
                        axes.push(js(&text));
                        axes.len() - 1
                    }
                };
                let kind = if discrete { "\"p\"," } else { "" };
                curves.push(format!(
                    "[{},{},{}{}]",
                    js(&curve.name),
                    at,
                    kind,
                    quantized(&ys)
                ));
            }
            let markers: Vec<String> = panel
                .markers
                .iter()
                .map(|m| {
                    let extra = match (m.value, m.key.as_deref()) {
                        (None, None) => String::new(),
                        (Some(v), None) => format!(",{},{}", num(v), js(&display::unit(&m.unit))),
                        (None, Some(k)) => format!(",null,\"\",{}", js(k)),
                        (Some(v), Some(k)) => {
                            format!(",{},{}", num(v), js(&display::unit(&m.unit)))
                                + &format!(",{}", js(k))
                        }
                    };
                    format!(
                        "[{},{},{},{}{extra}]",
                        num(m.x),
                        num(m.y),
                        js(&m.label),
                        js(&m.field)
                    )
                })
                .collect();
            let references: Vec<String> = panel
                .references
                .iter()
                .map(|r| format!("[{},{},{}]", js(side(&r.axis)), num(r.value), js(&r.label)))
                .collect();
            panels.push(format!(
                "{{\"c\":[{}],\"m\":[{}],\"r\":[{}]}}",
                curves.join(","),
                markers.join(","),
                references.join(",")
            ));
        }
        let fields: Vec<String> = figure
            .fields
            .iter()
            .map(|f| format!("[{},{},{}]", js(&f.field), f.panel, js(side(&f.axis))))
            .collect();
        let frame = format!(
            "{{\"sx\":{},\"cap\":{},\"f\":[{}],\"a\":[{}]}}",
            u8::from(figure.shared_x),
            js(&figure.caption),
            fields.join(","),
            panel_axes.join(",")
        );
        let h = match framed.get(&frame) {
            Some(&h) => h,
            None => {
                framed.insert(frame.clone(), frames.len());
                frames.push(frame);
                frames.len() - 1
            }
        };
        calls.push(format!(
            "{key}:{{\"e\":\"\",\"h\":{h},\"p\":[{}]}}",
            panels.join(",")
        ));
    }
    let dropped_json = if dropped.is_empty() {
        String::new()
    } else {
        let mut place_sets: Vec<String> = Vec::new();
        let mut place_index: HashMap<String, usize> = HashMap::new();
        let mut grouped: BTreeMap<String, BTreeMap<usize, Vec<u32>>> = BTreeMap::new();
        for call in dropped {
            let mut by_place: BTreeMap<(u32, &'static str), String> = BTreeMap::new();
            for field in &call.fields {
                let s = side(&field.axis);
                if s.is_empty() {
                    continue;
                }
                by_place
                    .entry((field.panel, s))
                    .or_insert_with(|| axis_json(field.on.as_option()));
            }
            if by_place.is_empty() {
                continue;
            }
            let items: Vec<String> = by_place
                .into_iter()
                .map(|((panel, s), ax)| format!("[{panel},{},{ax}]", js(s)))
                .collect();
            let encoded = format!("[{}]", items.join(","));
            let idx = match place_index.get(&encoded) {
                Some(&i) => i,
                None => {
                    place_index.insert(encoded.clone(), place_sets.len());
                    place_sets.push(encoded);
                    place_sets.len() - 1
                }
            };
            grouped
                .entry(format!("{}/{}", call.test, call.measure))
                .or_default()
                .entry(idx)
                .or_default()
                .push(call.condition);
        }
        if place_sets.is_empty() {
            String::new()
        } else {
            let by_measure: Vec<String> = grouped
                .into_iter()
                .map(|(tm, sets)| {
                    let entries: Vec<String> = sets
                        .into_iter()
                        .map(|(idx, mut conds)| {
                            conds.sort_unstable();
                            conds.dedup();
                            let nums: Vec<String> = conds.iter().map(u32::to_string).collect();
                            format!("[{idx},[{}]]", nums.join(","))
                        })
                        .collect();
                    format!("{}:[{}]", js(&tm), entries.join(","))
                })
                .collect();
            format!(
                ",\"dp\":{{\"p\":[{}],\"c\":{{{}}}}}",
                place_sets.join(","),
                by_measure.join(",")
            )
        }
    };
    let _ = write!(
        out,
        ",\"fg\":{{\"ax\":[{}],\"h\":[{}],\"calls\":{{{}}}{dropped_json}}}",
        axes.join(","),
        frames.join(","),
        calls.join(",")
    );
}

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
