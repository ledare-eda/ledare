//! The electromigration line, as table.py writes it
//! (`electromigration_line`): each net's wires and cuts against the limits
//! of the PDK's source at the use's junction, at the DC states and over the
//! activities' periods that the spec declares, and, where the source gives
//! none, Ledare's estimates, which the report names, as the block takes
//! them: a column above the PDK's hottest, "the 125 °C limits", and an
//! unlimited layer's figures, "`contact`", each rated against where the
//! line is OK or an item that it holds falls short; a declined one leaves
//! its layer unchecked, the line Unchecked.
//!
//! Its verdict is the electromigration test's, the crate
//! `electromigration_reading`'s, which marks the report as the test sees
//! it, as report.py's replay of its marks does (`as_taken`, `judge`). Each
//! item is a layer's worst wire or cut, or one over its limit, at its place
//! in the top cell (`items`).

use std::collections::HashMap;

use buffa::Message;
use electromigration_reading::{
    CHECK, DIVISION_BY_ZERO, Refusal, as_taken, columns, describe, item, judge, judged_of, wires_of,
};
use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport, LayerCurrent, WireCurrent,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Entry, Taken};
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    CheckedBy, Family, Figure, HeldEstimate, Item, LeftOut, Line, Place, Rating, Resting, Sentence,
    estimate_note, held_estimate, left_out::Whose, resting, sentence::Of as Says,
};

use crate::accepts::{KNOWN_VIOLATION, listing, opted_out};
use crate::arguments::Block;
use crate::estimates::{estimate, given, held, meeting, rests_on, taken};
use crate::inputs::Listed;
use crate::words::{
    UNLISTED, and, capitalize, code, fails, hooks, line, note, qualified, refusals, sentence,
    single, strip, title,
};
use crate::worst::{Of, at_worst, worst};

#[cfg(test)]
#[path = "electromigration_tests.rs"]
pub(crate) mod tests;

/// The reader of the estimates that the electromigration check holds, by
/// its `--estimate-reader` (`electromigration_estimates_listing`).
pub const READER: &str = "electromigration";

/// What a layer's worst item says where no source limits its layer, and
/// the block declines no estimate of it.
pub const NO_SOURCE: &str = "no source limits it";

/// An item's role: its layer's worst wire or cut, and each other one over
/// its limit (`Item.role`).
pub const WORST: &str = "worst";
pub const OVER: &str = "over";

/// The units of an item's figures, of a wire's and of a cut's, as the
/// report states them (`WireCurrent.value_ma`: "mA per um of drawn width
/// ..., or per cut"), not as its words write them.
const PER_UM: &str = "mA per um";
const A_CUT: &str = "mA per cut";

/// What the line says where no wire or cut that a source limits carries
/// current.
const NONE_LIMITED: &str = "No current in a wire or a cut that a source limits";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Why the verdict stopped, in Python's words: the ZeroDivisionError of a
/// figure of 0 that holds a wire. A mark of a str that isn't one, which
/// report.py's message refuses, can't come of the table's inputs, which
/// are protobuf's and its arguments' UTF-8; it is refused all the same.
fn refused(refusal: Refusal) -> String {
    match refusal {
        Refusal::DivisionByZero => DIVISION_BY_ZERO.to_string(),
        Refusal::Unencodable => "a mark of a str that isn't valid UTF-8".to_string(),
    }
}

/// The words of what the check left out, `what`, its layers, each as code,
/// and why: "`li` unchecked: no source limits it" (table.py's "<what>
/// unchecked: <why>").
pub fn unchecked_words(what: &[String], why: &str) -> String {
    let coded: Vec<String> = what.iter().map(|layer| code(layer)).collect();
    format!("{} unchecked: {why}", and(&coded))
}

/// The sentence of what the check left out, `what`, with why, and whose
/// reason it is.
fn unchecked(what: Vec<String>, why: String, whose: Whose) -> Sentence {
    let words = unchecked_words(&what, &why);
    sentence(
        words,
        LeftOut {
            what,
            why,
            whose: whose.into(),
            ..LeftOut::default()
        },
    )
}

