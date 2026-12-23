// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias check's measuring (diode_bias.py's docstring says what it
//! holds and why), in Rust (proposals/done/layout_in_rust.md, step 16d): the
//! crate `signoff_diode_bias`, which the check's extension,
//! `ledare.signoff.diode_bias._diode_bias`, binds for diode_bias.py, and
//! which gives every report the bytes that diode_bias.py gave. It reads
//! the readings as the voltage check does (the crate `signoff_readings`),
//! each diode's junction and its devices as the voltage check's crate
//! gives them (`signoff_voltages`), and NumPy's operations to the bit
//! (`signoff_numpy`); what it refused it refuses in the same order, by its
//! class and its words (`Fault`).

use std::borrow::Cow;
use std::convert::Infallible;

use circuit_rust_proto::ledare::{Package, device};
use diode_bias_report_rust_proto::ledare::{DiodeBiasReport, DiodeFinding};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::voltage_figure::Figure;
use pdk_rust_proto::ledare::{Pdk, VoltageFigure, VoltageFigures, Voltages as VoltagesAnswer};
use signoff_readings::pool_measuring;
use signoff_readings::{
    At, Class, Dict, Failure, PoolPart, PoolReadings, Raised, Readings, Source, VoltageWaveforms,
    Voltages, described,
};
use signoff_rust_proto::ledare::DiodeBias;
use signoff_rust_proto::ledare::diode_bias::Answer;
use signoff_voltages::series;
use signoff_voltages::{Filled, Late, Placed, STATIC_RELTOL, TRANSIENT_RELTOL, Terminals, VNTOL};

/// The hazard, its field of `HazardAnswers`.
pub const HAZARD: &str = "diode_bias";

/// The voltage check's hazard, whose figures hold a diode.
pub const FIGURES: &str = signoff_voltages::HAZARD;

/// Why the check stopped: an error that its report records (its own, a
/// `DiodeBiasError`, the voltage check's, a `VoltagesError`, and
/// pool_measuring.py's `ERRORS`), what the Python raised, or what reading
/// the pool failed with in process (`Pool`).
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

impl<E> From<signoff_voltages::Fault> for Fault<E> {
    fn from(fault: signoff_voltages::Fault) -> Self {
        match fault {
            signoff_voltages::Fault::Voltages(words) | signoff_voltages::Fault::Reported(words) => {
                Fault::Reported(words)
            }
            signoff_voltages::Fault::Raised(raised) => Fault::Raised(raised),
            signoff_voltages::Fault::Pool(never) => match never {},
        }
    }
}

/// The forward bias that `limits`, the voltage check's figures, allow a
/// junction of MOSFET class `class` and `polarity`: a `DiodeBiasError`
/// where they give that MOSFET none (diode_bias.py's `figure`).
pub fn figure(
    limits: &VoltageFigures,
    class: &str,
    polarity: &str,
) -> Result<VoltageFigure, Fault> {
    for mosfets in &limits.mosfets {
        let of = if polarity == "nmos" {
            &mosfets.nmos
        } else {
            &mosfets.pmos
        };
        if mosfets.device_class == class
            && let Some(found) = of.as_option()
        {
            return Ok(found.forward_bias.as_option().cloned().unwrap_or_default());
        }
    }
    Err(Fault::Reported(format!(
        "the voltage check's figures give no {polarity} of class {class}, whose junction's \
         forward bias holds a diode"
    )))
}

/// A diode's anode less its cathode where that is highest: its value,
/// where, how far into its period over an activity, and the most that its
/// forward bias is beyond its tolerance at any time.
#[derive(Clone, Debug, PartialEq)]
pub struct Worst {
    pub volts: f64,
    pub at: At,
    pub into: Option<f64>,
    pub beyond: f64,
}

fn terminal<'a, T>(terminals: &'a Dict<String, T>, name: &str) -> Result<&'a T, Raised> {
    terminals
        .get(&name.to_string())
        .ok_or_else(|| Raised::key(name))
}

