//! What the lines of four checks of the electromigration check's pool
//! share (proposals/signoff_table_in_rust.md, MR 12): the resistor
//! currents and their guideline (resistor_currents.rs), the high-voltage
//! wells (high_voltage_wells.rs), the hot carriers (hot_carriers.rs) and
//! the diode bias (diode_bias.rs). What the block lists, as their judges
//! take it, their words, and the structure checks that their `problems`
//! make alike: what kind of line it is, its acceptances' items, what
//! follows "What checked it", the estimates' clauses and notes, and the
//! sentences of what a check left out; and `problems`, which gate.rs's
//! `consistent` calls of every line of the four families.

use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Bytes, Dict, Taken};
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, CheckedBy, Family, HeldEstimate, Item, LeftOut, Line, Place, Rating, Resting, Sentence,
    estimate_note, held_estimate, left_out::Whose, resting, sentence::Of as Says,
};

use crate::accepts::KNOWN_VIOLATION;
use crate::estimates::{declined, given};
use crate::inputs::Listed;
use crate::words::{UNLISTED, and, capitalize, code, strip, unit};

/// The block's entries of `check`, as a judge of the pool takes them
/// (`known` of resistor_currents_reading.py's and the others' `judge`):
/// each item's name and why, and its pin, in the listing's order.
pub fn known(listed: &Listed, check: &str) -> Vec<(Bytes, pool_reading::Listed)> {
    listed
        .entries(check)
        .items
        .into_iter()
        .map(|(item, entry)| {
            (
                item,
                pool_reading::Listed {
                    why: entry.why.into_bytes(),
                    at_most: entry.at_most,
                },
            )
        })
        .collect()
}

/// A judge's words, the code points of a str, as the binding gives them
/// back: every str that the table gives a judge is UTF-8, so its words
/// are.
pub fn text(code_points: &[u8]) -> String {
    String::from_utf8_lossy(code_points).into_owned()
}

