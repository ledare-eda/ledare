// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the lines of four checks of the electromigration check's pool
//! share (proposals/done/signoff_table_in_rust.md, MR 12): the resistor
//! currents and their guideline (resistor_currents.rs), the high-voltage
//! wells (high_voltage_wells.rs), the hot carriers (hot_carriers.rs) and
//! the diode bias (diode_bias.rs). What the block lists, as their judges
//! take it, their words, and the structure checks that their `problems`
//! make alike: what kind of line it is, its acceptances' items, what
//! follows "What checked it", the estimates' clauses and notes, and the
//! sentences of what a check left out; and `problems`, which gate.rs's
//! `consistent` calls of every line of the four families. The lines of the
//! pool's other checks, the electromigration check's (electromigration.rs)
//! and the poly checks' (poly.rs), share some of it too: their acceptances'
//! items (`accepted_problems`), what follows "What checked it"
//! (`unpurposed`) and the words of what a check left out
//! (`unchecked_words`, `activities_words`).

use buffa::Message;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, CheckedBy, Family, HeldEstimate, Inherited, Item, LeftOut, Line, Place, Rating, Resting,
    Sentence, estimate_note, held_estimate, left_out::Whose, note::Kind as NoteKind, resting,
    sentence::Of as Says,
};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, same_bound};
use crate::arguments::Block;
use crate::estimates::{declined, figure_of, given};
use crate::inputs::Listed;
use crate::words::{UNLISTED, and, capitalize, code, hooks, sentence, strip, unit};
use crate::worst::distinct;

/// The block's entries of `check`, as a judge of the pool takes them
/// (`known` of resistor_currents_reading.py's and the others' `judge`):
/// each item's name and why, and its pin, in the listing's order.
pub fn known(listed: &Listed, check: &str) -> Vec<(String, pool_reading::Listed)> {
    listed
        .entries(check)
        .items
        .into_iter()
        .map(|(item, entry)| {
            (
                item,
                pool_reading::Listed {
                    why: entry.why,
                    at_most: entry.at_most,
                },
            )
        })
        .collect()
}

/// Where an item is, by the device that it names: a resistor, a diode or
/// a MOSFET, by its name in the circuit, a placed block's by its path.
pub fn device(name: &str) -> Vec<Place> {
    vec![Place {
        devices: vec![name.to_string()],
        ..Place::default()
    }]
}

/// The limits of `held` at the worst's `items`, each once, the first of
/// equal ones, as table.py's set of them keeps it (`distinct`).
pub fn limits_at<'a>(held: impl IntoIterator<Item = (&'a str, f64)>, items: &[String]) -> Vec<f64> {
    distinct(
        held.into_iter()
            .filter(|(item, _)| items.iter().any(|i| i == item))
            .map(|(_, limit)| limit),
    )
}

/// Whether two sentences are alike, by their encoded bytes, so that a
/// figure of NaN is alike with itself, as the words that it gives are.
pub fn alike(a: Option<&Sentence>, b: Option<&Sentence>) -> bool {
    a.map(Message::encode_to_vec) == b.map(Message::encode_to_vec)
}

/// What kind of line a family's is, by its sentences: one whose test
/// fails; one of a check that has nothing to read, which the block's
/// `unchecked` or the PDK leaves so; one of a check with nothing at risk,
/// what checked it the count that found so; one whose estimate the block
/// declines; or one of what the check measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Failing,
    OptedOut,
    Absent,
    Declined,
    Measured,
}

/// The kind of `line` (`Shape`).
pub fn shape(line: &Line) -> Shape {
    let says = |of: fn(&Says) -> bool| line.sentences.iter().any(|s| s.of.as_ref().is_some_and(of));
    if says(|of| matches!(of, Says::Failure(_))) {
        return Shape::Failing;
    }
    if says(
        |of| matches!(of, Says::LeftOut(left) if left.whose == Whose::BLOCK || left.whose == Whose::PDK),
    ) {
        return Shape::OptedOut;
    }
    if line
        .checked_by
        .as_option()
        .is_some_and(|by| !by.inventory.is_empty())
    {
        return Shape::Absent;
    }
    if says(|of| {
        matches!(of, Says::Estimate(note)
            if note.kind.as_known() == Some(estimate_note::Kind::DECLINED))
    }) {
        return Shape::Declined;
    }
    Shape::Measured
}

