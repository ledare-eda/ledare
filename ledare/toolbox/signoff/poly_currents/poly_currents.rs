// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly checks (poly_currents.py's `measure_target`), in Rust
//! (proposals/done/layout_in_rust.md, step 16g): the crate
//! `signoff_poly_currents`, which the checks' program runs of each hazard,
//! `poly_currents`, the most current per um of a run's width, and
//! `narrow_poly`, a guideline, the least width of a run whose DC drop is
//! critical (signoff.proto's `PolyCurrents`). It reads the cell flat and its
//! devices' inlets as the electromigration check reads them (check.rs),
//! poly meshed, and measures each run of poly with the poly checks' crate
//! (electromigration/poly.rs); what the Python reported it reports, and
//! what it raised it raises, of its class, in its order and words.

use std::convert::Infallible;

use cell_tree::{Overflow, Tree};
use circuit_rust_proto::ledare::Package;
use em_poly::{MESH_ASPECT, MESH_SIZE, Run, Sheets};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::{LayerResistance, Pdk};
use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
use quantity_rust_proto::ledare::Quantity;
use readings_rust_proto::ledare::PoolReadings;
use signoff_devices::STATIC_RELTOL;
use signoff_electromigration::{Flat, Measured, cell_of, entering_of, inlets, refused, rules};
use signoff_readings::{
    At, Class, Currents, Dict, Failure, PoolPart, Raised, Readings, described, pool_measuring,
};
use signoff_rust_proto::ledare::poly_currents::Answer;
use signoff_rust_proto::ledare::poly_figure::Figure;
use signoff_rust_proto::ledare::{PolyCurrents, PolyFigure, PolyFigures};
use tech::Tech;

#[cfg(test)]
#[path = "poly_currents_tests.rs"]
mod tests;

/// The hazards, their fields of `HazardAnswers`, which name the checks in
/// `known_violations` and `unchecked` too.
pub const CURRENTS: &str = "poly_currents";
pub const NARROW: &str = "narrow_poly";

/// `narrow_poly`'s second figure's field of `PolyFigure`, its drop figure.
const DROP: &str = "drop";

/// Why the check reads no activity, which the report says.
pub const ACTIVITIES_UNCHECKED: &str = "the check holds the DC states alone: the figure's \
    source doesn't say whether it is an average, an RMS or a peak, a drop that is critical is a \
    DC one, and a gate's current over an activity is its charge, which reverses";

/// A width that is the figure's, on the grid, isn't narrower than it.
const EXACT: f64 = 1e-9;

/// The figure's field of `PolyFigure` of each hazard.
fn figure_field(hazard: &str) -> &'static str {
    if hazard == NARROW {
        "least_width_multiple"
    } else {
        "at_most"
    }
}

/// The unit in which the check reads a figure of `PolyFigure` that is a
/// quantity; None of a multiple, a number.
fn unit(field: &str) -> Option<&'static str> {
    match field {
        "at_most" => Some("mA/um"),
        DROP => Some("mV"),
        _ => None,
    }
}

/// A QuantityError of the quantity crate, as quantity.py raised it.
fn quantity_error(error: impl std::fmt::Display) -> Raised {
    Raised::new(Class::QuantityError, error.to_string())
}

/// `quantity`, or an unset one, as the Python read an unset field, in
/// `unit`.
fn value_in(quantity: Option<&Quantity>, unit: &str) -> Result<f64, Raised> {
    let unset = Quantity::default();
    quantity::value_in(quantity.unwrap_or(&unset), unit).map_err(quantity_error)
}