/// Each of a judge's problems' words (`text`).
pub fn texts(problems: &[Bytes]) -> Vec<String> {
    problems.iter().map(|p| text(p)).collect()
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
/// equal ones, as table.py's set of them keeps it.
pub fn limits_at<'a>(held: impl IntoIterator<Item = (&'a str, f64)>, items: &[String]) -> Vec<f64> {
    let mut limits: Vec<f64> = Vec::new();
    for (item, limit) in held {
        if items.iter().any(|i| i == item) && !limits.contains(&limit) {
            limits.push(limit);
        }
    }
    limits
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

/// Whether two bounds are alike, by their bits (a copy of signoff.rs's and
/// electromigration.rs's `same_bound`, which MR 14 is to share), as the
/// listing's reading
/// gives an entry's one float to its acceptance and its items alike.
pub fn same_bound(a: Option<f64>, b: Option<f64>) -> bool {
    a.map(f64::to_bits) == b.map(f64::to_bits)
}

/// (Electromigration.rs has its own `acceptance_problems`, which MR 14 is
/// to share.) What is inconsistent in what a line accepts of the exceptions
/// file's entries: each item that an acceptance names is one of
/// `accepting`, the items that an entry accepts, and each of them of that
/// name carries its reason and bound; and, of a line that neither fails nor
/// is opted out, whose judge's marks may carry an entry's reason that no
/// acceptance names, each of them that carries a reason or a bound is named
/// by an acceptance, as electromigration.rs's `acceptance_problems` holds
/// them. Any other acceptance is none that the family writes.
pub fn acceptance_problems(line: &Line, accepting: &[&Item], say: &mut dyn FnMut(&str)) {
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
    if !matches!(shape(line), Shape::Failing | Shape::OptedOut)
        && accepting.iter().any(|i| {
            (!i.accepted_by.is_empty() || !i.accepted.is_empty() || i.at_most.is_some())
                && !named.contains(&i.item.as_str())
        })
    {
        say("an item's reason is named by no acceptance");
    }
}

/// What checked `line` before the purposes that the dispatcher adds after
/// it where its answer makes it a guideline (`as_guideline`): its "What
/// checked it" without "; for <purposes>", or "" where that is all of it,
/// "For <purposes>" capitalized, the purposes those of its structure; None
/// where its words don't end so. (A copy of electromigration.rs's
/// `unpurposed`, which MR 14 is to share.)
pub fn unpurposed(line: &Line) -> Option<String> {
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

/// The estimate that a line's check held, `held`, as the words that name
/// it read it, and what the block takes of it, as `HeldEstimate` keeps it
/// (a copy of signoff.rs's and electromigration.rs's `figure_of`, which MR
/// 14 is to share).
pub fn figure_of(held: &HeldEstimate) -> (EstimatedFigure, Taken) {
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

/// (Electromigration.rs has its own `estimate_problems`, and signoff.rs its
/// part of `problems`, which MR 14 is to share.) What is inconsistent in what
/// a line's rating rests on of the estimates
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

/// (A copy of electromigration.rs's `unchecked_words`, which MR 14 is to
/// share.) The words of what a check left out of its items `what`, each as
/// code,
/// for `why`: "`R1` and `R2` unchecked: <why>".
pub fn unchecked_words(what: &[String], why: &str) -> String {
    let named: Vec<String> = what.iter().map(|item| code(item)).collect();
    format!("{} unchecked: {why}", and(&named))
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
    use listing::{Entry, Taken};
    use signoff_rust_proto::ledare::Signoff;
    use signoff_table_rust_proto::ledare::signoff::table::Line;

    use crate::arguments::{Block, Estimate};
    use crate::inputs::Listed;

    /// The checks whose listed shortfall marks the block unfinished
    /// (`_UNFINISHING`).
    const UNFINISHING: [&str; 4] = ["antenna", "drc", "postlayout", "tap_distance"];

    /// What a block lists, `<check>|<item>|<at_most>|<why>`, and opts out
    /// of, `<check>|<why>` (`_listed`), with what it takes of the estimates.
    pub fn listed(known: &[&str], unchecked: &[&str], taken: Taken) -> Listed {
        let mut found = Listed {
            unfinishing: UNFINISHING
                .iter()
                .map(|s| s.to_string())
                .collect::<BTreeSet<_>>(),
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
            let mut entries = found
                .listed_entries
                .get(check.as_bytes())
                .cloned()
                .unwrap_or_default();
            entries.set(item.as_bytes(), entry);
            found.listed_entries.set(check.as_bytes(), entries);
        }
        for line in unchecked {
            let (check, why) = line.split_once('|').expect("<check>|<why>");
            found
                .listed_unchecked
                .set(check.as_bytes(), why.to_string());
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
            taken.declined.set(name.as_bytes(), why.as_bytes().to_vec());
        }
        for &(name, why, figures) in overridden {
            taken
                .overridden
                .set(name.as_bytes(), why.as_bytes().to_vec());
            let mut given = listing::Dict::new();
            for &(figure, value) in figures {
                given.set(figure.as_bytes(), value);
            }
            taken.figures.set(name.as_bytes(), given);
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

    /// A PDK's answers of the table's set, its catalogue's bytes.
    pub fn catalogue_bytes(pdk: &str) -> Vec<u8> {
        let variable = match pdk {
            "gf180mcuD" => "GF180MCUD_ANSWERS",
            _ => "SKY130A_ANSWERS",
        };
        let rlocation = std::env::var(variable).expect("set");
        let path: PathBuf = runfiles::Runfiles::create()
            .expect("the test's runfiles")
            .rlocation(&rlocation)
            .expect("in the runfiles");
        let filled = signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
            &std::fs::read(path).expect("read"),
        )
        .expect("decoded");
        filled
            .answers
            .as_option()
            .cloned()
            .expect("a catalogue")
            .encode_to_vec()
    }

    /// A PDK's answers of the table's set.
    pub fn answers(pdk: &str) -> Signoff {
        Signoff::decode_from_slice(&catalogue_bytes(pdk)).expect("decoded")
    }

    /// A hazard's answer on `pdk`: how it answers, its source and whether it
    /// is a guideline.
    pub fn answer(pdk: &str, hazard: &str) -> (String, String, bool) {
        let catalogue = catalogue::read(&catalogue_bytes(pdk)).expect("a catalogue");
        let (_, found) = catalogue::hazards(&catalogue)
            .into_iter()
            .find(|(name, _)| *name == hazard)
            .expect("a hazard");
        let found = found.expect("answered");
        let (source, guideline) = catalogue::source_of(&found);
        let how = found
            .member
            .map(|m| m.name().to_string())
            .unwrap_or_default();
        (how, source.to_string(), guideline)
    }

    /// `hazard`'s line as the hazard loop takes it (table.py's `lines`): a
    /// guideline's basis and purposes, and its Not OK Not followed.
    pub fn as_listed(pdk: &str, hazard: &str, line: Line) -> Line {
        let line = if answer(pdk, hazard).2 {
            crate::lines::as_guideline(hazard, &answers(pdk), line).expect("a guideline's")
        } else {
            line
        };
        crate::lines::Slot::line(line)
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
