//! The poly checks' tests' verdict on their reports, from a report alone
//! (poly_currents_reading.py; proposals/layout_in_rust.md, step 16i): its
//! target's opt-out, through `pool_reading` (`judge`); what kept the check
//! from measuring; what the target takes of Ledare's estimates of the
//! figures, a decline, whose nets nothing then judges, or its own figure,
//! which holds each net in the estimate's place (`as_taken`); each net over
//! its figure against what the target lists (`known_problems`); and the
//! report for people (`summary`, `describe`). It judges both hazards alike,
//! `poly_currents` and the guideline beside it, `narrow_poly`, each by its
//! own key (`check`). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), whose binding,
//! `ledare.signoff.poly_currents._poly_currents_reading`,
//! poly_currents_reading.py gives until the tests' program is Rust (16i-15).
//!
//! The verdict marks the report here as the target sees it, as the Python
//! marked its message, so that a caller in Rust, the sign-off table's,
//! reads the report as marked; and it records each mark, in the Python's
//! order (`Event`), which the binding gives back for the Python to make on
//! its own message, so that a str that the message refuses, a lone
//! surrogate, leaves it as the Python's did. Every str that the Python
//! gives is its code points, as pool_reading.rs takes it; the report here
//! holds such a str's text where it is valid. What the Python raised of its
//! figures and its keys is refused as it raised it (`Raised`), after the
//! marks before it.

use std::collections::{BinaryHeap, HashMap, HashSet};

use listing::{Bytes, Dict, Taken};
use poly_currents_report_rust_proto::ledare::{
    PolyCurrentsReport as Report, PolyNet as Net, PolyRun as Run,
};
use pool_reading::{Declared, OptOut};
use python_format::{format_g, format_general};
use std::cmp::Reverse;

#[cfg(test)]
#[path = "poly_currents_reading_tests.rs"]
mod tests;

/// The keys that name the checks in `known_violations` and `unchecked`: the
/// current per um of a run of poly's width, and the guideline beside it.
pub const CHECK: &str = "poly_currents";
pub const NARROW: &str = "narrow_poly";

/// What the check reads at the declared states.
pub const READS: &str = "its poly's currents";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "poly";

/// The field of `narrow_poly`'s answer that its drop figure is.
pub const DROP_FIELD: &str = "drop";

/// A width that is the figure's, on the grid, isn't narrower than it, and a
/// drop at the figure is critical (`_EXACT`).
const EXACT: f64 = 1e-9;

/// The reltol of the DC states' `Op`, which holds a run's current per um
/// (tolerances.py's `STATIC_RELTOL`, which a test holds this to).
pub const STATIC_RELTOL: f64 = 1e-6;

/// Two figures nearer than this are tied, as a fraction of the larger
/// (ties.py's `TIES`).
const TIES: f64 = 1e-6;

/// A figure within this of nought, as a fraction of its net's largest, is
/// its net's rounding (ties.py's `NOISE`).
const NOISE: f64 = 1e-7;

/// Each check, for people, as its test and its failures name it (`NAMES`),
/// by its key's code points: none of another key, which the Python's
/// lookup raised a KeyError of.
pub fn name(check: &[u8]) -> Option<&'static str> {
    if check == CHECK.as_bytes() {
        Some("poly current")
    } else if check == NARROW.as_bytes() {
        Some("narrow poly")
    } else {
        None
    }
}

/// What the Python raised: a float division by zero; the IndexError of a
/// net of no runs, where its worst is read; the KeyError of a check of no
/// name, of its code points; or, of a mark of a str of a lone surrogate's
/// code points, what its message refused before the mark changed
/// anything, which the report here refuses alike, its event the last,
/// which the Python's replay refuses. Or, of the binding's entries, where
/// the net of an entry whose pin isn't a float is marked with it, after
/// its why, that entry, by its item's code points, which the binding
/// refuses as no float (`known_problems_given`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    ZeroDivision,
    Index,
    Key(Bytes),
    Unencodable,
    Pin(Bytes),
}

impl Raised {
    /// The class and words of what the Python raised, but a KeyError's
    /// key, which the binding gives as the str of its code points.
    pub fn python(&self) -> (&'static str, &'static str) {
        match self {
            Raised::ZeroDivision => ("ZeroDivisionError", "float division by zero"),
            Raised::Index => ("IndexError", "list index out of range"),
            Raised::Key(_) => ("KeyError", ""),
            Raised::Unencodable => ("unencodable", ""),
            Raised::Pin(_) => ("pin", ""),
        }
    }
}