/// A wire's or a cut's item: as the block lists its net and layer, "vdd:
/// m3"; which of its layer's wires it is, `role`; which figure of its
/// current it is, as the report names it (`quantity`); the figures that its
/// verdicts read (`judged_of`), its unit a cut's where it is cuts; whether
/// its test holds it over its limit, `over`; where and when it was worst;
/// what the block lists of it and the estimate that holds its layer; why
/// no figure holds it, of a layer's worst; and its place, its net and
/// layer, its point, the instance that holds it and that instance's child.
fn wire_item(
    net: &str,
    layer: &LayerCurrent,
    wire: &WireCurrent,
    role: &str,
    over: bool,
    entries: &Dict<Entry>,
) -> Item {
    let name = text(&item(net.as_bytes(), layer.layer.as_bytes()));
    let entry = entries.get(name.as_bytes());
    let (value, limit, ratio) = judged_of(wire);
    let unchecked = if role != WORST {
        ""
    } else if !layer.declined.is_empty() {
        layer.declined.as_str()
    } else if wire.limit_ma == 0.0 {
        NO_SOURCE
    } else {
        ""
    };
    Item {
        item: name,
        quantity: wire.figure.clone(),
        role: role.to_string(),
        held: figure_holds(limit),
        value,
        limit,
        ratio,
        unit: if wire.cuts != 0 { A_CUT } else { PER_UM }.to_string(),
        over,
        state: wire.state.clone(),
        condition: wire.condition.clone(),
        accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
        accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
        at_most: entry.and_then(|e| e.at_most),
        estimate: layer.estimate.clone(),
        unchecked: unchecked.to_string(),
        places: vec![Place {
            nets: vec![net.to_string()],
            layer: layer.layer.clone(),
            cell: wire.instance.clone(),
            x_um: Some(wire.x_um),
            y_um: Some(wire.y_um),
            child: wire.child.clone(),
            ..Place::default()
        }],
        detail: describe(wire, &layer.layer),
        ..Item::default()
    }
}

/// Whether a limit holds a wire's current: one that a source gives, as
/// table.py's items say it; of the composer and of the gate.
fn figure_holds(limit: f64) -> bool {
    limit != 0.0
}

/// Every item of `report`, as its test marked it, in its order, one item a
/// wire or a cut: each net's layers, each its worst, over its limit where
/// any of its wires is, as the check judges a layer, then each of its wires
/// over its limit but the worst's own record among them (`worst_own`),
/// whose child the worst's item takes, as the report gives a child of a
/// wire over its limit alone.
pub fn items(report: &ElectromigrationReport, entries: &Dict<Entry>) -> Vec<Item> {
    let mut found = Vec::new();
    for net in &report.nets {
        for layer in &net.layers {
            let over = !layer.over.is_empty();
            let own = worst_own(layer);
            let mut worst = wire_item(&net.net, layer, &layer.worst, WORST, over, entries);
            if let Some(k) = own {
                worst.places[0].child = layer.over[k].child.clone();
            }
            found.push(worst);
            for (k, wire) in layer.over.iter().enumerate() {
                if Some(k) != own {
                    found.push(wire_item(&net.net, layer, wire, OVER, true, entries));
                }
            }
        }
    }
    found
}

/// Which of a layer's wires over its limit (`LayerCurrent.over`) is the
/// worst's own record: the first that is the worst's, field for field, but
/// what the report gives of a wire over its limit alone, its child
/// (`child`, `inner`). None where none is: a wire at the worst's place of
/// another width or figure is a wire of its own, and a worst named among
/// places tied with it, which the report names apart from its wire's,
/// keeps that wire's item beside it.
fn worst_own(layer: &LayerCurrent) -> Option<usize> {
    // By their bytes, so that a NaN figure is its own copy's equal.
    let bare = |wire: &WireCurrent| {
        WireCurrent {
            child: String::new(),
            inner: String::new(),
            ..wire.clone()
        }
        .encode_to_vec()
    };
    let worst = bare(&layer.worst);
    layer.over.iter().position(|wire| bare(wire) == worst)
}

