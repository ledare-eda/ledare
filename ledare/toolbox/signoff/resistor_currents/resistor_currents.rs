// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor current check's measuring and its guideline's, the current
//! that the PDK prefers (resistor_currents.py's docstring says what they
//! hold and why), in Rust (proposals/done/layout_in_rust.md, step 16e): the
//! crate `signoff_resistor_currents`, which the check's extension,
//! `ledare.signoff.resistor_currents._resistor_currents`, binds for
//! resistor_currents.py, and the checks' programs run, and which gives
//! every report the bytes that resistor_currents.py gave. It reads the
//! readings' currents as the voltage check reads their voltages (the crate
//! `signoff_readings`), the block's devices as the voltage check's crate
//! walks them, of the crate that they share without its report's schema
//! (`signoff_devices::flat_devices`, operating_point.py's `flat_devices`),
//! and NumPy's maximum to the bit (`signoff_numpy`); what
//! it refused it refuses in the same order, by its class and its words
//! (`Fault`).

use std::borrow::Cow;
use std::convert::Infallible;

use circuit_rust_proto::ledare::{Package, PdkResistor, device};
use pdk_rust_proto::ledare::Pdk;
use resistor_currents_report_rust_proto::ledare::{ResistorCurrentFinding, ResistorCurrentsReport};
use signoff_devices::{Placed, STATIC_RELTOL, Terminals};
use signoff_readings::pool_measuring;
use signoff_readings::{
    At, Class, Currents, Dict, Failure, PoolPart, PoolReadings, Raised, Readings, Source,
    VoltageWaveforms, Voltages, described,
};
use signoff_rust_proto::ledare::resistor_current_figure::Figure;
use signoff_rust_proto::ledare::resistor_currents::Answer;
use signoff_rust_proto::ledare::{ResistorCurrentFigure, ResistorCurrentFigures, ResistorCurrents};

/// The resistor current check's hazard, its field of `HazardAnswers`.
pub const RESISTOR_CURRENTS: &str = "resistor_currents";

/// The guideline's, the current that the PDK prefers.
pub const PREFERRED_RESISTOR_CURRENTS: &str = "preferred_resistor_currents";

/// Why no figure holds the activities' currents, which the report gives
/// unchecked (resistor_currents.py's `TRANSIENTS_UNCHECKED`).
pub const TRANSIENTS_UNCHECKED: &str = "no figure holds them: the PDK's source doesn't say \
    whether its figure is an average, an RMS or a peak, so each resistor's peak is given, the \
    highest of the three";

/// A resistor's two ends, as its device names them.
const ENDS: [&str; 2] = ["a", "b"];

/// Why the check stopped: an error that its report records (its own, a
/// `ResistorCurrentsError`, and pool_measuring.py's `ERRORS`), what the
/// Python raised, or what reading the pool failed with in process
/// (`Pool`).
#[derive(Debug)]
pub enum Fault<E = Infallible> {
    Reported(String),
    Raised(Raised),
    Pool(E),
}

impl<E> From<Raised> for Fault<E> {
    fn from(raised: Raised) -> Self {
        Fault::Raised(raised)
    }
}

impl<E> From<Failure> for Fault<E> {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Reported(words) => Fault::Reported(words),
            Failure::Raised(raised) => Fault::Raised(raised),
        }
    }
}

/// Where the check reads late what resistor_currents.py read only where it
/// measured, as a sweep or a test may build it in process: the pool's part
/// (`pool`), with what fetches its periods' devices' currents, and the
/// block under test (`dut`). Of a file's readings, each is the file's.
pub struct Late<P, D> {
    pub pool: P,
    pub dut: D,
}

/// A resistor's width, in um: each strip's times their number, its
/// `multiplier`, as Python divided their product, an int, by 1000, rounded
/// once (resistor_currents.py's `width_um`).
pub fn width_um(resistor: &PdkResistor) -> f64 {
    let strips = i128::from(resistor.multiplier.max(1));
    python_int::true_division(i128::from(resistor.width_nm) * strips, 1000)
}

/// Python's `max(abs(a), abs(b))` of a resistor's ends' currents: the
/// first's unless the second's is larger, as `max` compares them.
fn larger(first: f64, second: f64) -> f64 {
    if second > first { second } else { first }
}