/// `bytes` as the str that a mark sets, after `event`, which the Python's
/// replay makes, is recorded; `Unencodable` where they are a lone
/// surrogate's code points.
fn encodable(bytes: &[u8], event: Event, events: &mut Vec<Event>) -> Result<String, Raised> {
    events.push(event);
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| Raised::Unencodable)
}

fn named(check: &[u8]) -> Result<&'static str, Raised> {
    name(check).ok_or_else(|| Raised::Key(check.to_vec()))
}

/// A mark of the verdict's on the report, in the order that the Python made
/// it, of a net by its index and of a run by its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `report.unchecked`, the opt-out's reason.
    Unchecked(Bytes),
    /// Every net dropped, of an estimate that the target declines.
    Dropped,
    /// `report.drop_limit_mv`.
    DropLimit(f64),
    /// A net's `limit`.
    Limit { net: usize, limit: f64 },
    /// A run's `ratio`, of `narrow_poly` its `critical`, and its `over`.
    Run {
        net: usize,
        run: usize,
        ratio: f64,
        critical: Option<bool>,
        over: bool,
    },
    /// A net's runs in a new order, copies of those at `order`'s places,
    /// and its `ratio` and `over`.
    Ordered {
        net: usize,
        order: Vec<usize>,
        ratio: f64,
        over: bool,
    },
    /// A listed net's `known` and `at_most`, none of an entry whose pin
    /// is refused after its why.
    Known {
        net: usize,
        why: Bytes,
        at_most: Option<f64>,
    },
}

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// The figures that a run's verdicts read, its current per um and its drop
/// (`judged_of`): those that the check judged, where the report gives them
/// apart, else its own.
pub fn judged_of(run: &Run) -> (f64, f64) {
    (
        run.judged_ma_per_um.unwrap_or(run.ma_per_um),
        run.judged_drop_mv.unwrap_or(run.drop_mv),
    )
}

/// Whether `a` and `b` are close, as Python's `math.isclose(a, b,
/// rel_tol=1e-9)` says.
fn close(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let difference = (b - a).abs();
    difference <= (1e-9 * b).abs() || difference <= (1e-9 * a).abs()
}

/// Whether figures `a` and `b` are tied (ties.py's `tied`).
fn tied(a: f64, b: f64, zero: f64) -> bool {
    if !(a.is_finite() && b.is_finite()) {
        return a == b;
    }
    (a - b).abs() <= TIES * a.abs().max(b.abs()) || (a.abs() <= zero && b.abs() <= zero)
}

/// `ks`, positions, from the largest `value` down, each next the first by
/// position of those tied with the largest left (ties.py's `ordered`);
/// where a value is NaN, as Python's `sorted` by the value, from the
/// largest down, ordered them.
fn ordered(ks: &[usize], value: &[f64], zero: f64) -> Vec<usize> {
    if ks.iter().any(|&k| value[k].is_nan()) {
        let mut sorted = ks.to_vec();
        voltages_reading::python_sort::sort(&mut sorted, |&a, &b| -value[a] < -value[b]);
        return sorted;
    }
    let mut order = ks.to_vec();
    order.sort_unstable();
    order.sort_by(|&a, &b| {
        (-value[a])
            .partial_cmp(&-value[b])
            .expect("no NaN")
            .then(a.cmp(&b))
    });
    let mut found = Vec::with_capacity(order.len());
    let mut taken: HashSet<usize> = HashSet::new();
    let mut eligible: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    let (mut added, mut top) = (0, 0);
    while found.len() < order.len() {
        while taken.contains(&order[top]) {
            top += 1;
        }
        let most = value[order[top]];
        while added < order.len() && tied(value[order[added]], most, zero) {
            eligible.push(Reverse(order[added]));
            added += 1;
        }
        let Reverse(k) = eligible.pop().expect("the largest left is eligible");
        taken.insert(k);
        found.push(k);
    }
    found
}

/// The largest of `values`, as Python's `max` keeps the first of them that
/// none after it exceeds; `default` of none.
fn most(values: impl IntoIterator<Item = f64>, default: f64) -> f64 {
    let mut values = values.into_iter();
    let Some(mut most) = values.next() else {
        return default;
    };
    for value in values {
        if value > most {
            most = value;
        }
    }
    most
}

