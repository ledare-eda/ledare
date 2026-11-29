// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How the search judges, combines and prunes candidates
//! (proposals/done/stick_blocks.md, step 6b; decisions/routing.md, "The
//! search for a better track order proposes, the designer accepts, ...").
//!
//! A candidate is a sequence of track edits, which every variant's strict
//! draw judges by its area: one text serves every variant, so a candidate
//! from one variant's freed solve is judged in all of them. The variants
//! that count toward "better" are every variant, the compromise, or those
//! of one PDK (`--for`), where every other must still lower and pass
//! `finish` but needn't improve.
//!
//! - A candidate that passes everywhere and is no worse in any counted
//!   variant, and better in one, is **better everywhere**; one better in
//!   some counted variant and worse in another a **trade-off**.
//! - With `--allow-loss=p`, one worse in some counted variant by at most p
//!   per cent of its strict area is admitted where it gains **in total**:
//!   the mean of the counted variants' changes, each in per cent of the
//!   variant's own strict area, is below zero, so that a small variant's
//!   loss weighs as a large one's.
//! - The admitted candidates are **combined**, the best first by that mean:
//!   the best of the prefixes of that order, and then each candidate whose
//!   edits, after the combination's, still apply and make its strict draws
//!   better, the best first, round by round.
//! - The combination is **pruned**: each edit whose removal makes no
//!   counted variant worse is dropped, so the proposal is as small as its
//!   gain allows.
//!
//! None of it is an optimum across the variants: it is a heuristic over the
//! candidates tried, as the report says.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::Edit;

/// A draw's results, by each variant's label: its area in nm², or `None`
/// where it failed.
pub type Results = BTreeMap<String, Option<i64>>;

/// Which variants count toward "better", and the loss admitted.
#[derive(Clone, Debug, PartialEq)]
pub struct Counting {
    /// The counted variants' labels: all of them, or one PDK's.
    pub counted: BTreeSet<String>,
    /// `--allow-loss`, in per cent of a variant's strict area.
    pub allow_loss: Option<f64>,
}

/// How a candidate fares against a base, the diagram's strict draws or the
/// combination so far.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// It passes everywhere, no counted variant is worse, and one is
    /// better.
    Better,
    /// Some counted variant is better and another worse.
    TradeOff,
    /// Worse in some counted variant, within `--allow-loss`, and better in
    /// total.
    AdmittedLoss,
    /// No counted variant is better.
    NoGain,
    /// It fails in the variant of this label, or gives no result there.
    Fails(String),
}

impl Verdict {
    /// Whether the search combines a candidate of this verdict.
    pub fn admitted(&self) -> bool {
        matches!(self, Verdict::Better | Verdict::AdmittedLoss)
    }
}

/// Each counted variant's change from `base` to `results`, in per cent of
/// its area in `base`; or the label of a variant that fails in either, or
/// that either lacks, every variant's, counted or not.
fn changes(
    base: &Results,
    results: &Results,
    counting: &Counting,
) -> Result<BTreeMap<String, f64>, String> {
    let mut found = BTreeMap::new();
    for (variant, area) in base {
        let (Some(before), Some(Some(after))) = (area, results.get(variant)) else {
            return Err(variant.clone());
        };
        if counting.counted.contains(variant) {
            found.insert(
                variant.clone(),
                (after - before) as f64 / *before as f64 * 100.0,
            );
        }
    }
    Ok(found)
}

/// The mean of the counted variants' changes from `base`, in per cent: the
/// candidate's gain in total, below zero where it gains; `None` where it
/// fails somewhere.
pub fn mean_change(base: &Results, results: &Results, counting: &Counting) -> Option<f64> {
    let changes = changes(base, results, counting).ok()?;
    if changes.is_empty() {
        return Some(0.0);
    }
    Some(changes.values().sum::<f64>() / changes.len() as f64)
}