/// The electromigration line of `report` (`electromigration_line`), the
/// limits of `source`, a guideline where `guideline`, by what `listed`
/// lists and what `block` takes of the estimates. Refused where table.py
/// raises, in Python's words and its order: a figure of 0 that holds a
/// wire as the block takes the estimates, an entry that isn't a net and a
/// layer with its bound, an override without a figure, a ratio or an
/// item's natural order, and a bound that the block lists.
pub fn electromigration_line(
    report: &ElectromigrationReport,
    source: &str,
    guideline: bool,
    listed: &Listed,
    block: &Block,
) -> Result<Line, String> {
    let name = title(CHECK)?;
    let taken = taken(listed, block, READER, &report.pdk, "");
    // Ledare's figure of each estimate of a layer's, before the block's own
    // takes its place.
    let mut ledares: HashMap<String, f64> = HashMap::new();
    for net in &report.nets {
        for layer in net.layers.iter().filter(|l| !l.estimate.is_empty()) {
            ledares.insert(layer.estimate.clone(), layer.worst.limit_ma);
        }
    }
    let mut marked = report.clone();
    let mut events = Vec::new();
    let mut found = as_taken(&mut marked, &taken, &mut events).map_err(refused)?;
    let entries = listed.entries(CHECK);
    let given_entries: Vec<(Vec<u8>, Vec<u8>, Option<f64>)> = entries
        .items
        .iter()
        .map(|(item, entry)| (item.clone(), entry.why.clone().into_bytes(), entry.at_most))
        .collect();
    let wires = wires_of(&given_entries).map_err(|words| text(&words))?;
    found.extend(
        judge(
            &mut marked,
            block.label.as_bytes(),
            listed.why_unchecked(CHECK).as_bytes(),
            &wires,
            &[],
            &mut events,
        )
        .map_err(refused)?,
    );
    let problems: Vec<String> = found.iter().map(|p| text(p)).collect();
    let report = &marked;
    let whole = columns(report);
    // The first of each estimate that held anything, as `setdefault` keeps
    // it.
    let mut held_by: Vec<(&str, &EstimatedFigure)> = Vec::new();
    for e in report.estimated.iter().filter(|e| e.held != 0) {
        if !held_by.iter().any(|(name, _)| *name == e.estimate) {
            held_by.push((&e.estimate, e));
        }
    }
    // What each estimate holds, in words: a column, its limits, or a
    // layer's figures, by the layer.
    let holds: HashMap<&str, String> = held_by
        .iter()
        .map(|&(estimate, e)| {
            let words = if whole.contains(estimate) {
                format!("the {} limits", e.figure)
            } else {
                let parts: Vec<String> = e.figure.split(": ").skip(1).take(1).map(code).collect();
                and(&parts)
            };
            (estimate, words)
        })
        .collect();
    let (source_words, source) = qualified(source, guideline);
    let mut checked_by = CheckedBy {
        sources: vec![source],
        ..CheckedBy::default()
    };
    let mut by = String::new();
    if !report.states.is_empty() || !report.activities.is_empty() {
        // The use's temperature is the conditions'; the limits' is said
        // where it is another, a column above it.
        let column = if report.limits_c != report.temperature_c {
            format!(", its limits at {} °C", format_g(report.limits_c))
        } else {
            String::new()
        };
        let read = hooks(&report.states, &report.activities, &mut checked_by);
        checked_by.conditions = report.conditions.clone();
        by = format!("{source_words}{column}: {read}, at {}", report.conditions);
    }
    let layers: Vec<(&str, &LayerCurrent)> = report
        .nets
        .iter()
        .flat_map(|net| {
            net.layers
                .iter()
                .map(move |layer| (net.net.as_str(), layer))
        })
        .collect();
    // The estimates of which an item is over its limit, as the block takes
    // them.
    let mut short: Vec<&str> = Vec::new();
    for (_, layer) in &layers {
        if !layer.estimate.is_empty()
            && !layer.over.is_empty()
            && !short.contains(&&*layer.estimate)
        {
            short.push(&layer.estimate);
        }
    }
    let units: HashMap<&str, &str> = block
        .read_by(READER)
        .into_iter()
        .map(|e| (e.name.as_str(), e.unit.as_str()))
        .collect();
    let mut held_estimates: Vec<(&str, &EstimatedFigure)> = Vec::new();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    for &(estimate_name, e) in &held_by {
        let holds_words = holds[estimate_name].as_str();
        // Ledare's figure, which the block's own takes the place of: the
        // column's derating, or the layer's limit before the block's.
        let ledares_figure = if whole.contains(estimate_name) {
            Some(report.estimated_derating)
        } else {
            ledares.get(estimate_name).copied()
        };
        let mut kept = held(e, holds_words, &taken);
        kept.ledares = ledares_figure
            .map(|value| {
                vec![Figure {
                    value,
                    ..Figure::default()
                }]
            })
            .unwrap_or_default();
        kept.unit = units.get(estimate_name).copied().unwrap_or("").to_string();
        kept.short = short.contains(&estimate_name);
        checked_by.estimates.push(kept);
        if taken.declined.contains(estimate_name.as_bytes()) {
            continue;
        }
        let mut what = format!("{holds_words} by {}", estimate(e));
        if taken.overridden.contains(estimate_name.as_bytes()) {
            what = format!(
                "{holds_words} by the block's own figure, in place of {}",
                estimate(e)
            );
            let unit = units
                .get(estimate_name)
                .ok_or_else(|| python_format::repr(estimate_name))?;
            let own = ledares_figure.unwrap_or(0.0);
            given_sentences.push(given(e, &taken, &[("", own)], unit)?);
        }
        held_estimates.push((holds_words, e));
        by.push_str(&format!("; {what}"));
    }
    let made = |line: Line, resting: (String, Vec<Resting>)| Line {
        family: Family::ELECTROMIGRATION.into(),
        key: CHECK.to_string(),
        resting: resting.0,
        rests_on: resting.1,
        checked_by: checked_by.clone().into(),
        items: items(report, &entries),
        ..line
    };
    if !problems.is_empty() {
        let rests = rests_on(&held_estimates, &taken, Rating::NOT_OK, &short);
        return Ok(made(
            single(&name, &by, fails(&problems), Rating::NOT_OK),
            rests,
        ));
    }
    if !report.unchecked.is_empty() {
        let line = opted_out(&name, CHECK, listed, &report.unchecked);
        return Ok(Line {
            family: Family::ELECTROMIGRATION.into(),
            items: items(report, &entries),
            ..line
        });
    }
    // Each layer's worst as the check judged it (`judged_of`).
    let held_items: Vec<(String, f64, bool)> = layers
        .iter()
        .filter(|(_, layer)| judged_of(&layer.worst).1 != 0.0)
        .map(|(net, layer)| {
            (
                text(&item(net.as_bytes(), layer.layer.as_bytes())),
                judged_of(&layer.worst).2,
                !layer.over.is_empty(),
            )
        })
        .collect();
    let mut parts: Vec<Sentence> = vec![match worst(&held_items)? {
        Some(at) => at_worst(&at, &Of::words("its limit")),
        None => note(NONE_LIMITED),
    }];
    parts.extend(listing(CHECK, listed, &HashMap::new(), false)?);
    parts.extend(given_sentences);
    let mut unlimited: Vec<String> = layers
        .iter()
        .filter(|(_, layer)| layer.worst.limit_ma == 0.0 && layer.declined.is_empty())
        .map(|(_, layer)| layer.layer.clone())
        .collect();
    unlimited.sort();
    unlimited.dedup();
    if !unlimited.is_empty() {
        let them = if unlimited.len() == 1 { "it" } else { "them" };
        let why = format!("no source limits {them}");
        parts.push(unchecked(unlimited.clone(), why, Whose::REPORT));
    }
    let mut declined: Vec<(String, Vec<String>)> = Vec::new();
    for (_, layer) in &layers {
        if layer.declined.is_empty() {
            continue;
        }
        match declined.iter_mut().find(|(why, _)| *why == layer.declined) {
            Some((_, them)) => {
                if !them.contains(&layer.layer) {
                    them.push(layer.layer.clone());
                }
            }
            None => declined.push((layer.declined.clone(), vec![layer.layer.clone()])),
        }
    }
    for (why, them) in &declined {
        parts.push(unchecked(them.clone(), why.clone(), Whose::BLOCK));
    }
    parts.extend(refusals(&report.no_operating_point, &report.no_activity));
    // Rated on what a limit holds: unlisted where no wire or cut that a
    // source limits carries current, but others do, as the PDK's sources
    // limit none of them; Unchecked where the block declines an estimate
    // that held some of it, as it leaves that part out.
    let over = held_items.iter().any(|(_, _, over)| *over);
    let rating = if over {
        Rating::NOT_OK
    } else if !declined.is_empty() {
        Rating::UNCHECKED
    } else if !held_items.is_empty() || unlimited.is_empty() {
        Rating::OK
    } else {
        UNLISTED
    };
    if rating == Rating::NOT_OK {
        for &(holds_words, e) in &held_estimates {
            if !short.contains(&&*e.estimate) {
                parts.push(meeting(e, holds_words, "wire and cut"));
            }
        }
    }
    let rests = rests_on(&held_estimates, &taken, rating, &short);
    Ok(made(line(&name, &by, parts, rating), rests))
}