/// Holds each net of `report` to `limit`, and `narrow_poly`'s to `drop_mv`
/// too, as the action held them (`_rated`): each run's ratio, whether its
/// drop is critical and whether it is over, the worst first; its marks in
/// `events`. A float division by zero of a run of no width, after the
/// marks before it.
pub fn rated(
    report: &mut Report,
    narrow: bool,
    limit: f64,
    drop_mv: f64,
    events: &mut Vec<Event>,
) -> Result<(), Raised> {
    for n in 0..report.nets.len() {
        let net = &mut report.nets[n];
        net.limit = limit;
        events.push(Event::Limit { net: n, limit });
        for (r, run) in net.runs.iter_mut().enumerate() {
            let (ma_per_um, drop) = judged_of(run);
            if narrow {
                if run.narrowest_um == 0.0 {
                    return Err(Raised::ZeroDivision);
                }
                run.ratio = limit / run.narrowest_um;
                run.critical = drop >= drop_mv * (1.0 - EXACT);
                run.over = run.critical && run.ratio > 1.0 + EXACT;
            } else {
                let tolerance =
                    signoff_holding::tolerance(&STATIC_RELTOL, &[ma_per_um], || Ok(0.0))
                        .expect("floats");
                let held = signoff_holding::held(&ma_per_um, limit, &(ma_per_um - tolerance))
                    .expect("floats");
                run.ratio = held.ratio;
                run.over = held.over;
            }
            events.push(Event::Run {
                net: n,
                run: r,
                ratio: run.ratio,
                critical: narrow.then_some(run.critical),
                over: run.over,
            });
        }
        let places: Vec<usize> = (0..net.runs.len()).collect();
        let order: Vec<usize> = if narrow {
            let mut sorted = places;
            let runs = &net.runs;
            voltages_reading::python_sort::sort(&mut sorted, |&a, &b| {
                let (a, b) = (&runs[a], &runs[b]);
                if a.critical != b.critical {
                    // `not critical`, False before True.
                    return a.critical && !b.critical;
                }
                -a.ratio != -b.ratio && -a.ratio < -b.ratio
            });
            sorted
        } else if net.runs.iter().any(|r| r.ratio.is_nan()) {
            let mut sorted = places;
            let runs = &net.runs;
            voltages_reading::python_sort::sort(&mut sorted, |&a, &b| {
                -runs[a].ratio < -runs[b].ratio
            });
            sorted
        } else {
            let ratios: Vec<f64> = net.runs.iter().map(|r| r.ratio).collect();
            let largest = most(
                ratios.iter().filter(|r| r.is_finite()).map(|r| r.abs()),
                0.0,
            );
            let zero = NOISE * largest;
            [true, false]
                .iter()
                .flat_map(|&over| {
                    let ks: Vec<usize> = (0..net.runs.len())
                        .filter(|&k| net.runs[k].over == over)
                        .collect();
                    ordered(&ks, &ratios, zero)
                })
                .collect()
        };
        net.runs = order.iter().map(|&k| net.runs[k].clone()).collect();
        net.ratio = most(
            net.runs
                .iter()
                .filter(|r| r.critical || !narrow)
                .map(|r| r.ratio),
            0.0,
        );
        net.over = net.runs.iter().any(|r| r.over);
        events.push(Event::Ordered {
            net: n,
            order,
            ratio: net.ratio,
            over: net.over,
        });
    }
    Ok(())
}

/// The problem of a target that gives an estimate's own figure.
fn own_figure(estimate: &str, figure: f64, unit: &str, pdk: &str) -> Bytes {
    format!(
        "the target gives {estimate}'s own figure, {} {unit}, on {pdk}: a block overrides an \
         estimate with a figure of its own, or takes it",
        format_g(figure)
    )
    .into_bytes()
}

