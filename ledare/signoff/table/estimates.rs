// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a line says of Ledare's estimates of a check's figures, as table.py
//! writes it (proposals/done/estimates.md, "The sign-off table"): what
//! checked it by an estimate (`_estimate`), what the block takes of the
//! estimates that a reader reads (`_taken`), what its rating rests on
//! (`_against`, `_rests_on`), and its sentences of an estimate that every
//! item meets, that the block declines or that it gives its own figure for
//! (`_meeting`, `_declined`, `_given`).

use std::collections::HashSet;

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use ledare_literals::quoted;
use list_rust_proto::ledare::EstimateFills;
use listing::{Dict, Taken};
use pool_reading::{estimate_firmness, first_upper};
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    EstimateNote, Figure, HeldEstimate, Rating, Resting, Sentence, estimate_note, held_estimate,
    resting,
};

use crate::arguments::Block;
use crate::inputs::Listed;
use crate::words::{and, sentence, strip};

#[cfg(test)]
#[path = "estimates_tests.rs"]
mod tests;

/// What checked a line by the PDK package's estimate, "the PDK package's
/// rough estimate, from another PDK's rule, GF180MCU's LU.9 and LU.10, as
/// SkyWater's latch-up rules are under NDA" (`_estimate`).
pub fn estimate(found: &EstimatedFigure) -> String {
    format!(
        "{}, from {}, {}, as {}",
        estimate_firmness(&found.firmness),
        found.basis,
        found.source,
        found.missing
    )
}

/// The estimate that a line's check held, `found`, as what checked it
/// keeps it: what it holds of the line, `holds` ("V_GB", "" for the whole
/// line), its words, and what the block takes of it, with why and the
/// block's own figures in its place. Ledare's figures, their unit and
/// whether an item falls short are the family's to fill.
pub fn held(found: &EstimatedFigure, holds: &str, taken: &Taken) -> HeldEstimate {
    let name = found.estimate.as_str();
    let (kind, why) = if let Some(why) = taken.declined.get(name) {
        (held_estimate::Taken::DECLINED, why.clone())
    } else if let Some(why) = taken.overridden.get(name) {
        (held_estimate::Taken::OVERRIDDEN, why.clone())
    } else {
        (held_estimate::Taken::AS_LEDARES, String::new())
    };
    let blocks = match (kind, taken.figures.get(name)) {
        (held_estimate::Taken::OVERRIDDEN, Some(figures)) => figures
            .items
            .iter()
            .map(|(figure, value)| Figure {
                name: figure.clone(),
                value: *value,
                ..Figure::default()
            })
            .collect(),
        _ => Vec::new(),
    };
    HeldEstimate {
        estimate: found.estimate.clone(),
        holds: holds.to_string(),
        firmness: estimate_firmness(&found.firmness).to_string(),
        basis: found.basis.clone(),
        source: found.source.clone(),
        missing: found.missing.clone(),
        taken: kind.into(),
        why,
        blocks,
        ..HeldEstimate::default()
    }
}

/// The estimate that a line's check held, `held`, as the words that name
/// it read it, and what the block takes of it (`taken_of_held`): what `held`
/// made, read back but for `EstimatedFigure.held`, which `held` doesn't
/// keep, of the gates that say a line's words again of its structure.
pub(crate) fn figure_of(held: &HeldEstimate) -> (EstimatedFigure, Taken) {
    let found = EstimatedFigure {
        estimate: held.estimate.clone(),
        firmness: held.firmness.clone(),
        basis: held.basis.clone(),
        source: held.source.clone(),
        missing: held.missing.clone(),
        ..EstimatedFigure::default()
    };
    (found, taken_of_held(held))
}

/// What the block takes of the estimate that a line's check held, `held`,
/// as `HeldEstimate` keeps it: its decline, with why, or its override, with
/// why and its own figures by name; nothing of Ledare's taken as it is.
pub(crate) fn taken_of_held(held: &HeldEstimate) -> Taken {
    let mut taken = Taken::default();
    let name = held.estimate.as_str();
    match held.taken.as_known() {
        Some(held_estimate::Taken::DECLINED) => {
            taken.declined.set(name, held.why.clone());
        }
        Some(held_estimate::Taken::OVERRIDDEN) => {
            taken.overridden.set(name, held.why.clone());
            let mut figures = Dict::new();
            for figure in &held.blocks {
                figures.set(&figure.name, figure.value);
            }
            taken.figures.set(name, figures);
        }
        _ => {}
    }
    taken
}

/// What the block takes of the estimates that `reader` reads on `pdk`,
/// of `hazard`'s answer alone where it is given, as the test of the check
/// on `pdk` gets it (`_taken`): a block's decline holds on every PDK that
/// has the estimate, so that one of another PDK's estimate reaches none of
/// this PDK's lines.
pub fn taken(listed: &Listed, block: &Block, reader: &str, pdk: &str, hazard: &str) -> Taken {
    if !listed.estimate_entries.is_empty() {
        let names: HashSet<String> = listed
            .estimate_entries
            .iter()
            .filter(|e| e.fills.as_known() == Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF))
            .filter(|e| {
                if !hazard.is_empty() {
                    e.answers == hazard || e.readers.iter().any(|r| r == hazard)
                } else {
                    e.readers.iter().any(|r| r == reader) || e.answers == reader
                }
            })
            .map(|e| e.name.clone())
            .collect();
        return listed.taken.of(&names);
    }
    let names: HashSet<String> = block
        .read_by(reader)
        .into_iter()
        .filter(|estimate| estimate.pdks.iter().any(|p| p == pdk))
        .filter(|estimate| hazard.is_empty() || estimate.answers == hazard)
        .map(|estimate| estimate.name.clone())
        .collect();
    listed.taken.of(&names)
}