/// Poly's resistance per square at each set of resistances, in ohms, as the
/// PDK's sign-off file gives it (poly_currents.py's `resistances`): its
/// PolyCurrentsError, reported, where it gives none, or one of another
/// layer.
pub fn resistances(given: &LayerResistance, pdk: &str) -> Result<Sheets, Failure> {
    let refused = || {
        Failure::Reported(format!(
            "{pdk}'s sign-off file gives no resistance of poly (signoff.poly_resistance)"
        ))
    };
    if given.layer != "poly" || !given.typical.is_set() {
        return Err(refused());
    }
    let typical = value_in(given.typical.as_option(), "ohm")?;
    // Python's `not value > 0`: nought, less, or NaN.
    if typical.is_nan() || typical <= 0.0 {
        return Err(refused());
    }
    Ok(Sheets {
        typical: value_in(given.typical.as_option(), "ohm")?,
        high: value_in(given.high.as_option(), "ohm")?,
        low: value_in(given.low.as_option(), "ohm")?,
    })
}

/// A figure of `PolyFigure`, in its unit, or the reason why its source
/// gives none.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Figure(f64),
    Reason(String),
}

/// The figure of `field` that `figure`, of the PDK's answer to `hazard`,
/// gives (poly_currents.py's `_figure`): its PolyCurrentsError, reported,
/// where it gives another figure, or none.
pub fn figure(
    figure: Option<&PolyFigure>,
    field: &str,
    hazard: &str,
    pdk: &str,
) -> Result<Given, Failure> {
    let which = figure.and_then(|f| f.figure.as_ref());
    let name = match which {
        Some(Figure::AtMost(_)) => "at_most",
        Some(Figure::LeastWidthMultiple(_)) => "least_width_multiple",
        Some(Figure::Unchecked(_)) => "unchecked",
        Some(Figure::Drop(_)) => DROP,
        None => "",
    };
    if let Some(Figure::Unchecked(unchecked)) = which {
        return Ok(Given::Reason(unchecked.reason.clone()));
    }
    if name != field {
        let gives = if name.is_empty() { "no figure" } else { name };
        return Err(Failure::Reported(format!(
            "{pdk}'s answer to {hazard} gives {gives}, not its {field}"
        )));
    }
    Ok(match which {
        Some(Figure::AtMost(q)) | Some(Figure::Drop(q)) => {
            let unit = unit(field).unwrap_or("");
            Given::Figure(value_in(Some(q), unit)?)
        }
        Some(Figure::LeastWidthMultiple(value)) => Given::Figure(*value),
        _ => Given::Figure(0.0),
    })
}

/// Whether a run's DC drop, `drop_mv`, is critical: at `figure_mv`, the
/// drop figure, or above (poly_currents.py's `critical`).
pub fn critical(drop_mv: f64, figure_mv: f64) -> bool {
    drop_mv >= figure_mv * (1.0 - EXACT)
}

/// A run held: its ratio, whether it is over, and whether its drop is
/// critical.
type Rated<'a> = (f64, bool, bool, &'a Run);

/// A net's runs held to the current per um, `rated`, listed
/// (poly_currents.py's `listed`): those over first, then the rest, each
/// from the worst ratio down, the first in the net's order of tied ones
/// first (ties.py's `ordered`). Where a ratio is NaN, the whole net as
/// base's sort listed it, from the worst down where it can compare.
pub fn listed<'a>(rated: &[Rated<'a>]) -> Vec<Rated<'a>> {
    if rated.iter().any(|r| r.0.is_nan()) {
        let mut found = rated.to_vec();
        python_sort::sort(&mut found, |a, b| -a.0 < -b.0);
        return found;
    }
    let ratios: Vec<f64> = rated.iter().map(|r| r.0).collect();
    let finite: Vec<f64> = ratios.iter().copied().filter(|r| r.is_finite()).collect();
    // ties.py's `noise` of NumPy's `max` of their sizes, none of them NaN.
    let zero = (finite.iter().map(|r| r.abs()))
        .reduce(f64::max)
        .map_or(0.0, |most| em_network::worst::NOISE * most);
    let mut found = Vec::with_capacity(rated.len());
    for over in [true, false] {
        let those: Vec<usize> = (0..rated.len()).filter(|&k| rated[k].1 == over).collect();
        let order = em_network::measuring::ordered(&those, &ratios, zero);
        found.extend(order.into_iter().map(|k| rated[k]));
    }
    found
}