/// `report`, of `check`, as the target takes Ledare's estimates of its
/// figures, `taken`, and what is wrong with what it takes (`as_taken`), its
/// marks in `events`: where it declines one, its nets are dropped; where it
/// gives its own figure, each net is held to it (`rated`); a decline or an
/// override refused where the check held nothing to the estimate, where it
/// gives the estimate's own figure, or where the report has no such
/// estimate.
pub fn as_taken(
    report: &mut Report,
    taken: &Taken,
    check: &[u8],
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Raised> {
    // Each estimate's last count, as a dict of them keeps it.
    let mut held: Dict<bool> = Dict::new();
    for found in &report.estimated {
        held.set(found.estimate.as_bytes(), found.held != 0);
    }
    let mut problems = listing::stale(
        taken,
        &held,
        named(check)?.as_bytes(),
        report.pdk.as_bytes(),
    );
    let once = |problems: Vec<Bytes>| {
        let mut seen = HashSet::new();
        problems
            .into_iter()
            .filter(|problem| seen.insert(problem.clone()))
            .collect::<Vec<_>>()
    };
    if report
        .estimated
        .iter()
        .any(|e| taken.declined.contains(e.estimate.as_bytes()))
    {
        report.nets.clear();
        events.push(Event::Dropped);
        return Ok(once(problems));
    }
    let narrow = check == NARROW.as_bytes();
    let mut limit = report.nets.first().map_or(0.0, |net| net.limit);
    let mut drop_mv = report.drop_limit_mv;
    let mut given = false;
    // A falsy least width as 1, as `least_um or 1` reads it.
    let least = if report.least_um == 0.0 {
        1.0
    } else {
        report.least_um
    };
    for found in &report.estimated {
        let Some(&figure) = taken
            .figures
            .get(found.estimate.as_bytes())
            .and_then(|f| f.get(b""))
        else {
            continue;
        };
        given = true;
        let (mine, unit) = if found.field == DROP_FIELD {
            let mine = drop_mv;
            drop_mv = figure;
            (mine, "mV")
        } else if narrow {
            let mine = limit / least;
            limit = figure * report.least_um;
            (mine, "times the least")
        } else {
            let mine = limit;
            limit = figure;
            (mine, "mA per um")
        };
        if close(figure, mine) {
            problems.push(own_figure(&found.estimate, figure, unit, &report.pdk));
        }
    }
    if given {
        report.drop_limit_mv = drop_mv;
        events.push(Event::DropLimit(drop_mv));
        rated(report, narrow, limit, drop_mv, events)?;
    }
    Ok(once(problems))
}

/// A run of poly's worst cross-section, and where, and its worst drop, for
/// people (`describe_run`).
pub fn describe_run(run: &Run) -> String {
    let instance = if run.instance.is_empty() {
        String::new()
    } else {
        format!(", in {} ({})", run.instance, run.instance_net)
    };
    let g = |value: f64| format_general(value, 4);
    let mut text = format!(
        "{} uA/um ({} uA across {} um, {} um at its narrowest) at ({}, {}) um{instance}; {} at \
         {}, {} resistances, {}",
        g(run.ma_per_um * 1e3),
        g(run.ma * 1e3),
        g(run.width_um),
        g(run.narrowest_um),
        g(run.x_um),
        g(run.y_um),
        run.state,
        run.condition,
        run.resistances,
        run.exit
    );
    if !run.drop_state.is_empty() {
        text.push_str(&format!(
            "; a drop of {} uV between its ends, {} at {}, {} resistances",
            g(run.drop_mv * 1e3),
            run.drop_state,
            run.drop_condition,
            run.drop_resistances
        ));
    }
    text
}

/// A net's worst run against its figure, for people (`describe`): the
/// IndexError of a net of no runs, as reading its worst raised it.
pub fn describe(net: &Net, check: &[u8]) -> Result<String, Raised> {
    let worst = net.runs.first().ok_or(Raised::Index)?;
    let against = if check == NARROW.as_bytes() {
        if !worst.critical {
            "no run whose drop is critical".to_string()
        } else {
            format!(
                "{}: {} um, {} {} um",
                format_general(net.ratio, 3),
                format_general(worst.narrowest_um, 4),
                if net.over {
                    "narrower than"
                } else {
                    "at least"
                },
                format_general(net.limit, 4)
            )
        }
    } else {
        format!(
            "{} of {} uA/um",
            format_general(net.ratio, 3),
            format_general(net.limit * 1e3, 4)
        )
    };
    Ok(format!("{}, {against}: {}", net.item, describe_run(worst)))
}

/// The target's entries of `known_violations` for a check, by item, each
/// the code points of its name, its why, and its pin.
pub type Known = [(Bytes, pool_reading::Listed)];

/// What fails `report`, of `check`, by what `known` lists, by item
/// (`known_problems`): a net over its figure that it doesn't list, or more
/// over it than the entry accepts; and an entry of a net within its figure,
/// or that the report doesn't have. It marks each listed net with its
/// entry, the marks in `events`. Refused as the Python raised, after the
/// marks before it: the KeyError of a check of no name, where a missing
/// net's words name it; the IndexError of a net of no runs, where its words
/// describe its worst.
pub fn known_problems(
    report: &mut Report,
    known: &Known,
    check: &[u8],
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Raised> {
    known_problems_given(report, known, &HashSet::new(), check, events)
}

/// `known_problems`, of entries some of whose pins, by their items, a
/// Python caller gave of another type than a float (`untyped`): each
/// judged in its turn, as the Python's judged it, so that what it raised
/// before is raised first, the marks before kept; and such an entry's net
/// marked with its why, then refused (`Raised::Pin`), where the Python
/// set its pin.
pub fn known_problems_given(
    report: &mut Report,
    known: &Known,
    untyped: &HashSet<Bytes>,
    check: &[u8],
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Raised> {
    let mut problems = Vec::new();
    // The last net of each item, as a dict of them keeps it.
    let mut found: HashMap<Bytes, usize> = HashMap::new();
    for (n, net) in report.nets.iter().enumerate() {
        found.insert(net.item.as_bytes().to_vec(), n);
    }
    for (listed, entry) in pool_reading::sorted(known) {
        let Some(&n) = found.get(listed) else {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                b", whose poly the ",
                named(check)?.as_bytes(),
                b" check doesn't measure a DC current in, in ",
                report.cell.as_bytes(),
                b" on ",
                report.pdk.as_bytes(),
            ]));
            continue;
        };
        // A pin of none, or 0 of either sign, as 0.0, as `at_most or 0.0`
        // reads it.
        let at_most = match entry.at_most {
            Some(pin) if pin != 0.0 => pin,
            _ => 0.0,
        };
        let pinned = !untyped.contains(listed);
        let event = Event::Known {
            net: n,
            why: entry.why.clone(),
            at_most: pinned.then_some(at_most),
        };
        let why = encodable(&entry.why, event, events)?;
        let net = &mut report.nets[n];
        net.known = why;
        if !pinned {
            return Err(Raised::Pin(listed.clone()));
        }
        net.at_most = at_most;
        let net = &report.nets[n];
        if !net.over {
            problems.push(cat(&[
                b"known_violations lists ",
                listed,
                b", which is ",
                format_general(net.ratio, 3).as_bytes(),
                b" of its figure: remove it from the list",
            ]));
        } else if entry.at_most.is_none_or(|pin| net.ratio > pin) {
            problems.push(cat(&[
                listed,
                b" is ",
                format_general(net.ratio, 3).as_bytes(),
                b" of its figure, more than the ",
                format_g(at_most).as_bytes(),
                b" that known_violations accepts: ",
                describe(net, check)?.as_bytes(),
            ]));
        }
    }
    let listed: HashSet<&[u8]> = known.iter().map(|(name, _)| name.as_slice()).collect();
    for net in &report.nets {
        if net.over && !listed.contains(net.item.as_bytes()) {
            problems.push(cat(&[
                net.item.as_bytes(),
                b"'s poly is over its figure, which known_violations doesn't list on ",
                report.pdk.as_bytes(),
                b": ",
                describe(net, check)?.as_bytes(),
            ]));
        }
    }
    Ok(problems)
}