/// Whether two bounds are alike: by their bits (a copy of signoff.rs's
/// `same_bound`, which MR 14 is to share), both copies of the one
/// float that the listing's reading gives its entry, so that a NaN is alike
/// with itself and a 0 apart from a -0; none alike with none.
pub(crate) fn same_bound(a: Option<f64>, b: Option<f64>) -> bool {
    a.map(f64::to_bits) == b.map(f64::to_bits)
}

/// The estimate that a line's check held, `held`, as the words that name
/// it read it, and what the block takes of it (a copy of signoff.rs's
/// `figure_of`, which MR 14 is to share).
pub(crate) fn figure_of(held: &HeldEstimate) -> (EstimatedFigure, Taken) {
    let found = EstimatedFigure {
        estimate: held.estimate.clone(),
        firmness: held.firmness.clone(),
        basis: held.basis.clone(),
        source: held.source.clone(),
        missing: held.missing.clone(),
        ..EstimatedFigure::default()
    };
    let mut taken = Taken::default();
    let name = held.estimate.as_bytes();
    match held.taken.as_known() {
        Some(held_estimate::Taken::DECLINED) => {
            taken.declined.set(name, held.why.clone().into_bytes());
        }
        Some(held_estimate::Taken::OVERRIDDEN) => {
            taken.overridden.set(name, held.why.clone().into_bytes());
            let mut figures = Dict::new();
            for figure in &held.blocks {
                figures.set(figure.name.as_bytes(), figure.value);
            }
            taken.figures.set(name, figures);
        }
        _ => {}
    }
    (found, taken)
}