/// The DC state and the condition of each place among those measured, by
/// which a run names its own and its drop's.
pub type Ats = [(String, String)];

/// A run of the report (poly_currents.py's `_run`), its states named of
/// `ats`, its ratio, whether it is over and whether its drop is critical.
fn run_of(found: &Run, ats: &Ats, ratio: f64, over: bool, critical: bool) -> PolyRun {
    let (state, condition) = ats[found.at].clone();
    let (drop_state, drop_condition) = found.drop_at.map(|j| ats[j].clone()).unwrap_or_default();
    PolyRun {
        ma: found.ma(),
        ma_per_um: found.ma_per_um,
        width_um: found.width_um,
        narrowest_um: found.narrowest_um,
        x_um: found.x_um,
        y_um: found.y_um,
        state,
        condition,
        resistances: found.resistances.to_string(),
        exit: found.exit.clone(),
        shapes: found.shapes.clone(),
        local_shapes: found.local_shapes.clone(),
        transform: found.transform.clone().into(),
        instance: found.instance.clone(),
        instance_net: found.instance_net.clone(),
        ratio,
        over,
        drop_mv: found.drop_mv,
        drop_state,
        drop_condition,
        drop_resistances: found.drop_resistances.to_string(),
        drop_exit: found.drop_exit.clone(),
        critical,
        judged_ma_per_um: found.judged_ma_per_um,
        judged_drop_mv: found.judged_drop_mv,
        ..Default::default()
    }
}

/// Python's `max` of `values`, `default` where there are none: the first
/// unless a later is larger.
fn python_max(values: impl IntoIterator<Item = f64>, default: f64) -> f64 {
    let mut values = values.into_iter();
    let Some(first) = values.next() else {
        return default;
    };
    values.fold(first, |most, v| if v > most { v } else { most })
}

/// `runs`, by net, in their order, each its states named of `ats`, each net
/// held to `figure`, the hazard's (poly_currents.py's `held`): `poly_currents`'
/// current per um, within the operating point's reltol of itself;
/// `narrow_poly`'s multiple of `least_um`, the poly layer's least width,
/// over it where a run is narrower and its drop is critical, at `drop_mv`
/// or above. Each run is held by the figures that it judged, and the runs
/// are listed by their verdicts, the over first, each from the worst down,
/// the first of tied ones first (`listed`).
pub fn held(
    runs: &[Run],
    ats: &Ats,
    hazard: &str,
    figure: f64,
    least_um: f64,
    drop_mv: f64,
) -> Result<Vec<PolyNet>, Raised> {
    // The runs by net, the nets in the order first met, as the Python's
    // dict kept them.
    let mut by_net: Vec<(&str, Vec<&Run>)> = Vec::new();
    let mut place: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for run in runs {
        let at = *place.entry(&run.net).or_insert_with(|| {
            by_net.push((&run.net, Vec::new()));
            by_net.len() - 1
        });
        by_net[at].1.push(run);
    }
    let mut found = Vec::with_capacity(by_net.len());
    for (net, theirs) in by_net {
        let (limit, ratio, over, ordered) = if hazard == CURRENTS {
            let limit = figure;
            let mut rated: Vec<Rated<'_>> = Vec::with_capacity(theirs.len());
            for run in &theirs {
                let ma_per_um = run.judged().0;
                let tolerance =
                    signoff_holding::tolerance(&STATIC_RELTOL, &[ma_per_um], || Ok(0.0))
                        .unwrap_or_else(|never: Infallible| match never {});
                let beyond = ma_per_um - tolerance;
                let holds = signoff_holding::held(&ma_per_um, limit, &beyond)
                    .unwrap_or_else(|never: Infallible| match never {});
                rated.push((holds.ratio, holds.over, false, run));
            }
            let mut judged = rated.clone();
            python_sort::sort(&mut judged, |a, b| -a.0 < -b.0);
            (limit, judged[0].0, judged[0].1, listed(&rated))
        } else {
            let limit = figure * least_um;
            let mut rated: Vec<Rated<'_>> = Vec::with_capacity(theirs.len());
            for run in &theirs {
                // Python's float division, which refuses a divisor of 0.
                if run.narrowest_um == 0.0 {
                    return Err(Raised::new(
                        Class::ZeroDivisionError,
                        "float division by zero",
                    ));
                }
                let width = limit / run.narrowest_um;
                let drop = critical(run.judged().1, drop_mv);
                rated.push((width, drop && width > 1.0 + EXACT, drop, run));
            }
            let mut ordered = rated.clone();
            // `sorted` by (not critical, -width), as Python's tuples
            // compare: the first that differ, by `==`, by `<`.
            python_sort::sort(&mut ordered, |a, b| {
                if a.2 != b.2 { a.2 && !b.2 } else { -a.0 < -b.0 }
            });
            let ratio = python_max(rated.iter().filter(|r| r.2).map(|r| r.0), 0.0);
            let over = rated.iter().any(|r| r.1);
            (limit, ratio, over, ordered)
        };
        found.push(PolyNet {
            item: net.to_string(),
            limit,
            ratio,
            over,
            runs: (ordered.iter())
                .map(|(r, beyond, drop, run)| run_of(run, ats, *r, *beyond, *drop))
                .collect(),
            ..Default::default()
        });
    }
    Ok(found)
}