/// What `report` declares and refuses, as the opt-out's verdict reads it.
fn declared(report: &Report) -> Declared {
    Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    }
}

/// What fails `report`, which `target`'s action of `check` wrote, from the
/// report alone (`judge`), each problem's words, its marks in `events`: its
/// target's opt-out, `no_check`, through `pool_reading::opt_out_verdict`,
/// no concern of its own where the cell has no poly; what kept the check
/// from measuring (`error`); what the target takes of Ledare's estimate of
/// the figure (`as_taken`), where nothing rests on it without poly; and
/// each shortfall against what `known` lists (`known_problems`).
pub fn judge(
    report: &mut Report,
    target: &[u8],
    no_check: &[u8],
    known: &Known,
    check: &[u8],
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Raised> {
    judge_given(
        report,
        target,
        no_check,
        known,
        &HashSet::new(),
        check,
        taken,
        events,
    )
}

/// `judge`, of entries some of whose pins a Python caller gave of another
/// type than a float (`untyped`, `known_problems_given`).
#[allow(clippy::too_many_arguments)]
pub fn judge_given(
    report: &mut Report,
    target: &[u8],
    no_check: &[u8],
    known: &Known,
    untyped: &HashSet<Bytes>,
    check: &[u8],
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Raised> {
    let listed: Vec<&[u8]> = pool_reading::sorted(known)
        .iter()
        .map(|(name, _)| name.as_slice())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.poly_shapes != 0 { "" } else { SUBJECT },
        unanswered: report.unanswered,
    };
    let (verdict, unchecked) =
        pool_reading::opt_out_verdict(&declared(report), check, READS.as_bytes(), given, &listed);
    if let Some(why) = unchecked {
        report.unchecked = encodable(&why, Event::Unchecked(why.clone()), events)?;
    }
    if let Some(mut verdict) = verdict {
        // Without poly, nothing rests on an estimate either.
        if report.poly_shapes == 0 {
            verdict.extend(as_taken(report, taken, check, events)?);
        }
        return Ok(verdict);
    }
    if !report.error.is_empty() {
        return Ok(vec![report.error.clone().into_bytes()]);
    }
    let mut problems = as_taken(report, taken, check, events)?;
    problems.extend(known_problems_given(report, known, untyped, check, events)?);
    Ok(problems)
}

/// `text` with its first character upper-cased and the rest lowered, as
/// `str.capitalize` gives the checks' names, which are ASCII.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()
    })
}