/// The rating that a measured line's family gives it, as `Slot::line`
/// keeps it: a guideline's Not OK, Not followed.
pub fn rated(line: &Line, rating: Rating) -> Rating {
    if rating == Rating::NOT_OK && line.basis == Basis::GUIDELINE {
        Rating::NOT_FOLLOWED
    } else {
        rating
    }
}

/// Whether `line.rating` matches `expected`, allowing `PdkList.item_basis`
/// cross-basis ratings only when `lines::finish_listed_slot` can produce them:
/// - `Basis::RULE` with expected `Rating::NOT_OK`: accepts
///   `Rating::NOT_FOLLOWED` only when there is no `Failure` or
///   `STALE_FORWARD_BIAS` sentence and at least one rated `over` item can carry
///   a guideline override.
/// - `Basis::GUIDELINE` with expected `Rating::NOT_FOLLOWED`: accepts
///   `Rating::NOT_OK` only when at least one rated `over` item can carry a rule
///   override.
/// - Every other expected rating (`OK`, `UNCHECKED`, `UNLISTED`, ...) must
///   match `expected` exactly.
pub fn rating_matches(line: &Line, expected: Rating) -> bool {
    let actual = line.rating.as_known();
    if actual == Some(expected) {
        return true;
    }
    let family = line.family.as_known();
    let has_rated_over = line
        .items
        .iter()
        .any(|i| i.over && (family != Some(Family::VOLTAGES) || crate::voltages::rated(i)));
    if !has_rated_over {
        return false;
    }
    match (line.basis.as_known(), expected, actual) {
        (Some(Basis::GUIDELINE), Rating::NOT_FOLLOWED, Some(Rating::NOT_OK)) => true,
        (Some(Basis::RULE), Rating::NOT_OK, Some(Rating::NOT_FOLLOWED)) => {
            let has_failure = line
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_))));
            let has_stale_forward_bias = family == Some(Family::VOLTAGES)
                && line.sentences.iter().any(|s| {
                    matches!(
                        &s.of,
                        Some(Says::Note(note))
                            if note.kind.as_known() == Some(NoteKind::STALE_FORWARD_BIAS)
                    )
                });
            !has_failure && !has_stale_forward_bias
        }
        _ => false,
    }
}

/// What a line of `shape` is rated, where that alone decides it: Not OK of
/// a failing test's (Not followed of a guideline's), Unchecked of the
/// block's opt-out and of a declined estimate's, Unlisted of the report's
/// own reason, the PDK's, OK of nothing at risk; None of a measured line,
/// which its family rates.
pub fn rating_of(line: &Line, shape: Shape) -> Option<Rating> {
    let pdk_s = line
        .sentences
        .iter()
        .any(|s| matches!(&s.of, Some(Says::LeftOut(left)) if left.whose == Whose::PDK));
    match shape {
        Shape::Failing => Some(rated(line, Rating::NOT_OK)),
        Shape::OptedOut if pdk_s => Some(UNLISTED),
        Shape::OptedOut | Shape::Declined => Some(Rating::UNCHECKED),
        Shape::Absent => Some(Rating::OK),
        Shape::Measured => None,
    }
}

/// What is inconsistent in what a line of the four families accepts of the
/// exceptions file's entries (`accepted_problems`), every item carrying a
/// reason or a bound named by an acceptance on a line that neither fails
/// nor is opted out, whose judge's marks may carry an entry's reason that
/// no acceptance names.
pub(crate) fn acceptance_problems(line: &Line, accepting: &[&Item], say: &mut dyn FnMut(&str)) {
    let every = !matches!(shape(line), Shape::Failing | Shape::OptedOut);
    accepted_problems(line, accepting, every, say);
}