/// The check's configuration filled from Ledare's estimates, as a
/// `PolyCurrentsConfig` file keeps them: the hazard's filled answer, poly's
/// resistance per square, and the hazard of each fill, in their order.
pub struct Filled<'a> {
    pub answer: &'a PolyCurrents,
    pub poly_resistance: &'a LayerResistance,
    pub hazards: Vec<&'a str>,
}

/// What a target's check reads: its drawn cells, its circuit, its PDK's
/// descriptor, the readings of its spec and the pool, and the target, as
/// errors name it.
pub struct Target<'a> {
    pub tree: &'a Tree,
    pub package: &'a Package,
    pub pdk: &'a Pdk,
    pub readings: &'a PoolReadings,
    pub target: &'a str,
}

/// Where the check reads late what poly_currents.py read only where it
/// measured: the pool's currents (`pool`), and the whole record of the
/// `k`th fill (`record`), where the Python put it in words
/// (check_estimates.py's `Fill.words`).
pub struct Late<P, R> {
    pub pool: P,
    pub record: R,
}

/// The field of `answer`'s oneof that it sets, by its name.
fn answer_kind(answer: &PolyCurrents) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Whether `limits` sets none of its fields, as `ListFields()` finds none.
/// A field added to the schema fails to compile here until it is judged.
fn no_figures(limits: &PolyFigures) -> bool {
    let PolyFigures {
        figure,
        drop,
        __buffa_unknown_fields: _,
    } = limits;
    !figure.is_set() && !drop.is_set()
}

/// How many shapes of poly `tree`'s top cell has, flat (poly_currents.py's
/// `poly_shapes`); the Python's OverflowError of a shape moved past 64 bits.
fn poly_shapes(tree: &Tree) -> Result<i32, Raised> {
    let mut count: u64 = 0;
    for shape in tree.flat(0) {
        let shape = shape.map_err(|Overflow| {
            Raised::new(
                Class::OverflowError,
                "a coordinate past the 64 bits that a Rect or a Transform holds",
            )
        })?;
        if shape.message(tree).layer == "poly" {
            count += 1;
        }
    }
    i32::try_from(count)
        .map_err(|_| Raised::new(Class::ValueError, format!("Value out of range: {count}")))
}