/// What `report`, of `check`, says, for people (`summary`): the KeyError
/// of a check of no name, or the IndexError of a net of no runs, as the
/// Python raised them.
pub fn summary(report: &Report, check: &[u8]) -> Result<String, Raised> {
    let head = format!(
        "{} of {} on {}",
        capitalized(named(check)?),
        report.cell,
        report.pdk
    );
    if !report.unchecked.is_empty() {
        return Ok(format!("{head}: unchecked: {}", report.unchecked));
    }
    if !report.error.is_empty() {
        return Ok(format!("{head}: not measured: {}", report.error));
    }
    let guideline = if report.guideline {
        ", a guideline"
    } else {
        ""
    };
    let mut lines = vec![format!("{head}, held to {}{guideline}", report.source)];
    if report.poly_shapes == 0 {
        lines.push("  No poly".to_string());
        return Ok(lines.join("\n"));
    }
    if check == NARROW.as_bytes() {
        lines.push(format!(
            "  A run's drop is critical at {} mV or more",
            format_g(report.drop_limit_mv)
        ));
    }
    lines.push(format!(
        "  Poly at {} ohms a square, {} high and {} low",
        format_g(report.poly_typical_ohms),
        format_g(report.poly_high_ohms),
        format_g(report.poly_low_ohms)
    ));
    lines.extend(report.estimated.iter().map(|e| {
        format!(
            "  against {} ({}: {}), as {}",
            e.firmness, e.basis, e.source, e.missing
        )
    }));
    // Their names joined, none where they join to nothing, as `or` reads it.
    let joined = report.states.join(", ");
    let states = if joined.is_empty() {
        "none, as its spec declares none".to_string()
    } else {
        joined
    };
    let conditions = if report.states.is_empty() {
        String::new()
    } else {
        format!(", at {}", report.conditions)
    };
    let worst = if report.nets.is_empty() {
        ""
    } else {
        ", each net's worst run of poly:"
    };
    lines.push(format!("  At the DC states, {states}{conditions}{worst}"));
    if !report.states.is_empty() && report.nets.is_empty() {
        lines.push("    No run of poly carries a DC current".to_string());
    }
    for net in &report.nets {
        lines.push(format!("    {}", describe(net, check)?));
    }
    let over: Vec<&Net> = report.nets.iter().filter(|net| net.over).collect();
    lines.push(format!(
        "  {} net{} over the figure",
        over.len(),
        if over.len() == 1 { "" } else { "s" }
    ));
    for net in over {
        let accepted = if net.known.is_empty() {
            String::new()
        } else {
            format!("; known, at most {}: {}", format_g(net.at_most), net.known)
        };
        lines.push(format!("    {}{accepted}:", net.item));
        lines.extend(
            net.runs
                .iter()
                .filter(|r| r.over)
                .map(|r| format!("      {}: {}", format_general(r.ratio, 3), describe_run(r))),
        );
    }
    if !report.activities.is_empty() {
        lines.push(format!(
            "  The activities {}: unchecked: {}",
            report.activities.join(", "),
            report.activities_unchecked
        ));
    }
    Ok(lines.join("\n"))
}