/// The figure of resistor class `class` in `limits`, the PDK's answer to
/// `hazard`: the first of that class, a `ResistorCurrentsError` where it
/// gives none, nor why (resistor_currents.py's `figure`).
pub fn figure<'a>(
    limits: &'a ResistorCurrentFigures,
    class: &str,
    hazard: &str,
) -> Result<&'a ResistorCurrentFigure, String> {
    for found in &limits.resistors {
        if found.device_class == class {
            if found.figure.is_none() {
                break;
            }
            return Ok(found);
        }
    }
    Err(format!(
        "the PDK gives no figure of resistor class {class}, nor why (signoff.{hazard})"
    ))
}

/// `found`'s worst current per um held to `figure`, its class's: its
/// limit, their ratio and whether it is over it beyond its tolerance, the
/// operating point's reltol of itself (resistor_currents.py's `held`), or
/// why the source gives none.
pub fn held(
    found: &mut ResistorCurrentFinding,
    figure: &ResistorCurrentFigure,
) -> Result<(), Raised> {
    // A figure of neither kind, which `figure` never gives, read as one
    // of an unset quantity, as the Python read it.
    let unset = quantity_rust_proto::ledare::Quantity::default();
    let at_most = match &figure.figure {
        Some(Figure::Unchecked(unchecked)) => {
            found.unchecked = unchecked.reason.clone();
            return Ok(());
        }
        Some(Figure::AtMost(at_most)) => &**at_most,
        None => &unset,
    };
    let value = found.ma_per_um;
    let tolerance = signoff_holding::tolerance(&STATIC_RELTOL, &[value], || Ok(0.0))
        .unwrap_or_else(|never: Infallible| match never {});
    let beyond = value - tolerance;
    let limit = quantity::value_in(at_most, "mA/um")
        .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
    let holds = signoff_holding::held(&value, limit, &beyond)
        .unwrap_or_else(|never: Infallible| match never {});
    found.beyond_ma_per_um = beyond;
    found.limit_ma_per_um = holds.limit;
    found.ratio = holds.ratio;
    found.over = holds.over;
    Ok(())
}

/// The PDK resistors of `devices`, in their order, each with its device's
/// resistor (resistor_currents.py's `resistors`).
fn resistors(devices: &[Placed]) -> impl Iterator<Item = (&Placed, &PdkResistor)> {
    devices
        .iter()
        .filter_map(|placed| match &placed.device.kind {
            Some(device::Kind::PdkResistor(resistor)) => Some((placed, &**resistor)),
            _ => None,
        })
}

/// The finding of `placed`, a resistor, at its worst current, `amperes`,
/// at `at` (resistor_currents.py's `_finding`): its current per um, a
/// ZeroDivisionError of a width of 0, as Python's float division raised.
fn finding(
    placed: &Placed,
    resistor: &PdkResistor,
    amperes: f64,
    at: &At,
) -> Result<ResistorCurrentFinding, Raised> {
    let width = width_um(resistor);
    let ma = amperes * 1e3;
    if width == 0.0 {
        return Err(Raised::new(
            Class::ZeroDivisionError,
            "float division by zero",
        ));
    }
    let (instance, local_item) = match placed.instances.split_first() {
        Some((first, rest)) => (
            first.clone(),
            signoff_items::device(rest, &placed.device.name),
        ),
        None => (String::new(), String::new()),
    };
    Ok(ResistorCurrentFinding {
        item: signoff_items::device(&placed.instances, &placed.device.name),
        device_class: resistor.device_class.clone(),
        width_um: width,
        ma,
        ma_per_um: ma / width,
        state: at.state.clone(),
        condition: at.condition.clone(),
        instance,
        local_item,
        ..Default::default()
    })
}

