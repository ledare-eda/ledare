// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The spec's line (`spec_line`): the block's requirements before layout and
//! after it, at their conditions, as the spec tests hold them, read from the
//! spec's reports, merged and summarized; after its rating, what its results
//! rest on that the PDK doesn't publish, the mismatches of Ledare's choosing
//! (`_resting`) and what each run's netlist rests on or leaves out; and in
//! its result the expectations met or what fails them, what the block
//! accepts after layout, what its spec checks leave out, the supplies that
//! the PDK's voltage figures cap, each mismatch of Ledare's choosing with
//! its tests (`_chosen`) and what the block declines or scales of Ledare's
//! estimates of a finger's stress (`_stressed`), with the block's reasons
//! (decisions/signoff.md, "The spec's line names what its results rest
//! on that the PDK doesn't publish, ...").
//!
//! The spec's own words are the crate `reading`'s, which spec/reading.py
//! reaches through its binding, so that each word is the Python's: the
//! merge, the problems, what a mismatch rests on, what the checks leave out.
//! Where table.py raises, the line is refused in the words of Python's
//! exception, in table.py's order.

use std::collections::HashMap;

use ledare_literals::quoted;
use pool_reading::estimate_firmness;
use python_format::{format_g, format_general};
use reading::merges::merge;
use reading::words::{
    Fault, Listed as Known, UNSIMULATED, describe_run_only, describe_unsimulated,
    merged_supply_cap, problems, resting,
};
use reports::summaries::summarize;
use signoff_table_rust_proto::ledare::signoff::table::{
    EstimateNote, Family, LeftOut, Line, Rating, Resting, Sentence, Unfinishing, estimate_note,
    left_out::Whose, resting::Kind,
};
use spec_report_rust_proto::ledare::{
    ChosenMismatch, ChosenStress, PostlayoutSubset, SampleSubset, SpecReport,
};

use crate::accepts::listing;
use crate::inputs::Listed;
use crate::spec_listing::{POSTLAYOUT, expectations_of};
use crate::words::{and, code, fails, line, note, sentence, single};

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;

/// Normalizes legacy stress-estimate resting phrases recorded in `SpecReport.resting`
/// (`"Ledare's [rough ]estimate"` / `"Ledare's [roughly ]estimated"`) to `"the PDK
/// package's ..."`, while preserving Ledare's own diffusion-spreading resistance
/// phrase (`"with Ledare's rough estimate of the diffusion's resistance where ..."`).
fn normalize_netlist_resting(raw: &str) -> String {
    if let Some((prefix, rest)) = raw.split_once(": ")
        && !prefix.is_empty()
        && prefix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return format!("{prefix}: {}", normalize_netlist_resting(rest));
    }
    if raw.starts_with("with Ledare's rough estimate of the diffusion's resistance where ") {
        return raw.to_string();
    }
    for (old, new) in [
        (
            "with Ledare's estimate of the ",
            "with the PDK package's estimate of the ",
        ),
        (
            "with Ledare's rough estimate of the ",
            "with the PDK package's rough estimate of the ",
        ),
        (
            "without Ledare's estimate of the ",
            "without the PDK package's estimate of the ",
        ),
        (
            "without Ledare's rough estimate of the ",
            "without the PDK package's rough estimate of the ",
        ),
        (
            "without Ledare's estimated ",
            "without the PDK package's estimated ",
        ),
        (
            "without Ledare's roughly estimated ",
            "without the PDK package's roughly estimated ",
        ),
    ] {
        if let Some(rest) = raw.strip_prefix(old) {
            return format!("{new}{rest}");
        }
    }
    if let Some(head) = raw.strip_suffix(", in place of Ledare's estimate") {
        return format!("{head}, in place of the PDK package's estimate");
    }
    raw.to_string()
}

/// The check whose sentence says that leaving tests out marks the block
/// unfinished (signoff_table.proto's `Unfinishing.check`).
pub const UNSIMULATED_CHECK: &str = "unsimulated";

/// The words of Python's exception that spec/reading.py's binding raises of
/// `fault`: a `QuantityError` of a quantity that doesn't convert, an
/// `IndexError` of an empty list's last item, a `KeyError` of a kind that
/// isn't one, whose words are the key's `repr`.
pub fn faulted(fault: Fault) -> String {
    match fault {
        Fault::Quantity(refusal) => refusal.to_string(),
        Fault::Index => "list index out of range".to_string(),
        Fault::Key(key) => quoted(&key),
    }
}