/// What checked a line before the purposes that the hazard loop adds after
/// it where its answer makes it a guideline (`lines::as_guideline`): its
/// "What checked it" without "; for <purposes>", or "" where that is all
/// of it, "For <purposes>"; None where its words don't end so.
pub(crate) fn unpurposed(line: &Line) -> Option<String> {
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    if by.purposes.is_empty() {
        return Some(line.by.clone());
    }
    let words: Vec<String> = by
        .purposes
        .iter()
        .map(|purpose| {
            if purpose.package_reading {
                format!("{} (the DRC package's reading)", purpose.words)
            } else {
                purpose.words.clone()
            }
        })
        .collect();
    let purpose = and(&words);
    let suffix = if purpose.starts_with("purpose not stated") {
        purpose
    } else {
        format!("for {purpose}")
    };
    if capitalize(&suffix).is_ok_and(|alone| alone == line.by) {
        return Some(String::new());
    }
    line.by
        .strip_suffix(&format!("; {suffix}"))
        .map(str::to_string)
}

/// What is inconsistent in what a line's rating rests on and in its notes
/// of the estimates, of a line of the electromigration check's pool, beside
/// what every line holds: each clause names an estimate that the line
/// held, not declined, in its words and kind, of a Not OK line only one
/// that an item falls short of, the clauses in the estimates' order, as a
/// report may name one estimate twice; and each note of an estimate, given
/// or met,
/// its words, the block's figure given against Ledare's in its unit,
/// `items` the words of what it holds.
pub(crate) fn estimate_problems(line: &Line, items: &str, say: &mut dyn FnMut(&str)) {
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    let not_ok = matches!(
        line.rating.as_known(),
        Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
    );
    // Whether `clause` is `held`'s.
    let said = |clause: &Resting, held: &HeldEstimate| {
        let overridden = held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN);
        let (against, kind) = if overridden {
            (
                "against the block's own figure, in place of Ledare's estimate".to_string(),
                resting::Kind::AGAINST_OWN_FIGURE,
            )
        } else {
            (
                format!("against {}", held.firmness),
                resting::Kind::AGAINST_ESTIMATE,
            )
        };
        held.taken.as_known() != Some(held_estimate::Taken::DECLINED)
            && clause.holds == held.holds
            && clause.words == strip(&format!("{} {against}", clause.holds))
            && clause.kind.as_known() == Some(kind)
            && !(not_ok && !held.short)
    };
    // Each clause the next estimate's of its name that it is, in their
    // order.
    let mut next = 0;
    for clause in &line.rests_on {
        match by.estimates[next..]
            .iter()
            .position(|h| h.estimate == clause.estimate && said(clause, h))
        {
            Some(at) => next += at + 1,
            None if by.estimates.iter().any(|h| h.estimate == clause.estimate) => {
                say("a clause isn't its estimate's");
            }
            None => say("a clause names no estimate that it held"),
        }
    }
    for sentence in &line.sentences {
        let Some(Says::Estimate(note)) = &sentence.of else {
            continue;
        };
        let named: Vec<&HeldEstimate> = by
            .estimates
            .iter()
            .filter(|h| h.estimate == note.estimate)
            .collect();
        if named.is_empty() {
            say("a note names no estimate that it held");
            continue;
        }
        // One of the estimates of its name, as a report may name one twice.
        let alike = named.iter().any(|held| {
            let (figure, taken) = figure_of(held);
            let said = match note.kind.as_known() {
                Some(estimate_note::Kind::GIVEN) => {
                    let ledares = held.ledares.first().map_or(0.0, |f| f.value);
                    given(&figure, &taken, &[("", ledares)], &held.unit).map(|s| s.words)
                }
                Some(estimate_note::Kind::DECLINED) => {
                    crate::estimates::declined(&figure, &taken).map(|s| s.words)
                }
                Some(estimate_note::Kind::MET) if not_ok && !held.short => {
                    Ok(meeting(&figure, &held.holds, items).words)
                }
                _ => Err(String::new()),
            };
            said.is_ok_and(|said| said == sentence.words)
        });
        if !alike {
            say("a note isn't its estimate's");
        }
    }
}