/// Each resistor of `devices`, its worst current per um at `states`, the
/// earliest where several are as bad, against its class's figure in
/// `limits`, the PDK's answer to `hazard`; in the order of `devices`
/// (resistor_currents.py's `state_findings`).
pub fn state_findings<E>(
    limits: &ResistorCurrentFigures,
    devices: &[Placed],
    states: &[(&At, &Voltages)],
    hazard: &str,
) -> Result<Vec<ResistorCurrentFinding>, Fault<E>> {
    let mut found = Vec::new();
    for (placed, resistor) in resistors(devices) {
        let class_figure =
            figure(limits, &resistor.device_class, hazard).map_err(Fault::Reported)?;
        let item = signoff_items::device(&placed.instances, &placed.device.name);
        let mut worst: Option<(f64, &At)> = None;
        for &(at, currents) in states {
            let terminals = currents.get(&placed.flat).ok_or_else(|| {
                Fault::<E>::Reported(format!(
                    "{} gives no currents of {item}'s terminals",
                    at.describe()
                ))
            })?;
            let end = |name: &str| terminals.get(name).ok_or_else(|| Raised::key(name));
            let amperes = larger(end(ENDS[0])?.abs(), end(ENDS[1])?.abs());
            if worst.is_none_or(|(most, _)| amperes > most) {
                worst = Some((amperes, at));
            }
        }
        let Some((amperes, at)) = worst else {
            continue;
        };
        let mut finding = finding(placed, resistor, amperes, at)?;
        held(&mut finding, class_figure)?;
        found.push(finding);
    }
    Ok(found)
}

/// Each resistor of `devices`, its peak current per um over `periods`,
/// each period's devices' currents fetched by `fetch` where they aren't
/// held, unchecked, as no figure holds it; in the order of `devices`
/// (resistor_currents.py's `transient_findings`).
pub fn transient_findings<E>(
    devices: &[Placed],
    periods: &[(&At, &VoltageWaveforms)],
    fetch: &dyn Fn(usize, usize) -> Result<Terminals, Fault<E>>,
) -> Result<Vec<ResistorCurrentFinding>, Fault<E>> {
    let mut found = Vec::new();
    for (placed, resistor) in resistors(devices) {
        let item = signoff_items::device(&placed.instances, &placed.device.name);
        let mut worst: Option<(f64, &At)> = None;
        for &(at, period) in periods {
            let held = period.volts.get(&placed.flat).ok_or_else(|| {
                Fault::<E>::Reported(format!(
                    "{} gives no currents of {item}'s terminals",
                    at.describe()
                ))
            })?;
            let fetched;
            let terminals = match held {
                Source::Owned(terminals) => terminals,
                Source::At { reading, device } => {
                    fetched = fetch(*reading, *device)?;
                    &fetched
                }
            };
            // `float(abs(terminals[end]).max())` of each end in turn.
            let peak = |name: &str| -> Result<f64, Raised> {
                let values = terminals
                    .get(&name.to_string())
                    .ok_or_else(|| Raised::key(name))?;
                let magnitudes: Vec<f64> = values.iter().map(|v| v.abs()).collect();
                signoff_numpy::max(&magnitudes).ok_or_else(|| {
                    Raised::new(
                        Class::ValueError,
                        "zero-size array to reduction operation maximum which has no identity",
                    )
                })
            };
            let first = peak(ENDS[0])?;
            let amperes = larger(first, peak(ENDS[1])?);
            if worst.is_none_or(|(most, _)| amperes > most) {
                worst = Some((amperes, at));
            }
        }
        let Some((amperes, at)) = worst else {
            continue;
        };
        let mut finding = finding(placed, resistor, amperes, at)?;
        finding.unchecked = TRANSIENTS_UNCHECKED.to_string();
        found.push(finding);
    }
    Ok(found)
}

/// The field of `answer`'s oneof that it sets, by its name; None where it
/// sets none.
fn answer_kind(answer: &ResistorCurrents) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Whether `limits` sets none of its fields, as `ListFields()` finds none:
/// fields that the schema lacks are unknown to it, and aren't figures. A
/// field added to the schema fails to compile here until it is judged.
fn no_figures(limits: &ResistorCurrentFigures) -> bool {
    let ResistorCurrentFigures {
        kind,
        resistors,
        __buffa_unknown_fields: _,
    } = limits;
    *kind == ResistorCurrentFigures::default().kind && resistors.is_empty()
}