/// A diode's readings measured in turn, as `worst` measures them: its
/// anode less its cathode where highest so far, where, and how far into
/// its period; the most that its forward bias is beyond its tolerance; the
/// two buffers that each reading reuses; and what measuring a reading
/// raised, the first, which `worst` raises once every reading is found, as
/// the Python found them all before it measured any.
struct Measuring<'a> {
    found: Option<(f64, &'a At, Option<f64>)>,
    beyond: f64,
    across: Vec<f64>,
    excess: Vec<f64>,
    raised: Option<Raised>,
}

impl<'a> Measuring<'a> {
    /// The reading at `at` of `anode` and `cathode`, over a period of
    /// `times` or at a DC state, at the analysis's `reltol`, measured,
    /// unless a reading before it raised.
    fn measure(
        &mut self,
        at: &'a At,
        anode: &[f64],
        cathode: &[f64],
        times: Option<&[f64]>,
        reltol: f64,
    ) {
        if self.raised.is_none()
            && let Err(raised) = self.reading(at, anode, cathode, times, reltol)
        {
            self.raised = Some(raised);
        }
    }

    fn reading(
        &mut self,
        at: &'a At,
        anode: &[f64],
        cathode: &[f64],
        times: Option<&[f64]>,
        reltol: f64,
    ) -> Result<(), Raised> {
        let across = &mut self.across;
        series::zip_into(across, anode, cathode, signoff_numpy::subtract)?;
        let k = series::argmax(across)?;
        let higher = match self.found {
            None => true,
            Some((volts, _, _)) => across[k] > volts,
        };
        if higher {
            let into = match times {
                None => None,
                Some(times) => {
                    let late = series::index(times.len(), k as isize)?;
                    let start = series::index(times.len(), 0)?;
                    Some(signoff_numpy::subtract(times[late], times[start]))
                }
            };
            self.found = Some((across[k], at, into));
        }
        // `np.maximum(0.0, across) - holding.tolerance(reltol, VOLTS,
        // anode, cathode)`, element by element as NumPy broadcasts them,
        // in NumPy's order of operations: across's length, which the
        // anode and the cathode broadcast to. A sum of magnitudes, and its
        // product by reltol, are never invalid; a difference, of two
        // infinities, gives x86's NaN (signoff_numpy's `subtract`).
        let pick = |s: &[f64], k: usize| if s.len() == 1 { s[0] } else { s[k] };
        self.excess.clear();
        self.excess.extend(across.iter().enumerate().map(|(k, &x)| {
            let total = (0.0 + pick(anode, k).abs()) + pick(cathode, k).abs();
            let within = reltol * total + 2.0 * VNTOL;
            signoff_numpy::subtract(signoff_numpy::maximum(0.0, x), within)
        }));
        let most = series::max(&self.excess)?;
        if most > self.beyond {
            self.beyond = most;
        }
        Ok(())
    }
}

/// The diode of the units `units`, its anode less its cathode where that is
/// highest, of any of them, at
/// `states` and then over `periods`, each period's waveforms fetched by
/// `fetch` where they aren't held, the earliest where several are as high
/// (diode_bias.py's `_worst`). `named` names it in an error. Each reading
/// is measured as it is found, a fetched period's waveforms let go once
/// measured, and what measuring one raised is raised once every reading
/// is found (`Measuring`).
pub fn worst<E>(
    units: &[String],
    named: &str,
    states: &Dict<At, Voltages>,
    periods: &Dict<At, VoltageWaveforms>,
    fetch: &dyn Fn(usize, usize) -> Result<Terminals, Fault<E>>,
) -> Result<Worst, Fault<E>> {
    let mut measuring = Measuring {
        found: None,
        beyond: f64::NEG_INFINITY,
        across: Vec::new(),
        excess: Vec::new(),
        raised: None,
    };
    let missing =
        |at: &At| Fault::<E>::Reported(format!("{} gives no voltages of {named}", at.describe()));
    let each = |at| units.iter().map(move |unit| (at, unit));
    for ((at, volts), unit) in states.iter().flat_map(each) {
        let terminals = volts.get(unit).ok_or_else(|| missing(at))?;
        let anode = terminals.get("a").ok_or_else(|| Raised::key("a"))?;
        let cathode = terminals.get("c").ok_or_else(|| Raised::key("c"))?;
        measuring.measure(
            at,
            std::slice::from_ref(&anode),
            std::slice::from_ref(&cathode),
            None,
            STATIC_RELTOL,
        );
    }
    for ((at, period), unit) in periods
        .iter()
        .flat_map(|read| units.iter().map(move |unit| (read, unit)))
    {
        let held = period.volts.get(unit).ok_or_else(|| missing(at))?;
        let times = Some(&period.times[..]);
        match held {
            Source::Owned(terminals) => {
                let anode = terminal(terminals, "a")?;
                let cathode = terminal(terminals, "c")?;
                measuring.measure(at, anode, cathode, times, TRANSIENT_RELTOL);
            }
            Source::At { reading, device } => {
                let fetched = fetch(*reading, *device)?;
                let anode = terminal(&fetched, "a")?;
                let cathode = terminal(&fetched, "c")?;
                measuring.measure(at, anode, cathode, times, TRANSIENT_RELTOL);
            }
        }
    }
    if let Some(raised) = measuring.raised {
        return Err(raised.into());
    }
    let (found, beyond) = (measuring.found, measuring.beyond);
    let Some((volts, at, into)) = found else {
        return Err(Fault::Reported(format!(
            "no DC state and no activity gives {named}"
        )));
    };
    Ok(Worst {
        volts,
        at: at.clone(),
        into,
        beyond,
    })
}