/// The inheritance sentences of a pool line (`Says::Inherited`), one per
/// direct child target contributing inherited findings, linking that child's
/// sign-off table where both reside in the same repository.
pub(crate) fn inherited_sentences(
    block: &Block,
    children: &[pool_inheritance::InheritedChildSummary],
) -> Vec<Sentence> {
    children
        .iter()
        .map(|child| {
            let inh = Inherited {
                target: child.target.clone(),
                instances: child.instances.clone(),
                count: child.count,
                table: crate::signoff::inherited_table_link(&block.label, &child.target),
                ..Inherited::default()
            };
            sentence(crate::signoff::inherited_words(&inh), inh)
        })
        .collect()
}

/// What is inconsistent in what a line of the pool accepts of the
/// exceptions file's entries: each acceptance the exceptions file's alone,
/// each item that it names one of `accepting` (excluding items accepted by
/// inheritance), the items that an entry accepts (of the electromigration and
/// the poly checks' lines, every item of the line), and each of them of that
/// name carrying its reason and bound; every inherited item named by an
/// inheritance sentence; and, where `every` is asked, each of `accepting`
/// that carries a non-inherited reason or bound named by an acceptance. Any
/// other acceptance is none that the family writes.
pub(crate) fn accepted_problems(
    line: &Line,
    accepting: &[&Item],
    every: bool,
    say: &mut dyn FnMut(&str),
) {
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
            let of: Vec<&&Item> = accepting
                .iter()
                .filter(|i| i.item == accepted.item && i.accepted_by != INHERITED)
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
    if accepting
        .iter()
        .any(|i| i.accepted_by == INHERITED && crate::accepts::accepting(line, i).is_none())
    {
        say("an inherited item is named by no inheritance sentence");
    }
    if every
        && accepting.iter().any(|i| {
            i.accepted_by != INHERITED
                && (!i.accepted_by.is_empty() || !i.accepted.is_empty() || i.at_most.is_some())
                && !named.contains(&i.item.as_str())
        })
    {
        say("an item's reason is named by no acceptance");
    }
}

/// What checked `line` before the purposes that the hazard loop adds after
/// it where its answer makes it a guideline (`lines::as_guideline`): its
/// "What checked it" without "; for <purposes>", or "" where that is all of
/// it, "For <purposes>" capitalized, the purposes those of its structure;
/// None where its words don't end so. Of every line of the pool's.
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

/// Whether `line`'s "What checked it" is `base`, then at most a guideline's
/// purposes, as the dispatcher adds them (`unpurposed`).
pub fn by_is(line: &Line, base: &str) -> bool {
    unpurposed(line).is_some_and(|head| head == base)
}