/// What is inconsistent in the acceptances of a line of the electromigration
/// check's pool: each of the exceptions file's alone, each item that it
/// names an item of the line, every item of the name carrying its reason
/// and bound; and, where `every` is asked, no item carrying a reason or a
/// bound that no acceptance names.
pub(crate) fn acceptance_problems(line: &Line, every: bool, say: &mut dyn FnMut(&str)) {
    let mut named: Vec<&str> = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        if acceptance.statement != KNOWN_VIOLATION {
            say("an acceptance's statement is none that the family writes");
            continue;
        }
        for accepted in &acceptance.items {
            named.push(&accepted.item);
            let of: Vec<&Item> = line
                .items
                .iter()
                .filter(|i| i.item == accepted.item)
                .collect();
            if of.is_empty() {
                say("an acceptance names no item");
            }
            if !of.iter().all(|i| {
                i.accepted_by == KNOWN_VIOLATION
                    && i.accepted == acceptance.why
                    && same_bound(i.at_most, accepted.at_most)
            }) {
                say("an accepted item doesn't carry its acceptance's reason and bound");
            }
        }
    }
    if every
        && line.items.iter().any(|i| {
            (!i.accepted_by.is_empty() || !i.accepted.is_empty() || i.at_most.is_some())
                && !named.contains(&i.item.as_str())
        })
    {
        say("an item's reason is named by no acceptance");
    }
}