/// Each diode of `devices`, in their order, its anode less its cathode
/// where highest, its forward bias held to the forward bias that `limits`
/// allow its junction, or unchecked where they give none, with why
/// (diode_bias.py's `findings`).
pub fn findings<E>(
    pdk: &Pdk,
    devices: &[Placed],
    limits: &VoltageFigures,
    states: &Dict<At, Voltages>,
    periods: &Dict<At, VoltageWaveforms>,
    fetch: &dyn Fn(usize, usize) -> Result<Terminals, Fault<E>>,
) -> Result<Vec<DiodeFinding>, Fault<E>> {
    let mut found = Vec::new();
    for placed in devices {
        let Some(device::Kind::PdkDiode(diode)) = &placed.device.kind else {
            continue;
        };
        let named = signoff_items::device(&placed.instances, &placed.device.name);
        let class = diode.device_class.clone();
        let (junction_class, polarity) = signoff_voltages::junction(pdk, &class)?;
        let key = signoff_voltages::junction_key(&junction_class, polarity);
        let worst = worst(&placed.units, &named, states, periods, fetch)?;
        let mut finding = DiodeFinding {
            item: named,
            device_class: class,
            junction: key.clone(),
            volts: worst.volts,
            state: worst.at.state.clone(),
            condition: worst.at.condition.clone(),
            beyond_v: worst.beyond,
            time_s: worst.into,
            ..Default::default()
        };
        let held = figure(limits, &junction_class, polarity).map_err(lift)?;
        match &held.figure {
            Some(Figure::Unchecked(u)) => finding.unchecked = u.reason.clone(),
            None => {
                return Err(Fault::Reported(format!(
                    "the voltage check's figures give no forward bias of {key}, nor why"
                )));
            }
            Some(Figure::AtMost(q)) => {
                // Python's max(0.0, volts): 0.0 unless the value is larger.
                let value = if worst.volts > 0.0 { worst.volts } else { 0.0 };
                let limit = quantity::value_in(q, "V")
                    .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
                let holds = signoff_holding::held(&value, limit, &worst.beyond)
                    .unwrap_or_else(|never| match never {});
                finding.limit_v = holds.limit;
                finding.ratio = holds.ratio;
                finding.over = holds.over;
            }
        }
        found.push(finding);
    }
    Ok(found)
}