/// (Electromigration.rs has its own `estimate_problems`, of its line and the
/// poly checks', which holds no estimate's unit or taking, names Ledare's
/// first figure alone in a given note, and holds a note of an estimate that
/// every item meets; signoff.rs holds its own in its `problems`.) What is
/// inconsistent in what a line's rating rests on of the estimates
/// that its check held, and in its notes of them: each clause names an
/// estimate that it held, not declined, in its words, "<holds> against
/// <firmness>" or "<holds> against the block's own figure, in place of
/// Ledare's estimate" where the block gives its own, of its kind, and of a
/// Not OK line only an estimate that an item falls short of; and each note
/// of a declined or a given estimate its words (`declined`, `given`), the
/// figures that `given` names Ledare's and the block's of what the
/// estimate holds, in `unit` of its own; and each estimate's unit what the
/// family gives what it holds (`unit_of`, None of what it holds none of),
/// and its taking a known one, with a reason and the block's figures only
/// of an override, a reason of a decline.
pub fn estimate_problems(
    line: &Line,
    unit_of: &dyn Fn(&str) -> Option<&'static str>,
    say: &mut dyn FnMut(&str),
) {
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    let not_ok = matches!(
        line.rating.as_known(),
        Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
    );
    // Each estimate's own: what it holds of the line and its unit, the
    // family's, and what its taking admits, a reason and the block's
    // figures of an override's alone, a reason of a decline's.
    for held in &by.estimates {
        if unit_of(&held.holds) != Some(held.unit.as_str()) {
            say("an estimate's unit isn't what it holds'");
        }
        let fine = match held.taken.as_known() {
            Some(held_estimate::Taken::AS_LEDARES) => held.why.is_empty() && held.blocks.is_empty(),
            Some(held_estimate::Taken::DECLINED) => held.blocks.is_empty(),
            Some(held_estimate::Taken::OVERRIDDEN) => true,
            _ => false,
        };
        if !fine {
            say("an estimate's taking isn't its reason's and figures'");
        }
    }
    // Whether `clause` is `held`'s.
    let said = |clause: &Resting, held: &HeldEstimate| {
        let overridden = held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN);
        let (against, kind) = if overridden {
            (
                "against the block's own figure, in place of the PDK package's estimate"
                    .to_string(),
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
    // order, as a report may name one estimate twice (electromigration.rs's
    // `estimate_problems` matches them so).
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
        // Of one estimate's name twice, as a report may give it, either's.
        let says = |held: &HeldEstimate| {
            let (figure, taken) = figure_of(held);
            let said = match note.kind.as_known() {
                Some(estimate_note::Kind::DECLINED) => declined(&figure, &taken),
                Some(estimate_note::Kind::GIVEN) => {
                    let ledares: Vec<(&str, f64)> = held
                        .ledares
                        .iter()
                        .filter(|f| {
                            f.name.is_empty() || held.blocks.iter().any(|own| own.name == f.name)
                        })
                        .map(|f| (f.name.as_str(), f.value))
                        .collect();
                    given(&figure, &taken, &ledares, unit(&held.unit))
                }
                _ => Err(String::new()),
            };
            said.is_ok_and(|said| said.words == sentence.words)
        };
        if !named.iter().any(|held| says(held)) {
            say("a note isn't its estimate's");
        }
    }
}

/// The items of `items` that a check left out, each with why, grouped by
/// why in the order that each reason first comes, each group's items in
/// their order, as table.py groups them (`dict.setdefault`,
/// `dict.fromkeys`).
pub fn unchecked_groups<'a>(
    items: impl IntoIterator<Item = &'a Item>,
) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for item in items {
        if item.unchecked.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(why, _)| *why == item.unchecked) {
            Some((_, named)) => named.push(item.item.clone()),
            None => groups.push((item.unchecked.clone(), vec![item.item.clone()])),
        }
    }
    groups
}

/// The words of what a check left out, `what`, its items or its layers,
/// each as code, and why: "`R1` and `R2` unchecked: <why>", "`li`
/// unchecked: no source limits it" (table.py's "<what> unchecked: <why>").
pub(crate) fn unchecked_words(what: &[String], why: &str) -> String {
    let named: Vec<String> = what.iter().map(|item| code(item)).collect();
    format!("{} unchecked: {why}", and(&named))
}

/// The words of what a check left out over the activities, with why:
/// "Over the activity cycling, unchecked: <why>".
pub(crate) fn activities_words(activities: &[String], why: &str) -> String {
    let mut ignored = CheckedBy::default();
    format!(
        "Over {}, unchecked: {why}",
        hooks(&[], activities, &mut ignored)
    )
}

/// The sentences of `line` that say what its check left out, as its report
/// says it (`Whose::REPORT`).
pub fn report_left_out(line: &Line) -> Vec<(&Sentence, &LeftOut)> {
    line.sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::LeftOut(left)) if left.whose == Whose::REPORT => Some((s, left.as_ref())),
            _ => None,
        })
        .collect()
}