/// The report that `target`'s action writes of the circuit `package`,
/// whose spec and pool it reads in `readings`, on `pdk`, which answers
/// `hazard`, `resistor_currents` or `preferred_resistor_currents`, by
/// `answer`, what it reads late read where it reads it by `late`
/// (resistor_currents.py's `measure_target`, whose docstring says what it
/// records and when).
pub fn measure_target<'d, E, F, P, D>(
    package: &Package,
    pdk: &Pdk,
    hazard: &str,
    answer: &ResistorCurrents,
    readings: &PoolReadings,
    late: Late<P, D>,
    target: &str,
) -> Result<ResistorCurrentsReport, Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
{
    let readings = Readings(readings);
    let mut report = ResistorCurrentsReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    report.resistor_count =
        pool_measuring::count(package, &[circuit::devices::Kind::PdkResistor])?.int32()?;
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
        target,
        report.resistor_count != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    let empty = ResistorCurrentFigures::default();
    let limits = match &answer.answer {
        Some(Answer::Limits(limits)) => &**limits,
        _ => &empty,
    };
    report.kind = limits.kind;
    report.source = answer.source.clone();
    report.guideline = answer.guideline;
    match measured(
        &mut report,
        pdk,
        hazard,
        answer,
        limits,
        &readings,
        late,
        target,
    ) {
        Ok(()) => Ok(report),
        Err(Fault::Reported(words)) => {
            // What the block's use, its circuit or the PDK's answer gives
            // the check that it can't take.
            report.resistors.clear();
            report.transients.clear();
            report.error = words;
            Ok(report)
        }
        Err(other) => Err(other),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
#[allow(clippy::too_many_arguments)]
fn measured<'d, E, F, P, D>(
    report: &mut ResistorCurrentsReport,
    pdk: &Pdk,
    hazard: &str,
    answer: &ResistorCurrents,
    limits: &ResistorCurrentFigures,
    readings: &Readings<'_>,
    late: Late<P, D>,
    target: &str,
) -> Result<(), Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
{
    let empty = answer_kind(answer) == Some("limits") && no_figures(limits);
    figures::required(&pdk.name, hazard, answer_kind(answer), empty).map_err(Fault::Reported)?;
    if report.resistor_count == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // answer is one that the check can hold.
        return Ok(());
    }
    report.states = readings.states().into_iter().map(str::to_string).collect();
    report.activities = readings
        .activities()
        .into_iter()
        .map(str::to_string)
        .collect();
    if !report.activities.is_empty() {
        report.transients_unchecked = TRANSIENTS_UNCHECKED.to_string();
    }
    let devices = signoff_devices::flat_devices(&*(late.dut)()?)?;
    let tech = tech::Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
    let conditions = readings.conditions(&tech, target, pdk)?;
    report.conditions = described(&conditions);
    let (part, fetch) = (late.pool)()?;
    signoff_readings::pool_part(&part)?;
    let measured: Dict<At, Currents> = signoff_readings::currents(part)?;
    // The DC states' held currents and the activities' periods, by the
    // names that the spec declares, in the readings' order.
    let states: Vec<(&At, &Voltages)> = measured
        .iter()
        .filter_map(|(at, found)| match found {
            Currents::Held(held) if report.states.contains(&at.state) => Some((at, held)),
            _ => None,
        })
        .collect();
    let periods: Vec<(&At, &VoltageWaveforms)> = measured
        .iter()
        .filter_map(|(at, found)| match found {
            Currents::Cycled(period) if report.activities.contains(&at.state) => Some((at, period)),
            _ => None,
        })
        .collect();
    if !report.states.is_empty() {
        let found = state_findings(limits, &devices, &states, hazard)?;
        report.resistors.extend(found);
    }
    if !report.activities.is_empty() {
        let found = transient_findings(&devices, &periods, &fetch)?;
        report.transients.extend(found);
    }
    for finding in report
        .resistors
        .iter_mut()
        .chain(report.transients.iter_mut())
    {
        if finding.instance.is_empty() {
            continue;
        }
        if let Some(target) = readings.0.children.get(&finding.instance) {
            finding.child = target.clone();
        }
        if let Some(field) = readings.0.child_fields.get(&finding.instance) {
            finding.field = field.clone();
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "resistor_currents_tests.rs"]
mod tests;