fn answer_kind(answer: &DiodeBias) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// The report that `target`'s action writes of the circuit `package`,
/// whose spec and pool it reads in `readings`, on `pdk`, which answers the
/// hazard by `answer`, what it reads late read where it reads it by
/// `late`, with the voltage check's figures filled from Ledare's estimates
/// where `filled` gives them (diode_bias.py's `measure_target`, whose
/// docstring says what it records and when).
pub fn measure_target<'d, E, F, P, D, R>(
    package: &Package,
    pdk: &Pdk,
    answer: &DiodeBias,
    readings: &PoolReadings,
    late: Late<P, D, R>,
    target: &str,
    filled: Option<&Filled<'_>>,
) -> Result<DiodeBiasReport, Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    R: Fn(usize) -> Result<EstimatedFigure, Fault<E>>,
{
    let readings = Readings(readings);
    let mut report = DiodeBiasReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    report.diodes = pool_measuring::count(package, &[circuit::devices::Kind::PdkDiode])?.int32()?;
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
        report.diodes != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    report.source = answer.source.clone();
    report.guideline = answer.guideline;
    report.rule = match &answer.answer {
        Some(Answer::Limits(rules)) => rules.rule.clone(),
        _ => String::new(),
    };
    let empty = VoltagesAnswer::default();
    let figures = match filled {
        None => pdk
            .signoff
            .as_option()
            .and_then(|s| s.voltages.as_option())
            .unwrap_or(&empty),
        Some(filled) => filled.answers,
    };
    let limits = signoff_voltages::limits_of(figures);
    report.kind = limits.kind;
    report.figures_source = figures.source.clone();
    match measured(
        &mut report,
        pdk,
        answer,
        &readings,
        late,
        target,
        figures,
        &limits,
        filled,
    ) {
        Ok(()) => Ok(report),
        Err(Fault::Reported(words)) => {
            // What the block's use, its circuit or the PDK's answers give
            // the check that it can't take.
            report.findings.clear();
            report.estimated.clear();
            report.error = words;
            Ok(report)
        }
        Err(other) => Err(other),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
#[allow(clippy::too_many_arguments)]
fn measured<'d, E, F, P, D, R>(
    report: &mut DiodeBiasReport,
    pdk: &Pdk,
    answer: &DiodeBias,
    readings: &Readings<'_>,
    late: Late<P, D, R>,
    target: &str,
    figures: &VoltagesAnswer,
    limits: &VoltageFigures,
    filled: Option<&Filled<'_>>,
) -> Result<(), Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
    R: Fn(usize) -> Result<EstimatedFigure, Fault<E>>,
{
    let empty_rules =
        matches!(&answer.answer, Some(Answer::Limits(rules)) if rules.rule.is_empty());
    figures::required(&pdk.name, HAZARD, answer_kind(answer), empty_rules)
        .map_err(Fault::Reported)?;
    let empty_figures = signoff_voltages::answer_kind(figures) == Some("limits")
        && signoff_voltages::no_figures(limits);
    figures::required(
        &pdk.name,
        FIGURES,
        signoff_voltages::answer_kind(figures),
        empty_figures,
    )
    .map_err(Fault::Reported)?;
    if report.diodes == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // answers are ones that the check can hold.
        return Ok(());
    }
    report.states = readings.states().into_iter().map(str::to_string).collect();
    report.activities = readings
        .activities()
        .into_iter()
        .map(str::to_string)
        .collect();
    let tech = tech::Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
    let conditions = readings.conditions(&tech, target, pdk)?;
    report.conditions = described(&conditions);
    let (part, fetch) = (late.pool)()?;
    signoff_readings::pool_part(&part)?;
    let read = signoff_readings::voltages(part)?;
    let dut = (late.dut)()?;
    let devices =
        signoff_voltages::with_units(signoff_voltages::placed(&dut)?, read.names().iter());
    let found = findings(pdk, &devices, limits, &read.states, &read.periods, &fetch)?;
    report.findings.extend(found);
    let fills = filled.map_or(&[][..], |f| &f.fills[..]);
    for (k, fill) in fills.iter().enumerate() {
        if fill.hazard != FIGURES || fill.field != signoff_voltages::FORWARD_BIAS {
            continue;
        }
        let held = report
            .findings
            .iter()
            .filter(|f| f.junction == fill.figure)
            .count();
        if held == 0 {
            continue;
        }
        let words = EstimatedFigure {
            held: held as i32,
            ..(late.record)(k)?
        };
        for finding in report.findings.iter_mut() {
            if finding.junction == fill.figure {
                finding.estimate = words.estimate.clone();
            }
        }
        report.estimated.push(words);
    }
    Ok(())
}

fn lift<E>(fault: Fault) -> Fault<E> {
    match fault {
        Fault::Reported(words) => Fault::Reported(words),
        Fault::Raised(raised) => Fault::Raised(raised),
        Fault::Pool(never) => match never {},
    }
}

#[cfg(test)]
#[path = "diode_bias_tests.rs"]
mod tests;