/// What checked `line`, its structure.
pub fn checked_by(line: &Line) -> CheckedBy {
    line.checked_by.as_option().cloned().unwrap_or_default()
}

/// What is inconsistent in a line of one of the four families, beside what
/// every line holds (gate.rs, `consistent`): each family's own
/// (`resistor_currents::problems`, `high_voltage_wells::problems`,
/// `hot_carriers::problems`, `diode_bias::problems`); none of a line of
/// another family.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = match line.family.as_known() {
        Some(Family::RESISTOR_CURRENTS) => crate::resistor_currents::problems(line),
        Some(Family::HIGH_VOLTAGE_WELLS) => crate::high_voltage_wells::problems(line),
        Some(Family::HOT_CARRIERS) => crate::hot_carriers::problems(line),
        Some(Family::DIODE_BIAS) => crate::diode_bias::problems(line),
        _ => Vec::new(),
    };
    if matches!(
        line.family.as_known(),
        Some(Family::RESISTOR_CURRENTS | Family::HOT_CARRIERS | Family::DIODE_BIAS)
    ) && judged(line)
        && line
            .items
            .iter()
            .any(|i| i.over && i.accepted_by.is_empty())
    {
        found.push("an item is over its figure and accepted by nothing, on a line that its test doesn't fail".to_string());
    }
    found
}

/// Whether `line`'s test judged its items and didn't fail it: no failure,
/// no opt-out of its check, nothing at risk counted absent. Of such a line
/// the resistor currents', the hot carriers' and the diode bias's tests
/// fail every finding over its figure that the exceptions file doesn't
/// accept (and the diode bias's every one), so none is over unaccepted.
fn judged(line: &Line) -> bool {
    line.checked_by
        .as_option()
        .is_none_or(|by| by.inventory.is_empty())
        && !line.sentences.iter().any(|s| match &s.of {
            Some(Says::Failure(_)) => true,
            Some(Says::LeftOut(left_out)) => left_out.what == [line.key.clone()],
            _ => false,
        })
}

#[cfg(test)]
#[path = "pool_shared_tests.rs"]
mod tests;

/// What the four families' tests build their inputs of, as table_test.py's
/// `_listed` and `_BLOCK` build them, and how they hold a line's structure
/// to its words.
#[cfg(test)]
pub(crate) mod testing {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use buffa::Message;
    use list_rust_proto::ledare::{
        CheckBasis, CheckEntry, PdkList, check_entry::Kind as CheckKind,
    };
    use listing::{Entry, Taken};
    use matching_config_rust_proto::ledare::MatchingConfig;
    use signoff_table_rust_proto::ledare::signoff::table::Line;
    use signoff_tool_rust_proto::ledare::SignoffToolConfig;

    use crate::arguments::{Block, Estimate};
    use crate::inputs::{Listed, ProcessInputs};