/// How `results` fare against `base` (the module's rules).
pub fn judge(base: &Results, results: &Results, counting: &Counting) -> Verdict {
    let changes = match changes(base, results, counting) {
        Ok(changes) => changes,
        Err(variant) => return Verdict::Fails(variant),
    };
    let better = changes.values().any(|&c| c < 0.0);
    let worse = changes.values().any(|&c| c > 0.0);
    if better && !worse {
        return Verdict::Better;
    }
    if let Some(allowed) = counting.allow_loss {
        let mean = changes.values().sum::<f64>() / changes.len().max(1) as f64;
        if better && mean < 0.0 && changes.values().all(|&c| c <= allowed) {
            return Verdict::AdmittedLoss;
        }
    }
    if better {
        Verdict::TradeOff
    } else {
        Verdict::NoGain
    }
}

/// Whether `results` make no counted variant worse than `base` and pass
/// everywhere, as pruning asks of an edit's removal.
fn no_worse(base: &Results, results: &Results, counting: &Counting) -> bool {
    changes(base, results, counting).is_ok_and(|changes| changes.values().all(|&c| c <= 0.0))
}

/// The strict draws of a batch of edit sequences, each in every variant:
/// each one's results, or `None` where `stick_frontend::edit` refuses it.
pub type Confirm<'a> = dyn FnMut(&[Vec<Edit>]) -> Vec<Option<Results>> + 'a;

/// A combination of candidates: its edits, its results, and the candidates
/// that it combines, by their places in what [`combine`] was given.
#[derive(Clone, Debug, PartialEq)]
pub struct Combined {
    /// Its edits, in order.
    pub edits: Vec<Edit>,
    /// Its strict draws.
    pub results: Results,
    /// The candidates combined.
    pub combined: Vec<usize>,
}

/// The admitted `candidates`, each its edits and results, combined (the
/// module's rules), against `base`; `None` where none is admitted.
///
/// Each confirmation is a round of strict draws in every variant, so the
/// rounds are few, each of many draws at once: first every prefix of the
/// admitted candidates, the best first by their mean change, the best of
/// those that are admitted against `base` kept, the shortest of equals; then,
/// round by round, each candidate not yet in it after it, the best of those
/// that make the mean change against `base` strictly better and are
/// admitted against the combination and against `base` kept, until none
/// is.
pub fn combine(
    base: &Results,
    counting: &Counting,
    candidates: &[(Vec<Edit>, Results)],
    confirm: &mut Confirm,
) -> Option<Combined> {
    let mut admitted: Vec<(f64, usize)> = candidates
        .iter()
        .enumerate()
        .filter(|(_, (_, results))| judge(base, results, counting).admitted())
        .filter_map(|(i, (_, results))| Some((mean_change(base, results, counting)?, i)))
        .collect();
    admitted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let order: Vec<usize> = admitted.iter().map(|&(_, i)| i).collect();
    let (&first, _) = order.split_first()?;
    let joined = |taken: &[usize]| -> Vec<Edit> {
        taken
            .iter()
            .flat_map(|&i| candidates[i].0.iter().cloned())
            .collect()
    };
    // The best of `tried`, each its candidates and results, by its mean
    // change against `base`, the first of equals.
    let best = |tried: Vec<(Vec<usize>, Results)>| -> Option<(Vec<usize>, Results)> {
        tried
            .into_iter()
            .filter_map(|(taken, results)| {
                Some((mean_change(base, &results, counting)?, taken, results))
            })
            .fold(
                None,
                |kept: Option<(f64, Vec<usize>, Results)>, next| match kept {
                    Some(k) if k.0 <= next.0 => Some(k),
                    _ => Some(next),
                },
            )
            .map(|(_, taken, results)| (taken, results))
    };
    let mut current = Combined {
        edits: candidates[first].0.clone(),
        results: candidates[first].1.clone(),
        combined: vec![first],
    };
    if order.len() > 1 {
        let prefixes: Vec<Vec<usize>> = (2..=order.len()).map(|k| order[..k].to_vec()).collect();
        let tried = confirm(&prefixes.iter().map(|p| joined(p)).collect::<Vec<_>>());
        let mut kept = vec![(vec![first], candidates[first].1.clone())];
        for (prefix, results) in prefixes.into_iter().zip(tried) {
            if let Some(results) = results
                && judge(base, &results, counting).admitted()
            {
                kept.push((prefix, results));
            }
        }
        if let Some((taken, results)) = best(kept) {
            current = Combined {
                edits: joined(&taken),
                results,
                combined: taken,
            };
        }
    }
    loop {
        let rest: Vec<usize> = order
            .iter()
            .copied()
            .filter(|i| !current.combined.contains(i))
            .collect();
        if rest.is_empty() {
            break;
        }
        let trying: Vec<Vec<usize>> = rest
            .iter()
            .map(|&i| {
                let mut taken = current.combined.clone();
                taken.push(i);
                taken
            })
            .collect();
        let tried = confirm(&trying.iter().map(|t| joined(t)).collect::<Vec<_>>());
        // Measured against `base`, whose areas rank every candidate: against
        // the combination's, the per cents' denominators would change, and a
        // loss within `--allow-loss` could worsen the mean that ranks them.
        let now = mean_change(base, &current.results, counting);
        let improving: Vec<(Vec<usize>, Results)> = trying
            .into_iter()
            .zip(tried)
            .filter_map(|(taken, results)| {
                let results = results?;
                let better = mean_change(base, &results, counting)
                    .zip(now)
                    .is_some_and(|(next, now)| next < now);
                (better
                    && judge(&current.results, &results, counting).admitted()
                    && judge(base, &results, counting).admitted())
                .then_some((taken, results))
            })
            .collect();
        let Some((taken, results)) = best(improving) else {
            break;
        };
        current = Combined {
            edits: joined(&taken),
            results,
            combined: taken,
        };
    }
    Some(current)
}