/// The reports of each check of `reports`, a spec check's shards, merged
/// (`spec_reading.merge`) and each summarized (`reports.summarize`), as
/// table.py reads them; refused in the words of their `ValueError`.
pub fn merged(reports: &[SpecReport]) -> Result<Vec<SpecReport>, String> {
    let mut combined = merge(reports).map_err(|error| error.to_string())?;
    for report in &mut combined {
        summarize(report).map_err(|error| error.to_string())?;
    }
    Ok(combined)
}

/// The expectations whose shortfalls after layout the block accepts, by
/// test and label, with why (`spec_reading.expectations_of` of its
/// `postlayout` entries), as spec/reading.py's binding gives them to
/// `problems`.
pub fn known(listed: &Listed) -> Result<Known, String> {
    Ok(expectations_of(&listed.entries(POSTLAYOUT))?
        .into_iter()
        .collect())
}

/// The spec's line (`spec_line`), of its reports before layout, `before`,
/// and after it, `after`, each a check's shards, read after layout only of
/// a block with a layout: Not OK where a check fails, where the spec's
/// `run_only` marks narrow one, or where the block
/// lists a shortfall after layout; Unchecked where its spec checks leave
/// tests out (`unsimulated`), which its result says, with why and that it
/// marks the block unfinished; else OK. Refused where table.py raises.
pub fn spec_line(
    before: &[SpecReport],
    after: &[SpecReport],
    listed: &Listed,
    layout: bool,
) -> Result<Line, String> {
    let by = format!(
        "Its requirements, {}",
        if layout {
            "before and after layout, at their conditions"
        } else {
            "before layout, at their conditions: it has no layout"
        }
    );
    let mut checks: Vec<(&str, &[SpecReport], Known)> =
        vec![("before layout", before, Known::new())];
    if layout {
        checks.push(("after layout", after, known(listed)?));
    }
    let mut found_problems: Vec<String> = Vec::new();
    let mut runs: Vec<SpecReport> = Vec::new();
    for (when, reports, known) in &checks {
        let combined = merge(reports).map_err(|error| error.to_string())?;
        let [report] = <[SpecReport; 1]>::try_from(combined).map_err(|combined| {
            format!(
                "the spec's reports {when} are of {} checks, not one",
                combined.len()
            )
        })?;
        let mut report = report;
        summarize(&mut report).map_err(|error| error.to_string())?;
        let mut found = problems(&report, known, &[]).map_err(faulted)?;
        // A check before layout that leaves every test to the check after
        // layout records none, which is no problem.
        if report.measurements.is_empty()
            && report.errors.is_empty()
            && report.left_to_layout.is_empty()
        {
            found.push("the reports record no evaluation".to_string());
        }
        // A check that the spec's `run_only` marks narrow judged part of the
        // spec, a reading's, which no table rates met.
        if let Some(narrowed) = describe_run_only(&report) {
            found.push(narrowed);
        }
        found_problems.extend(found.iter().map(|problem| format!("{when}, {problem}")));
        runs.push(report);
    }

    // The mismatches of Ledare's choosing that its Monte Carlo tests rest
    // on, before layout and after it, each once by its words in the
    // result, where first said, but each its last mismatch of those words,
    // as table.py's dict keeps them.
    let mut chosen: Vec<(Sentence, &ChosenMismatch)> = Vec::new();
    for found in runs.iter().flat_map(|report| report.chosen.iter()) {
        let said = chosen_sentence(found, listed);
        match chosen.iter_mut().find(|(at, _)| at.words == said.words) {
            Some((_, last)) => *last = found,
            None => chosen.push((said, found)),
        }
    }
    // What each run's netlist rests on, after its heading once, joined by
    // "and" (`SpecReport.resting`).
    let mut rests_on = resting_clauses(&chosen.iter().map(|(_, c)| *c).collect::<Vec<_>>());
    for ((when, _, _), report) in checks.iter().zip(&runs) {
        if !report.resting.is_empty() {
            let parts: Vec<String> = report
                .resting
                .iter()
                .map(|r| normalize_netlist_resting(r))
                .collect();
            rests_on.push(Resting {
                words: format!("{when}, {}", parts.join(" and ")),
                kind: Kind::NETLIST.into(),
                ..Resting::default()
            });
        }
    }
    let all_subsets: Vec<&PostlayoutSubset> = runs
        .iter()
        .flat_map(|report| report.postlayout_subsets.iter())
        .collect();
    if let Some(clause) = postlayout_subset_resting(&all_subsets) {
        rests_on.push(clause);
    }
    let resting = rests_on
        .iter()
        .map(|clause| clause.words.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let spec = |line: Line| Line {
        family: Family::SPEC.into(),
        key: "spec".to_string(),
        resting: resting.clone(),
        rests_on: rests_on.clone(),
        ..line
    };
    if !found_problems.is_empty() {
        return Ok(spec(single(
            "Spec",
            &by,
            fails(&found_problems),
            Rating::NOT_OK,
        )));
    }

    let entries = listed.entries(POSTLAYOUT);
    let lead = lead(&runs, layout, !entries.is_empty(), &all_subsets);
    let left_out = listed.left_out()?;
    let mut parts = vec![note(lead)];
    parts.extend(listing(POSTLAYOUT, listed, &HashMap::new(), false)?);
    parts.extend(left_to_layout(&runs[0], layout));
    parts.extend(unsimulated(&left_out)?);
    if !left_out.is_empty() {
        parts.push(sentence(
            "Leaving them out marks the block unfinished: no other block can use it".to_string(),
            Unfinishing {
                check: UNSIMULATED_CHECK.to_string(),
                ..Unfinishing::default()
            },
        ));
    }
    // The tests and bench measurement instances that the cap lowers in either
    // check, each once: a test that the check before layout leaves out is
    // capped only after layout.
    if let Some(cap) = merged_supply_cap(&runs)
        && (!cap.capped.is_empty() || !cap.capped_measurements.is_empty())
    {
        let mut names: Vec<String> = cap
            .capped
            .iter()
            .map(|test| code(test.test.strip_prefix("test_").unwrap_or(&test.test)))
            .collect();
        for measurement in &cap.capped_measurements {
            let lead = if names.is_empty() {
                "Measurement"
            } else {
                "measurement"
            };
            // Recorded only of a test that measures it, so `tests` is never
            // empty.
            let tests: Vec<String> = measurement
                .tests
                .iter()
                .map(|test| code(test.strip_prefix("test_").unwrap_or(test)))
                .collect();
            names.push(format!(
                "{lead} {} (in {})",
                code(&measurement.instance),
                and(&tests)
            ));
        }
        let stated = crate::words::python_max(
            cap.capped
                .iter()
                .flat_map(|test| test.stated.iter().copied())
                .chain(cap.capped_measurements.iter().map(|m| m.stated)),
        )?;
        parts.push(note(format!(
            "{} {} up to {} of the nominal supply, simulated at {} of it, {} V, the highest \
             that the PDK's voltage figures allow",
            and(&names),
            if names.len() > 1 { "state" } else { "states" },
            format_g(stated),
            format_general(cap.scale, 4),
            format_general(cap.highest, 4),
        )));
    }
    parts.extend(chosen.into_iter().map(|(said, _)| said));
    // What the block declines or scales of Ledare's estimates of a finger's
    // stress, which its extracted fingers take, with its reason, each once.
    let mut stresses: Vec<Sentence> = Vec::new();
    for found in runs.iter().flat_map(|report| report.stressed.iter()) {
        if found.declined || found.own_scale != 0.0 {
            let said = stressed_sentence(found, listed);
            if !stresses.iter().any(|at| at.words == said.words) {
                stresses.push(said);
            }
        }
    }
    parts.extend(stresses);
    parts.extend(postlayout_subset_sentences(&all_subsets));
    // A listed shortfall after layout is an issue that the block accepts;
    // tests that its checks leave out, a part that it leaves unchecked, as
    // are the tests that need the drawn layout where the table has no
    // layout, so no check after layout judges them.
    let rating = if !entries.is_empty() {
        Rating::NOT_OK
    } else if !left_out.is_empty() || (!layout && !runs[0].left_to_layout.is_empty()) {
        Rating::UNCHECKED
    } else {
        Rating::OK
    };
    Ok(spec(line("Spec", &by, parts, rating)))
}

/// "All 2 expectations", "Its expectation", of `count`.
fn every(count: usize) -> String {
    if count != 1 {
        format!("All {count} expectations")
    } else {
        "Its expectation".to_string()
    }
}

/// The spec line's first sentence, of the merged `runs`, before layout and,
/// with a `layout`, after it, of a block that lists shortfalls after layout
/// where `accepts`: what each check judged met. Where the check before
/// layout leaves tests out, as they need the drawn layout, it counts what
/// it judged apart from what the check after layout judged, which judges
/// them, and with no layout, only what it judged, never "All 0". When
/// `subsets` is non-empty after layout, the post-layout claim is qualified by
/// what was checked ("on the conditions checked", "on the samples checked", or
/// "on the conditions and samples checked").
fn lead(runs: &[SpecReport], layout: bool, accepts: bool, subsets: &[&PostlayoutSubset]) -> String {
    let before = runs[0].expectations.len();
    let after = runs[runs.len() - 1].expectations.len();
    let deferred = !runs[0].left_to_layout.is_empty();
    let has_cond_subset = subsets
        .iter()
        .any(|s| s.subset_conditions < s.full_conditions);
    let has_sample_subset = subsets.iter().any(|s| !s.samples.is_empty());
    let checked_scope = match (has_cond_subset, has_sample_subset) {
        (true, true) => Some("on the conditions and samples checked"),
        (true, false) => Some("on the conditions checked"),
        (false, true) => Some("on the samples checked"),
        (false, false) => None,
    };
    if !deferred {
        let every = every(after);
        return if !layout {
            format!("{every} met")
        } else if accepts {
            match checked_scope {
                Some(scope) => {
                    format!(
                        "{every} met before layout, and after it all but those that it accepts, {scope}"
                    )
                }
                None => {
                    format!("{every} met before layout, and after it all but those that it accepts")
                }
            }
        } else {
            match checked_scope {
                Some(scope) => format!("{every} met before layout, and after it {scope}"),
                None => format!("{every} met, before and after layout"),
            }
        };
    }
    // What the check before layout judged of them.
    let judged = match before {
        0 => None,
        1 => Some("the one".to_string()),
        n => Some(format!("the {n}")),
    };
    if !layout {
        return match before {
            0 => "No expectation checked".to_string(),
            1 => "The one expectation that it checks met".to_string(),
            n => format!("All {n} expectations that it checks met"),
        };
    }
    let every = every(after);
    match (judged, accepts, checked_scope) {
        (None, false, None) => format!("{every} met after layout"),
        (None, false, Some(scope)) => format!("{every} met after layout {scope}"),
        (None, true, None) => format!("{every} met after layout but those that it accepts"),
        (None, true, Some(scope)) => {
            format!("{every} met after layout {scope} but those that it accepts")
        }
        (Some(judged), false, None) => format!(
            "{every} met after layout, and before it {judged} that the check before layout judges"
        ),
        (Some(judged), false, Some(scope)) => format!(
            "{every} met after layout {scope}, and before it {judged} that the check before \
             layout judges"
        ),
        (Some(judged), true, None) => format!(
            "{every} met after layout but those that it accepts, and before it {judged} that the \
             check before layout judges"
        ),
        (Some(judged), true, Some(scope)) => format!(
            "{every} met after layout {scope} but those that it accepts, and before it {judged} \
             that the check before layout judges"
        ),
    }
}

/// The tests that the check before layout, `before`, leaves out, as they
/// need the drawn layout, which it reads none of (decisions/specs.md, "A
/// spec check before layout reads none of the block's layout, ..."). With a
/// `layout`, the check after layout judges them, which lowers no rating:
/// "Before layout, `area` and `gradient` wait for the check after layout,
/// as they need the drawn layout". Without one, a sweep's variant that
/// draws none, nothing judges them, which leaves them unchecked: "`area` is
/// unchecked, as it needs the drawn layout, which this target doesn't
/// draw". One note, none where it leaves none.
fn left_to_layout(before: &SpecReport, layout: bool) -> Option<Sentence> {
    if before.left_to_layout.is_empty() {
        return None;
    }
    let tests: Vec<String> = before
        .left_to_layout
        .iter()
        .map(|left| code(left.test.strip_prefix("test_").unwrap_or(&left.test)))
        .collect();
    let many = tests.len() > 1;
    Some(note(if layout {
        format!(
            "Before layout, {} {} for the check after layout, as {} the drawn layout",
            and(&tests),
            if many { "wait" } else { "waits" },
            if many { "they need" } else { "it needs" },
        )
    } else {
        format!(
            "{} {} unchecked, as {} the drawn layout, which this target doesn't draw",
            and(&tests),
            if many { "are" } else { "is" },
            if many { "they need" } else { "it needs" },
        )
    }))
}

/// What the spec checks leave out, by kind, with why: a sentence for each
/// reason, its kinds in the reverse order of their keys, in
/// `describe_unsimulated`'s words, each a `LeftOut` of the block's, its
/// kinds by their keys ("monte_carlo"), from which the gate says them again.
pub(crate) fn unsimulated(left_out: &[(String, String)]) -> Result<Vec<Sentence>, String> {
    let mut kinds: Vec<&(String, String)> = left_out.iter().collect();
    kinds.sort_by(|(a, _), (b, _)| b.cmp(a));
    let mut by_why: Vec<(&str, Vec<(String, String)>)> = Vec::new();
    for (kind, why) in kinds {
        match by_why.iter_mut().find(|(given, _)| *given == why.as_str()) {
            Some((_, of)) => of.push((kind.clone(), why.clone())),
            None => by_why.push((why.as_str(), vec![(kind.clone(), why.clone())])),
        }
    }
    let said = describe_unsimulated(left_out).map_err(faulted)?;
    if said.len() != by_why.len() {
        return Err(format!(
            "the spec's words of what its checks leave out are {} sentences, not {}",
            said.len(),
            by_why.len()
        ));
    }
    Ok(said
        .into_iter()
        .zip(by_why)
        .map(|(words, (why, of))| {
            sentence(
                words,
                LeftOut {
                    what: of.into_iter().map(|(kind, _)| kind).collect(),
                    why: why.to_string(),
                    whose: Whose::BLOCK.into(),
                    ..LeftOut::default()
                },
            )
        })
        .collect())
}

/// The sentence that the spec's line gives of what its checks leave out,
/// of `what`, kinds by their keys, and `why`, in `describe_unsimulated`'s
/// words; None of a kind that `UNSIMULATED` doesn't name. The gate's
/// reading of a `LeftOut` of the spec's.
pub fn unsimulated_words(what: &[String], why: &str) -> Option<String> {
    if what
        .iter()
        .any(|kind| !UNSIMULATED.iter().any(|(key, _)| key == kind))
    {
        return None;
    }
    let left_out: Vec<(String, String)> = what
        .iter()
        .map(|kind| (kind.clone(), why.to_string()))
        .collect();
    match describe_unsimulated(&left_out).ok()?.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// What the spec's results rest on that the PDK doesn't publish, after its
/// rating, each once (`_resting`): "with Ledare's estimated resistor
/// mismatch and the `mim` mismatch that Ledare reads from the PDK's
/// documented matching"; then each figure that the block gives in place of
/// an estimate, a clause of its own, "with the block's own resistor
/// mismatch, in place of Ledare's estimate"; then what they would rest on
/// but for the block's decline, "without Ledare's estimated resistor
/// mismatch"; a clause each, which "; " joins; none for none.
pub(crate) fn resting_clauses(chosen: &[&ChosenMismatch]) -> Vec<Resting> {
    // Each mismatch's words, each once where first said, with the
    // estimates said by them.
    let words = |found: &[&&ChosenMismatch]| -> Vec<(String, Vec<String>)> {
        let mut said: Vec<(String, Vec<String>)> = Vec::new();
        for c in found {
            let words = resting(c);
            let at = match said.iter().position(|(w, _)| *w == words) {
                Some(at) => at,
                None => {
                    said.push((words, Vec::new()));
                    said.len() - 1
                }
            };
            if !said[at].1.contains(&c.estimate) {
                said[at].1.push(c.estimate.clone());
            }
        }
        said
    };
    let clause = |words: String, estimates: Vec<String>| {
        let estimates: Vec<String> = estimates.into_iter().filter(|e| !e.is_empty()).collect();
        Resting {
            words,
            kind: Kind::MISMATCH.into(),
            // The estimate's name where the clause says one alone.
            estimate: match estimates.as_slice() {
                [one] => one.clone(),
                _ => String::new(),
            },
            ..Resting::default()
        }
    };
    let gathered = |said: Vec<(String, Vec<String>)>, prefix: &str| {
        let mut estimates: Vec<String> = Vec::new();
        let mut plain: Vec<String> = Vec::new();
        for (words, of) in said {
            plain.push(words.strip_prefix(prefix).unwrap_or(&words).to_string());
            for estimate in of {
                if !estimates.contains(&estimate) {
                    estimates.push(estimate);
                }
            }
        }
        (plain, estimates)
    };
    let mut groups: Vec<Resting> = Vec::new();
    let dealt: Vec<&&ChosenMismatch> = chosen
        .iter()
        .filter(|c| !c.declined && c.own_percent_um == 0.0)
        .collect();
    let (plain, estimates) = gathered(words(&dealt), "with ");
    if !plain.is_empty() {
        groups.push(clause(format!("with {}", and(&plain)), estimates));
    }
    let own: Vec<&&ChosenMismatch> = chosen.iter().filter(|c| c.own_percent_um != 0.0).collect();
    for (words, estimates) in words(&own) {
        groups.push(clause(words, estimates));
    }
    let declined: Vec<&&ChosenMismatch> = chosen.iter().filter(|c| c.declined).collect();
    let (declined, estimates) = gathered(words(&declined), "without ");
    if !declined.is_empty() {
        groups.push(clause(format!("without {}", and(&declined)), estimates));
    }
    groups
}

/// The tests of a mismatch or a stress, without `test_`, as code, in a list.
fn tests_of(tests: &[String]) -> String {
    let named: Vec<String> = tests
        .iter()
        .map(|test| code(test.strip_prefix("test_").unwrap_or(test)))
        .collect();
    and(&named)
}

/// The block's reason for declining or overriding `estimate`, from its
/// exceptions file; "" where it gives none.
fn why_of(listed: &Listed, estimate: &str) -> String {
    listed.estimates.get(estimate).cloned().unwrap_or_default()
}

/// `call`, whose call it is, the block's exceptions file's, with why where it
/// gives it.
fn reason(call: &str, why: &str) -> String {
    let mut words = format!("Its exceptions file {call}");
    if !why.is_empty() {
        words.push_str(": ");
        words.push_str(why);
    }
    words
}

/// A mismatch of Ledare's choosing that the spec's Monte Carlo tests rest
/// on, as the spec's line says it (`_chosen`): "Its Monte Carlo tests vary
/// `poly_high` by Ledare's estimate, 3.47 % µm, from another PDK's figure,
/// SKY130's res_high_po and res_xhigh_po, as <what the PDK publishes of
/// it>: `offset`"; where the block gives its own figure in its place, "...
/// vary `poly_high` by the block's own figure, 2.5 % µm, in place of
/// Ledare's estimate, 3.47 % µm, from ...: `offset`. Its exceptions file
/// gives that figure: <why>"; where it declines it, "... leave `poly_high`
/// at nominal, declining Ledare's estimate, ...: `offset`. Its exceptions
/// file declines it: <why>". A note of what Ledare deals, an `EstimateNote` of
/// what the block declines or gives in its place.
fn chosen_sentence(chosen: &ChosenMismatch, listed: &Listed) -> Sentence {
    let tests = tests_of(&chosen.tests);
    let figure = format!("{} % µm", format_g(chosen.coefficient_percent_um));
    let device = code(&chosen.device_class);
    if chosen.estimate.is_empty() {
        return note(format!(
            "Its Monte Carlo tests vary {device} by the mismatch that Ledare reads from the \
             PDK's documented matching, {figure}, as the PDK's models draw none: {tests}"
        ));
    }
    let estimate = format!(
        "{}, {figure}, from {}, {}, as {}",
        estimate_firmness(&chosen.firmness),
        chosen.basis,
        chosen.source,
        chosen.missing
    );
    let (does, call, kind) = if chosen.declined {
        (
            format!("leave {device} at nominal, declining {estimate}"),
            "declines it",
            estimate_note::Kind::DECLINED,
        )
    } else if chosen.own_percent_um != 0.0 {
        (
            format!(
                "vary {device} by the block's own figure, {} % µm, in place of {estimate}",
                format_g(chosen.own_percent_um)
            ),
            "gives that figure",
            estimate_note::Kind::GIVEN,
        )
    } else {
        return note(format!(
            "Its Monte Carlo tests vary {device} by {estimate}: {tests}"
        ));
    };
    let reason = reason(call, &why_of(listed, &chosen.estimate));
    let words = if chosen.tests.is_empty() {
        format!("No Monte Carlo test's samples have a unit of {device}. {reason}")
    } else {
        format!("Its Monte Carlo tests {does}: {tests}. {reason}")
    };
    sentence(
        words,
        EstimateNote {
            estimate: chosen.estimate.clone(),
            kind: kind.into(),
            ..EstimateNote::default()
        },
    )
}

/// What a block declines or scales of one of Ledare's estimates of a
/// finger's stress, as the spec's line says it, with the reason that its
/// exceptions file gives (`_stressed`): "After layout its 6 extracted fingers
/// are left without Ledare's rough estimate of the diffusion's stress, from
/// another PDK's figure, SKY130's coefficients, as <what the PDK publishes
/// of it>. Its exceptions file declines it: <why>"; or "... take the block's
/// own scale, 0.5 times the coefficients of Ledare's rough estimate ... Its
/// exceptions file gives that scale: <why>". An `EstimateNote`.
fn stressed_sentence(chosen: &ChosenStress, listed: &Listed) -> Sentence {
    let firmness = estimate_firmness(&chosen.firmness);
    let estimate = format!(
        "{firmness} of the {}, from {}, {}, as {}",
        chosen.phrase, chosen.basis, chosen.source, chosen.missing
    );
    let one = chosen.fingers == 1;
    let fingers = if one {
        "its extracted finger".to_string()
    } else {
        format!("its {} extracted fingers", chosen.fingers)
    };
    if !chosen.children.is_empty() {
        let targets: Vec<String> = chosen.children.iter().map(|target| code(target)).collect();
        let children = and(&targets);
        let many = chosen.children.len() > 1;
        let place = if many {
            format!("In extracted children {children}")
        } else {
            format!("In extracted child {children}")
        };
        let own = if many {
            "the children's own scale"
        } else {
            "the child's own scale"
        };
        let (does, reason, kind) = if chosen.declined {
            (
                format!(
                    "{fingers} {} left without {estimate}",
                    if one { "is" } else { "are" }
                ),
                if many {
                    format!("The exceptions files of {children} decline it")
                } else {
                    format!("{children}'s exceptions file declines it")
                },
                estimate_note::Kind::DECLINED,
            )
        } else {
            (
                format!(
                    "{fingers} {} {own}, {} times the coefficients of {estimate}",
                    if one { "takes" } else { "take" },
                    format_g(chosen.own_scale)
                ),
                if many {
                    format!("The exceptions files of {children} give that scale")
                } else {
                    format!("{children}'s exceptions file gives that scale")
                },
                estimate_note::Kind::GIVEN,
            )
        };
        let words = if chosen.fingers == 0 {
            format!(
                "No extracted finger is of the classes of {firmness} of the {}. {reason}",
                chosen.phrase
            )
        } else {
            format!("{place}, {does}. {reason}")
        };
        return sentence(
            words,
            EstimateNote {
                estimate: chosen.estimate.clone(),
                kind: kind.into(),
                ..EstimateNote::default()
            },
        );
    }
    let (does, call, kind) = if chosen.declined {
        (
            format!(
                "{fingers} {} left without {estimate}",
                if one { "is" } else { "are" }
            ),
            "declines it",
            estimate_note::Kind::DECLINED,
        )
    } else {
        (
            format!(
                "{fingers} {} the block's own scale, {} times the coefficients of {estimate}",
                if one { "takes" } else { "take" },
                format_g(chosen.own_scale)
            ),
            "gives that scale",
            estimate_note::Kind::GIVEN,
        )
    };
    let reason = reason(call, &why_of(listed, &chosen.estimate));
    let words = if chosen.fingers == 0 {
        format!(
            "No extracted finger is of the classes of {firmness} of the {}. {reason}",
            chosen.phrase
        )
    } else {
        format!("After layout {does}. {reason}")
    };
    sentence(
        words,
        EstimateNote {
            estimate: chosen.estimate.clone(),
            kind: kind.into(),
            ..EstimateNote::default()
        },
    )
}

/// Short description of one test's post-layout subset for the `Resting` clause:
/// e.g. `"25 of 225 conditions"`, `"20 of 50 Monte Carlo samples"`, or both.
fn subset_clause_scope(subset: &PostlayoutSubset) -> String {
    let mut parts: Vec<String> = Vec::new();
    if subset.subset_conditions < subset.full_conditions {
        parts.push(format!(
            "{} of {} conditions",
            subset.subset_conditions, subset.full_conditions
        ));
    }
    if subset.samples.len() == 1 {
        let s = &subset.samples[0];
        parts.push(format!(
            "{} of {} Monte Carlo samples",
            s.subset_samples, s.full_samples
        ));
    } else {
        for s in &subset.samples {
            parts.push(format!(
                "{} of {} Monte Carlo samples ({})",
                s.subset_samples,
                s.full_samples,
                code(&s.measure)
            ));
        }
    }
    if parts.is_empty() {
        format!(
            "{} of {} conditions",
            subset.subset_conditions, subset.full_conditions
        )
    } else {
        parts.join(" and ")
    }
}

/// The `POSTLAYOUT_SUBSET` resting clause when the extracted spec ran one or
/// more tests on a stated post-layout subset. When every subsetted test shares
/// the same scope (e.g. `"25 of 225 conditions"`), writes
/// `"after layout, 25 of 225 conditions"`; otherwise names each test with its
/// scope.
pub(crate) fn postlayout_subset_resting(subsets: &[&PostlayoutSubset]) -> Option<Resting> {
    if subsets.is_empty() {
        return None;
    }
    let scopes: Vec<String> = subsets.iter().map(|s| subset_clause_scope(s)).collect();
    let words = if scopes.iter().all(|s| s == &scopes[0]) {
        format!("after layout, {}", scopes[0])
    } else {
        let named: Vec<String> = subsets
            .iter()
            .zip(&scopes)
            .map(|(subset, scope)| {
                let test = subset.test.strip_prefix("test_").unwrap_or(&subset.test);
                format!("{} {scope}", code(test))
            })
            .collect();
        format!("after layout, {}", named.join(", "))
    };
    Some(Resting {
        words,
        kind: Kind::POSTLAYOUT_SUBSET.into(),
        ..Resting::default()
    })
}

/// Groups post-layout subsets sharing identical condition counts, sample
/// overrides and reason into `(tests_without_prefix, scope, trimmed_why)`.
pub(crate) fn postlayout_subset_groups(
    subsets: &[&PostlayoutSubset],
) -> Vec<(Vec<String>, String, String)> {
    type Key<'a> = (u32, u32, Vec<(&'a str, u32, u32)>, &'a str);
    let mut groups: Vec<(Key<'_>, Vec<String>)> = Vec::new();
    for subset in subsets {
        let samples_key: Vec<(&str, u32, u32)> = subset
            .samples
            .iter()
            .map(|s: &SampleSubset| (s.measure.as_str(), s.full_samples, s.subset_samples))
            .collect();
        let key: Key<'_> = (
            subset.full_conditions,
            subset.subset_conditions,
            samples_key,
            subset.why.as_str(),
        );
        let test = subset
            .test
            .strip_prefix("test_")
            .unwrap_or(&subset.test)
            .to_string();
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, tests)) => {
                if !tests.contains(&test) {
                    tests.push(test);
                }
            }
            None => groups.push((key, vec![test])),
        }
    }
    groups
        .into_iter()
        .map(|((full, sub, samples, why), tests)| {
            let has_cond = sub < full;
            let sample_parts: Vec<String> = samples
                .iter()
                .map(|(measure, full_s, sub_s)| {
                    format!(
                        "{sub_s} of {full_s} Monte Carlo samples for {}",
                        code(measure)
                    )
                })
                .collect();
            let scope = match (has_cond, sample_parts.is_empty()) {
                (true, true) => {
                    let unchecked = full.saturating_sub(sub);
                    format!("{sub} of {full} conditions, leaving {unchecked} unchecked")
                }
                (true, false) => {
                    let unchecked = full.saturating_sub(sub);
                    format!(
                        "{sub} of {full} conditions ({unchecked} unchecked) and {}",
                        sample_parts.join(", ")
                    )
                }
                (false, false) => sample_parts.join(", "),
                (false, true) => format!("{sub} of {full} conditions"),
            };
            let trimmed_why = why.trim_end_matches('.').to_string();
            (tests, scope, trimmed_why)
        })
        .collect()
}

/// Notes naming every test that ran a post-layout subset of conditions or
/// Monte Carlo samples, with counts and the spec's stated reason (`why`).
/// Tests sharing identical counts, sample overrides, and reason are grouped
/// into one sentence.
fn postlayout_subset_sentences(subsets: &[&PostlayoutSubset]) -> Vec<Sentence> {
    postlayout_subset_groups(subsets)
        .into_iter()
        .map(|(tests, scope, why)| {
            let coded: Vec<String> = tests.iter().map(|t| code(t)).collect();
            let verb = if coded.len() > 1 { "run" } else { "runs" };
            let reason = if why.is_empty() {
                String::new()
            } else {
                format!(": {why}")
            };
            note(format!(
                "After layout, {} {verb} a subset of {scope}{reason}",
                and(&coded)
            ))
        })
        .collect()
}