/// What a line's rating rests on of an estimate that its check held,
/// which follows the rating: "against Ledare's rough estimate", or, where
/// the block gives its own figure, "against the block's own figure, in
/// place of Ledare's estimate"; "" where the block declines it, whose line
/// says so in its result, or where the check held nothing to it
/// (`_against`).
pub fn against(found: &EstimatedFigure, taken: &Taken) -> String {
    let name = found.estimate.as_str();
    if taken.declined.contains(name) || found.held == 0 {
        return String::new();
    }
    if taken.overridden.contains(name) {
        return "against the block's own figure, in place of the PDK package's estimate"
            .to_string();
    }
    format!("against {}", estimate_firmness(&found.firmness))
}

/// What a line rated `rating` rests on of the estimates that its check
/// held, `held`, each after what it holds ("V_GB", or "" where it holds the
/// whole line), "; " between them (`_rests_on`): of a line that isn't Not
/// OK, each that held an item; of a Not OK one, only those of which an
/// item falls short, `short`, by their names. A guideline's line is Not OK
/// here, as table.py's is until `lines` makes it Not followed. Its words,
/// `Line.resting`, and its clauses, `Line.rests_on`.
pub fn rests_on(
    held: &[(&str, &EstimatedFigure)],
    taken: &Taken,
    rating: Rating,
    short: &[&str],
) -> (String, Vec<Resting>) {
    let mut clauses = Vec::new();
    for &(what, found) in held {
        let words = against(found, taken);
        if words.is_empty() || (rating == Rating::NOT_OK && !short.contains(&&*found.estimate)) {
            continue;
        }
        let kind = if taken.overridden.contains(&found.estimate) {
            resting::Kind::AGAINST_OWN_FIGURE
        } else {
            resting::Kind::AGAINST_ESTIMATE
        };
        clauses.push(Resting {
            words: strip(&format!("{what} {words}")).to_string(),
            kind: kind.into(),
            holds: what.to_string(),
            estimate: found.estimate.clone(),
            ..Resting::default()
        });
    }
    let words = clauses
        .iter()
        .map(|clause| clause.words.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    (words, clauses)
}

/// A note of `found`, an estimate, of `kind`.
fn noted(found: &EstimatedFigure, kind: estimate_note::Kind) -> EstimateNote {
    EstimateNote {
        estimate: found.estimate.clone(),
        kind: kind.into(),
        ..EstimateNote::default()
    }
}

/// What an estimate held on a line that is Not OK for something else,
/// every one of its `items` meeting it: "`V_GB` by Ledare's rough
/// estimate, which every item that it holds meets" (`_meeting`; `items`
/// is "item" where table.py's caller gives none).
pub fn meeting(found: &EstimatedFigure, what: &str, items: &str) -> Sentence {
    sentence(
        format!(
            "{what} by {}, which every {items} that it holds meets",
            estimate_firmness(&found.firmness)
        ),
        noted(found, estimate_note::Kind::MET),
    )
}

/// Python's KeyError of `key`, as its words name it.
fn key_error(key: &str) -> String {
    quoted(key)
}

/// That the block declines the estimate, with its reason, "Ledare's rough
/// estimate declined, as its exceptions file lists: <why>" (`_declined`).
/// Refused, in Python's words, where the block doesn't decline it, or its
/// firmness is empty.
pub fn declined(found: &EstimatedFigure, taken: &Taken) -> Result<Sentence, String> {
    let name = found.estimate.as_str();
    let why = taken.declined.get(name).ok_or_else(|| key_error(name))?;
    if found.firmness.is_empty() {
        return Err("string index out of range".to_string());
    }
    Ok(sentence(
        format!(
            "{} declined, as its exceptions file lists: {why}",
            first_upper(estimate_firmness(&found.firmness))
        ),
        noted(found, estimate_note::Kind::DECLINED),
    ))
}

/// Figures in words, each in `unit` and for its name where it has one,
/// in their names' order: "2 % for M1 and 3 % for M2", "0.5".
fn figures<'a>(found: impl IntoIterator<Item = (&'a str, f64)>, unit: &str) -> String {
    let mut found: Vec<(&str, f64)> = found.into_iter().collect();
    found.sort_by(|a, b| a.0.cmp(b.0));
    let words: Vec<String> = found
        .into_iter()
        .map(|(figure, value)| {
            let mut words = strip(&format!("{} {unit}", format_g(value))).to_string();
            if !figure.is_empty() {
                words = format!("{words} for {figure}");
            }
            words
        })
        .collect();
    and(&words)
}

/// The block's own figures in place of the estimate's, `estimated`, by the
/// figure's name, "" of an estimate of one, against them, with why: "Its
/// exceptions file gives 2 % in place of Ledare's rough estimate, 3 %: <why>"
/// (`_given`). Refused, in Python's words, where the block gives no
/// figures or no reason for it.
pub fn given(
    found: &EstimatedFigure,
    taken: &Taken,
    estimated: &[(&str, f64)],
    unit: &str,
) -> Result<Sentence, String> {
    let name = found.estimate.as_str();
    let own = taken.figures.get(name).ok_or_else(|| key_error(name))?;
    let own = figures(
        own.items
            .iter()
            .map(|(figure, value)| (figure.as_str(), *value)),
        unit,
    );
    let estimate = figures(estimated.iter().copied(), unit);
    let why = taken.overridden.get(name).ok_or_else(|| key_error(name))?;
    Ok(sentence(
        format!(
            "Its exceptions file gives {own} in place of {}, {estimate}: {why}",
            estimate_firmness(&found.firmness)
        ),
        noted(found, estimate_note::Kind::GIVEN),
    ))
}