/// What is inconsistent in an electromigration line, beside what every line
/// holds (gate.rs, `consistent`), of what its words or its other structure
/// decide:
///
/// Nothing of another family's line.
///
/// - each item: a layer's worst, over where the block accepts it,
///   which on a line that doesn't fail is where its layer is over its
///   limit, or another wire over its limit (`role`), never the worst's own
///   record again (`worst_own`), after its layer's
///   worst, which is over too, and not at its place, one
///   item a wire; its name its place's net and layer, at a point, of
///   nothing else but the instance and its child; held where a limit holds
///   it, in a wire's or a cut's unit, no least; a wire over always, why no
///   figure holds it a worst's alone;
/// - its worst, derived again from its layers' worsts as the line derives
///   it, or that no source limits a wire or a cut that carries current;
///   none on a line that fails or that the block opts out of; and its
///   rating Not OK where a held worst is over and only there;
/// - each acceptance's items carrying its reason and bound, each item's
///   reason named by one;
/// - what it leaves unchecked: the layers that no source limits, in their
///   order, "it" of one, and those whose estimate the block declines, by
///   why, as its worsts say;
/// - what checked it: its source, its limits' column at most, the hooks
///   and the conditions that it read, then each estimate that it held but
///   those declined, by what it holds, the block's own figure where the
///   block gives one;
/// - each estimate's shortfall its items', each clause and note its
///   estimate's.
///
/// What only the report decides (a wire's figures, place, state,
/// condition, estimate and words, an estimate's unit and Ledare's figure)
/// its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if line.family.as_known() != Some(Family::ELECTROMIGRATION) {
        return found;
    }
    let mut say = |problem: &str| {
        if !found.iter().any(|p| p == problem) {
            found.push(problem.to_string());
        }
    };
    let worsts: Vec<&Item> = line.items.iter().filter(|i| i.role == WORST).collect();
    for (at, item) in line.items.iter().enumerate() {
        match item.role.as_str() {
            // Whether a worst is over is the check's verdict of its layer
            // (`LayerCurrent.over` holds a wire), which its own over alone
            // says where no other wire is over, and the line's rating
            // holds of every held worst; one that no limit holds is over
            // only where other wires are, as its own isn't among them.
            WORST => {}
            OVER => {
                // After its layer's worst, which is over too. A wire of
                // every field the worst's may follow it: `worst_own` drops
                // the worst's own record once, and a report may give it
                // again, which table.py renders.
                let after = line.items[..at].iter().rev().find(|i| i.role != OVER);
                if !item.over
                    || !item.unchecked.is_empty()
                    || after.is_none_or(|w| w.item != item.item || w.role != WORST || !w.over)
                {
                    say("a wire over its limit isn't its layer's");
                }
            }
            _ => say("an item's role is no wire's"),
        }
        if item.held != figure_holds(item.limit) {
            say("an item's held isn't its limit's");
        }
        if item.least || (item.unit != PER_UM && item.unit != A_CUT) || item.time_s.is_some() {
            say("an item has what no wire gives");
        }
        let placed = match item.places.as_slice() {
            [place] => {
                place.nets.len() == 1
                    && format!("{}: {}", place.nets[0], place.layer) == item.item
                    && place.devices.is_empty()
                    && place.role.is_empty()
                    && place.box_nm.is_unset()
                    && place.x_um.is_some()
                    && place.y_um.is_some()
            }
            _ => false,
        };
        if !placed {
            say("an item's place isn't its wire's");
        }
    }
    let failing = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))));
    let opted = line
        .sentences
        .iter()
        .any(|s| matches!(&s.of, Some(Says::LeftOut(left_out)) if left_out.what == [CHECK]));
    if !failing && !opted {
        let held: Vec<(&str, f64, bool)> = worsts
            .iter()
            .filter(|i| i.held)
            .map(|i| (i.item.as_str(), i.ratio, i.over))
            .collect();
        let derived = worst(&held).map(|at| match at {
            Some(at) => at_worst(&at, &Of::words("its limit")),
            None => note(NONE_LIMITED),
        });
        match (derived, line.sentences.first()) {
            (Ok(said), Some(first)) if said.encode_to_vec() == first.encode_to_vec() => {}
            (Ok(_), _) => say("its worst isn't its items'"),
            (Err(_), _) => say("its items' worst is refused"),
        }
        // Rated Not OK (Not followed of a guideline's) where a layer's
        // worst that a limit holds is over it, and only there.
        let not_ok = matches!(
            line.rating.as_known(),
            Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
        );
        if not_ok != held.iter().any(|(_, _, over)| *over) {
            say("its rating isn't its items' over");
        }
        // What no source limits, and what the block declines, as the
        // worsts say it.
        let mut unlimited: Vec<String> = worsts
            .iter()
            .filter(|i| i.unchecked == NO_SOURCE)
            .filter_map(|i| i.places.first().map(|p| p.layer.clone()))
            .collect();
        unlimited.sort();
        unlimited.dedup();
        let mut declined: Vec<(String, Vec<String>)> = Vec::new();
        for i in worsts
            .iter()
            .filter(|i| !i.unchecked.is_empty() && i.unchecked != NO_SOURCE)
        {
            let layer = i
                .places
                .first()
                .map(|p| p.layer.clone())
                .unwrap_or_default();
            match declined.iter_mut().find(|(why, _)| *why == i.unchecked) {
                Some((_, them)) => {
                    if !them.contains(&layer) {
                        them.push(layer);
                    }
                }
                None => declined.push((i.unchecked.clone(), vec![layer])),
            }
        }
        let mut said_unlimited = Vec::new();
        let mut said_declined = Vec::new();
        for sentence in &line.sentences {
            let Some(Says::LeftOut(left_out)) = &sentence.of else {
                continue;
            };
            match left_out.whose.as_known() {
                Some(Whose::REPORT) => {
                    said_unlimited.push(left_out.what.clone());
                    let them = if left_out.what.len() == 1 {
                        "it"
                    } else {
                        "them"
                    };
                    if left_out.why != format!("no source limits {them}") {
                        say("what no source limits isn't said of its layers");
                    }
                }
                Some(Whose::BLOCK) => {
                    said_declined.push((left_out.why.clone(), left_out.what.clone()));
                }
                Some(Whose::SPEC) => continue,
                _ => say("what it leaves out is no one's that the line says"),
            }
            if sentence.words != unchecked_words(&left_out.what, &left_out.why) {
                say("what it leaves unchecked isn't its words");
            }
        }
        let expected: Vec<Vec<String>> = if unlimited.is_empty() {
            Vec::new()
        } else {
            vec![unlimited]
        };
        if said_unlimited != expected {
            say("what no source limits isn't its items'");
        }
        if said_declined != declined {
            say("what the block declines isn't its items'");
        }
        acceptance_problems(line, true, &mut say);
        // Each layer over its limit, as the check judges it, is what the
        // block lists, and only that, on a line that doesn't fail: its test
        // fails a layer over its limit that it doesn't list, and an entry of
        // a name none of whose layers is (electromigration_reading's
        // `judge`; a report may name a layer twice). So each layer's worst
        // holds its own shortfall, whether or not a wire's item follows it.
        let over_unlisted = worsts
            .iter()
            .any(|w| w.over && w.accepted_by != KNOWN_VIOLATION);
        let listed_within = worsts.iter().any(|w| {
            w.accepted_by == KNOWN_VIOLATION && !worsts.iter().any(|o| o.item == w.item && o.over)
        });
        if over_unlisted || listed_within {
            say("a worst's over isn't what the block accepts");
        }
    } else {
        acceptance_problems(line, false, &mut say);
    }
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    if !opted {
        let mut clauses = String::new();
        for held in &by.estimates {
            let (figure, _) = figure_of(held);
            match held.taken.as_known() {
                Some(held_estimate::Taken::DECLINED) => continue,
                Some(held_estimate::Taken::OVERRIDDEN) => clauses.push_str(&format!(
                    "; {} by the block's own figure, in place of {}",
                    held.holds,
                    estimate(&figure)
                )),
                _ => clauses.push_str(&format!("; {} by {}", held.holds, estimate(&figure))),
            }
        }
        let unpurposed = unpurposed(line).unwrap_or_default();
        let head = unpurposed.strip_suffix(&clauses);
        let said = match (head, by.sources.as_slice()) {
            (Some(""), _) => by.states.is_empty() && by.activities.is_empty(),
            (Some(head), [source]) => {
                let mut scratch = CheckedBy::default();
                let tail = format!(
                    ": {}, at {}",
                    hooks(&by.states, &by.activities, &mut scratch),
                    by.conditions
                );
                let base = qualified(&source.words, source.guideline).0;
                head.strip_prefix(&base)
                    .and_then(|rest| rest.strip_suffix(&tail))
                    .is_some_and(|column| {
                        column.is_empty()
                            || column.starts_with(", its limits at ") && column.ends_with(" °C")
                    })
                    && !(by.states.is_empty() && by.activities.is_empty())
            }
            _ => false,
        };
        if !said {
            say("what checked it isn't its source's, hooks' and estimates'");
        }
    }
    for held in &by.estimates {
        let over = worsts.iter().any(|i| i.estimate == held.estimate && i.over);
        if held.short != over {
            say("an estimate's shortfall isn't its items'");
        }
    }
    estimate_problems(line, "wire and cut", &mut say);
    found
}