/// The report that `target`'s action writes, on its PDK, which answers
/// `hazard`, `poly_currents` or `narrow_poly`, in `filled`, its catalogue
/// filled from Ledare's estimates, what it reads late read where it reads
/// it by `late` (poly_currents.py's `measure_target`, whose docstring says
/// what it records and when). What the Python let through it raises.
pub fn measure_target<P, R>(
    target: &Target<'_>,
    hazard: &str,
    filled: &Filled<'_>,
    late: Late<P, R>,
) -> Result<PolyCurrentsReport, Raised>
where
    P: FnOnce() -> Result<Dict<At, Measured>, Failure>,
    R: Fn(usize) -> Result<EstimatedFigure, Failure>,
{
    let readings = Readings(target.readings);
    let pdk = target.pdk;
    let mut report = PolyCurrentsReport {
        cell: target.package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let answer = filled.answer;
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    report.poly_shapes = poly_shapes(target.tree)?;
    let reason = match &answer.answer {
        Some(Answer::Unchecked(u)) => u.reason.as_str(),
        _ => "",
    };
    let (unanswered, why) = pool_measuring::unchecked(
        &declared,
        readings.given(),
        &pdk.name,
        answer_kind(answer),
        reason,
        target.target,
        report.poly_shapes != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    report.source = answer.source.clone();
    report.guideline = answer.guideline;
    match measured(&mut report, target, hazard, filled, answer, late) {
        Ok(()) => Ok(report),
        Err(Failure::Reported(words)) => {
            // What the block's use, its layout, its circuit or the PDK's
            // answer gives the check that it can't take.
            report.nets.clear();
            report.estimated.clear();
            report.error = words;
            Ok(report)
        }
        Err(Failure::Raised(raised)) => Err(raised),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
fn measured<P, R>(
    report: &mut PolyCurrentsReport,
    target: &Target<'_>,
    hazard: &str,
    filled: &Filled<'_>,
    answer: &PolyCurrents,
    late: Late<P, R>,
) -> Result<(), Failure>
where
    P: FnOnce() -> Result<Dict<At, Measured>, Failure>,
    R: Fn(usize) -> Result<EstimatedFigure, Failure>,
{
    let (pdk, readings) = (target.pdk, Readings(target.readings));
    let unset = PolyFigures::default();
    let limits = match &answer.answer {
        Some(Answer::Limits(limits)) => &**limits,
        _ => &unset,
    };
    let kind = answer_kind(answer);
    let empty = kind == Some("limits") && no_figures(limits);
    figures::required(&pdk.name, hazard, kind, empty).map_err(Failure::Reported)?;
    let mut given = vec![figure(
        limits.figure.as_option(),
        figure_field(hazard),
        hazard,
        &pdk.name,
    )?];
    if hazard == NARROW {
        given.push(figure(limits.drop.as_option(), DROP, hazard, &pdk.name)?);
    }
    if let Some(reason) = given.iter().find_map(|g| match g {
        Given::Reason(reason) => Some(reason),
        Given::Figure(_) => None,
    }) {
        report.unchecked = format!("{} gives no figure of it: {reason}", pdk.name);
        return Ok(());
    }
    let figures: Vec<f64> = (given.iter())
        .map(|g| match g {
            Given::Figure(value) => *value,
            Given::Reason(_) => 0.0,
        })
        .collect();
    let poly = resistances(filled.poly_resistance, &pdk.name)?;
    report.poly_typical_ohms = poly.typical;
    report.poly_high_ohms = poly.high;
    report.poly_low_ohms = poly.low;
    if report.poly_shapes == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // answer is one that the check can hold.
        return Ok(());
    }
    report.states = readings.states().into_iter().map(str::to_string).collect();
    report.activities = (readings.activities().into_iter())
        .map(str::to_string)
        .collect();
    if !report.activities.is_empty() {
        report.activities_unchecked = ACTIVITIES_UNCHECKED.to_string();
    }
    if report.states.is_empty() {
        // Nothing that the check reads, and so nothing to simulate.
        return Ok(());
    }
    let tech = Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
    let least_um = if hazard == NARROW {
        let layer = tech.layer("poly").map_err(signoff_readings::tech_failure)?;
        layer.min_width_nm as f64 / 1000.0
    } else {
        0.0
    };
    report.least_um = least_um;
    report.drop_limit_mv = figures.get(1).copied().unwrap_or(0.0);
    let conditions = readings.conditions(&tech, target.target, pdk)?;
    report.conditions = described(&conditions);
    let measured = (late.pool)()?;
    let states = dc_states(&measured, &report.states);
    // poly.py's `measure_poly`: the cell flat, its inlets, poly meshed, what
    // enters its regions at each DC state, and each run of its poly.
    let flat = Flat::of(target.tree, target.package)?;
    let found = inlets(target.tree, target.package, pdk, &flat, true)?;
    let entering = (states.iter())
        .map(|(at, measured)| entering_of(&found, at, measured))
        .collect::<Result<Vec<_>, Failure>>()?;
    let cell = cell_of(&flat, pdk, &found.faces)?;
    let rules = rules(&tech, &flat.shapes, true)?;
    let transforms = signoff_electromigration::level1_transforms(target.tree);
    let (runs, problems) = em_poly::measure_poly_entering_with_transforms(
        &cell,
        &flat.held,
        &transforms,
        &rules,
        &tech,
        &entering,
        poly,
        MESH_SIZE,
        MESH_ASPECT,
    )
    .map_err(refused)?;
    if !problems.is_empty() {
        let words: Vec<String> = problems.iter().map(|p| p.words(&entering)).collect();
        return Err(Failure::Reported(words.join("\n")));
    }
    let ats: Vec<(String, String)> = (entering.iter())
        .map(|e| (e.state.clone(), e.condition.clone()))
        .collect();
    report.nets = held(
        &runs,
        &ats,
        hazard,
        figures[0],
        least_um,
        report.drop_limit_mv,
    )?;
    for net in &mut report.nets {
        for run in &mut net.runs {
            if !run.instance.is_empty() {
                if let Some(child) = target.readings.children.get(&run.instance) {
                    run.child = child.clone();
                }
                if let Some(field) = target.readings.child_fields.get(&run.instance) {
                    run.field = field.clone();
                }
            }
        }
    }
    // Each of Ledare's estimates that filled a figure of the hazard's
    // answer, each of which holds every net, with how many nets it held.
    for (k, of) in filled.hazards.iter().enumerate() {
        if *of != hazard {
            continue;
        }
        let mut words = (late.record)(k)?;
        let nets = report.nets.len();
        words.held = i32::try_from(nets)
            .map_err(|_| Raised::new(Class::ValueError, format!("Value out of range: {nets}")))?;
        report.estimated.push(words);
    }
    Ok(())
}

/// The readings of a DC state that the spec declares (`declared`), at
/// each condition, in the readings' order, each state found among the
/// declared through a set.
pub fn dc_states<'a>(
    measured: &'a Dict<At, Measured>,
    declared: &[String],
) -> Vec<(&'a At, &'a Measured)> {
    let declared: std::collections::HashSet<&str> = declared.iter().map(String::as_str).collect();
    (measured.iter())
        .filter(|(at, found)| {
            declared.contains(at.state.as_str()) && matches!(found, Measured::Held(_))
        })
        .collect()
}

/// readings.py's `currents` of the pool's `part`, refused as the check
/// refuses it (`pool_part`): each DC state's currents at each condition,
/// by device and terminal, and each activity's period, whose waveforms the
/// check doesn't read; a later reading of a state and condition in an
/// earlier one's place.
pub fn currents(part: PoolPart) -> Result<Dict<At, Measured>, Failure> {
    signoff_readings::pool_part(&part)?;
    let found = signoff_readings::currents(part)?;
    Ok((found.into_iter())
        .map(|(at, measured)| {
            let measured = match measured {
                Currents::Held(values) => Measured::Held(
                    (values.iter())
                        .map(|(device, terminals)| {
                            let terminals =
                                terminals.iter().map(|(t, v)| (t.to_string(), v)).collect();
                            (device.to_string(), terminals)
                        })
                        .collect(),
                ),
                Currents::Cycled(period) => Measured::Cycled {
                    times: period.times,
                    currents: Dict::new(),
                },
            };
            (at, measured)
        })
        .collect())
}