/// `combined` pruned: each edit whose removal makes no counted variant
/// worse than the combination, nor fails anywhere, dropped. Every removal
/// is tried at once, and those that lose nothing alone are dropped
/// together where that loses nothing either; else one by one, in the
/// order of the edits. Gives the edits kept, those dropped, and the
/// results of the edits kept.
pub fn prune(
    counting: &Counting,
    combined: &Combined,
    confirm: &mut Confirm,
) -> (Vec<Edit>, Vec<Edit>, Results) {
    let edits = &combined.edits;
    let without = |drop: &BTreeSet<usize>| -> Vec<Edit> {
        edits
            .iter()
            .enumerate()
            .filter(|(i, _)| !drop.contains(i))
            .map(|(_, e)| e.clone())
            .collect()
    };
    let singly: Vec<Vec<Edit>> = (0..edits.len())
        .map(|i| without(&BTreeSet::from([i])))
        .collect();
    let tried = confirm(&singly);
    let droppable: BTreeSet<usize> = tried
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.as_ref()
                .is_some_and(|r| no_worse(&combined.results, r, counting))
        })
        .map(|(i, _)| i)
        .collect();
    let done = |drop: &BTreeSet<usize>, results: Results| {
        let dropped = drop.iter().map(|&i| edits[i].clone()).collect();
        (without(drop), dropped, results)
    };
    if droppable.is_empty() {
        return done(&BTreeSet::new(), combined.results.clone());
    }
    if droppable.len() == 1 {
        let i = *droppable.iter().next().expect("one");
        let results = tried[i].clone().expect("a result");
        return done(&droppable, results);
    }
    if let Some(Some(results)) = confirm(&[without(&droppable)]).pop()
        && no_worse(&combined.results, &results, counting)
    {
        return done(&droppable, results);
    }
    let mut drop = BTreeSet::new();
    let mut results = combined.results.clone();
    for &i in &droppable {
        let mut trying = drop.clone();
        trying.insert(i);
        if let Some(Some(found)) = confirm(&[without(&trying)]).pop()
            && no_worse(&combined.results, &found, counting)
        {
            drop = trying;
            results = found;
        }
    }
    done(&drop, results)
}