    /// Every check key whose listed shortfall marks a block unfinished across
    /// the test PDKs, derived from their `PdkList`s (`unfinishing_keys`).
    pub fn unfinishing_from_pdks() -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        for pdk in ["gf180mcuD", "sky130A"] {
            keys.extend(crate::inputs::unfinishing_keys(&pdk_list(pdk)));
        }
        keys
    }

    /// Every check key whose accepted shortfalls state a ratio to a PDK figure
    /// across the test PDKs, derived from their `PdkList`s (`figure_check_keys`).
    pub fn figure_checks_from_pdks() -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        for pdk in ["gf180mcuD", "sky130A"] {
            keys.extend(crate::inputs::figure_check_keys(&pdk_list(pdk)));
        }
        keys
    }

    /// What a block lists, `<check>|<item>|<at_most>|<why>`, and opts out
    /// of, `<check>|<why>` (`_listed`), with what it takes of the estimates.
    pub fn listed(known: &[&str], unchecked: &[&str], taken: Taken) -> Listed {
        let mut found = Listed {
            unfinishing: unfinishing_from_pdks(),
            figure_checks: figure_checks_from_pdks(),
            taken,
            ..Listed::default()
        };
        for line in known {
            let parts: Vec<&str> = line.splitn(4, '|').collect();
            let [check, item, at_most, why] = parts[..] else {
                panic!("{line}");
            };
            let entry = Entry {
                why: why.to_string(),
                at_most: (!at_most.is_empty()).then(|| at_most.parse().expect("a float")),
            };
            let mut entries = found.listed_entries.get(check).cloned().unwrap_or_default();
            entries.set(item, entry);
            found.listed_entries.set(check, entries);
        }
        for line in unchecked {
            let (check, why) = line.split_once('|').expect("<check>|<why>");
            found.listed_unchecked.set(check, why.to_string());
        }
        found
    }

    /// An estimate that the block overrides: its name, why, and its own
    /// figures by name.
    pub type Override<'a> = (&'a str, &'a str, &'a [(&'a str, f64)]);

    /// What the block takes: its declines, `<estimate>|<why>`, and its own
    /// figures, `(<estimate>, <why>, [(<figure>, <value>)])`.
    pub fn taking(declined: &[&str], overridden: &[Override<'_>]) -> Taken {
        let mut taken = Taken::default();
        for decline in declined {
            let (name, why) = decline.split_once('|').expect("a decline");
            taken.declined.set(name, why.to_string());
        }
        for &(name, why, figures) in overridden {
            taken.overridden.set(name, why.to_string());
            let mut given = listing::Dict::new();
            for &(figure, value) in figures {
                given.set(figure, value);
            }
            taken.figures.set(name, given);
        }
        taken
    }

    /// The toy block (`_BLOCK`), with the estimates of the hot carrier
    /// check's reader and of the voltage check's, which the diode bias
    /// check's line reads, as the build's arguments give sky130A's and
    /// gf180mcuD's.
    pub fn block() -> Block {
        let estimate = |name: &str, pdks: &[&str], answers: &str, unit: &str| Estimate {
            name: name.into(),
            pdks: pdks.iter().map(|s| s.to_string()).collect(),
            answers: answers.into(),
            unit: unit.into(),
        };
        Block {
            label: "//blocks/toy:toy".into(),
            estimates: vec![
                estimate("estimated_forward_bias", &["gf180mcuD"], "voltages", "V"),
                estimate(
                    "estimated_hot_carriers",
                    &["gf180mcuD", "sky130A"],
                    "hot_carriers",
                    "of the most V_DS",
                ),
                estimate(
                    "estimated_hot_carriers_current",
                    &["gf180mcuD", "sky130A"],
                    "hot_carriers",
                    "nA a square",
                ),
            ],
            readers: vec![
                ("hot_carriers".into(), vec!["hot_carriers".into()]),
                ("voltages".into(), vec!["voltages".into()]),
            ],
            ..Block::default()
        }
    }

    /// The file of the runfiles that the environment's `variable` names,
    /// decoded as a `T`.
    pub fn read<T: Message + Default>(variable: &str) -> T {
        let rlocation = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} set"));
        let path: PathBuf = runfiles::Runfiles::create()
            .expect("the test's runfiles")
            .rlocation(&rlocation)
            .expect("in the runfiles");
        build_decode::decode::<T>(&std::fs::read(path).expect("read")).expect("decoded")
    }

    /// The prefix of `pdk`'s variables in the test's environment.
    fn prefix(pdk: &str) -> &'static str {
        match pdk {
            "gf180mcuD" => "GF180MCUD",
            _ => "SKY130A",
        }
    }

    /// `pdk`'s compiled list.
    pub fn pdk_list(pdk: &str) -> PdkList {
        read(&format!("{}_LIST", prefix(pdk)))
    }

    /// `pdk`'s sign-off tool's configuration, filled, as its run reads it.
    pub fn signoff_tool(pdk: &str) -> SignoffToolConfig {
        read(&format!("{}_SIGNOFF_TOOL", prefix(pdk)))
    }

    /// The reason of the sign-off tool's own answer of `key`, where it answers
    /// it unchecked whole.
    pub fn signoff_unchecked(config: &SignoffToolConfig, key: &str) -> Option<String> {
        use signoff_rust_proto::ledare as s;
        macro_rules! of {
            ($field:ident, $module:ident) => {
                match &config.$field.answer {
                    Some(s::$module::Answer::Unchecked(u)) => Some(u.reason.clone()),
                    _ => None,
                }
            };
        }
        match key {
            "well_bias" => of!(well_bias, well_bias),
            "tap_contacts" => of!(tap_contacts, tap_contacts),
            "contact_coverage" => of!(contact_coverage, contact_coverage),
            "redundant_cuts" => of!(redundant_cuts, redundant_cuts),
            "device_sizes" => of!(device_sizes, device_sizes),
            "mos_capacitor_area" => of!(mos_capacitor_area, mos_capacitor_area),
            "speed_critical_fanout" => of!(speed_critical_fanout, speed_critical_fanout),
            "butted_taps" => of!(butted_taps, butted_taps),
            "guard_rings" => of!(guard_rings, guard_rings),
            "routing_over_resistors" => of!(routing_over_resistors, routing_over_resistors),
            "u_shaped_diffusion" => of!(u_shaped_diffusion, u_shaped_diffusion),
            "source_tap_distance" => of!(source_tap_distance, source_tap_distance),
            _ => None,
        }
    }

    /// The inputs of `pdk` with the configurations that its lines quote, of
    /// its build: the sign-off tool's, filled, the DRC tool's judge
    /// configuration, the electromigration tool's limits and the matching
    /// figures, filled.
    pub fn configured(pdk: &str, inputs: ProcessInputs) -> ProcessInputs {
        let matching: MatchingConfig = read(&format!("{}_MATCHING", prefix(pdk)));
        ProcessInputs {
            signoff_tool: signoff_tool(pdk),
            drc_judge: read(&format!("{}_DRC_JUDGE", prefix(pdk))),
            electromigration: read(&format!("{}_ELECTROMIGRATION", prefix(pdk))),
            matching: matching.matching.as_option().cloned().unwrap_or_default(),
            ..inputs
        }
    }

    /// The entry of `key` of `pdk`'s list.
    pub fn entry(pdk: &str, key: &str) -> CheckEntry {
        pdk_list(pdk)
            .checks
            .into_iter()
            .find(|entry| entry.key == key)
            .unwrap_or_else(|| panic!("{pdk} lists {key}"))
    }

    /// Whether `pdk` lists `key` as unimplemented.
    pub fn unimplemented(pdk: &str, key: &str) -> bool {
        matches!(entry(pdk, key).kind, Some(CheckKind::Unimplemented(_)))
    }

    /// `hazard`'s line as the hazard loop takes it (table.py's `lines`): a
    /// guideline's basis and purposes, and its Not OK Not followed.
    pub fn as_listed(pdk: &str, hazard: &str, line: Line) -> Line {
        let check_entry = entry(pdk, hazard);
        let guideline = check_entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE);
        let line = if guideline {
            crate::lines::as_guideline(&check_entry, &signoff_tool(pdk), line)
                .expect("a guideline's")
        } else {
            line
        };
        crate::lines::Slot::line_for(line, Some(&check_entry), true)
            .listed()
            .cloned()
            .expect("listed")
    }

    /// Each mutation of a composed line's structure that leaves its words is
    /// a problem of `problems`, named by `problem`; the line as composed
    /// none.
    pub fn caught(line: &Line, problem: &str, mutate: impl Fn(&mut Line)) {
        assert_eq!(super::problems(line), Vec::<String>::new(), "{line:?}");
        let mut changed = line.clone();
        mutate(&mut changed);
        let words = (&changed.check, &changed.by, &changed.result);
        assert_eq!(words, (&line.check, &line.by, &line.result), "{problem}");
        let found = super::problems(&changed);
        assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
    }
}
