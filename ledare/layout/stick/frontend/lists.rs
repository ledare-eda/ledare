// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A diagram's ordered lists, `left_to_right(...)` and `top_to_bottom(...)`,
//! as the text writes them ([`List`]): where two of them are one list split
//! in two, which the reader refuses and a track edit joins (stick_format.md,
//! "Stating a choice").

use std::collections::BTreeSet;

use crate::document::{Spanned, Statement, StatementKind};
use crate::print;

/// An ordered list, by what the text writes of it: its word, its items'
/// names, and its `layers` and its `when`. A `left_to_right` of a column
/// and contacts is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct List<'d> {
    pub word: &'static str,
    pub items: Vec<&'d str>,
    conditions: (String, String),
}

/// Two lists that are one, as [`List::split_from`] finds them.
pub(crate) struct Split<'d> {
    /// The items that one of them ends with and the other starts with.
    pub shared: Vec<&'d str>,
    /// Whether the list that ends with them is the one asked.
    pub ends: bool,
    /// The items of the one list.
    pub joined: Vec<&'d str>,
}

impl Split<'_> {
    /// An item that the one list would name twice, as each of the two
    /// stands it on another side of what they share.
    pub fn twice(&self) -> Option<&str> {
        let mut seen = BTreeSet::new();
        self.joined.iter().find(|i| !seen.insert(**i)).copied()
    }
}

impl<'d> List<'d> {
    /// The list that `statement` writes, if it writes one.
    pub fn of(statement: &'d Statement) -> Option<List<'d>> {
        let (word, items) = match &statement.kind {
            StatementKind::LeftToRight { items, .. } => ("left_to_right", items),
            StatementKind::TopToBottom { items, .. } => ("top_to_bottom", items),
            _ => return None,
        };
        Some(List {
            word,
            items: items.iter().map(|r| r.name.as_str()).collect(),
            conditions: print::conditions(statement),
        })
    }

    /// The list by its items alone, on one line.
    pub fn text(&self) -> String {
        text(self.word, &self.items)
    }

    /// How this list and `other`, of one direction, `when` and `layers` as
    /// written, are one list split in two: one starts with the item, or the
    /// run of items, that the other ends with.
    pub fn split_from(&self, other: &List<'d>) -> Option<Split<'d>> {
        if self.word != other.word || self.conditions != other.conditions {
            return None;
        }
        let meet = |first: &List<'d>, second: &List<'d>, ends: bool| {
            // A list names an item once, so the second's first item gives
            // the run's length.
            let at = first.items.iter().position(|i| *i == second.items[0])?;
            let shared = &first.items[at..];
            second.items.starts_with(shared).then(|| Split {
                shared: shared.to_vec(),
                ends,
                joined: [&first.items[..at], &second.items[..]].concat(),
            })
        };
        meet(other, self, false).or_else(|| meet(self, other, true))
    }
}

/// The list of `word` that names `items`, on one line.
pub(crate) fn text(word: &str, items: &[&str]) -> String {
    format!("{word}({})", items.join(", "))
}

/// Joins the lists of `statements` that are one list split in two at the
/// item `at`, the earlier taking the later's items, and giving both reasons
/// where each has a `why`. Or, as the place of the later and the item, why
/// two of them can't be joined: the one list would name an item twice.
pub(crate) fn join_at(
    statements: &mut Vec<Statement>,
    at: &str,
) -> Result<(), (crate::document::Span, String)> {
    while let Some((i, j, joined)) = split_at(statements, at)? {
        let later = statements.remove(j);
        let earlier = &mut statements[i];
        let why = match (earlier.entry.why.take(), later.entry.why) {
            (Some(a), Some(b)) => Some(Spanned {
                value: both(&a.value, &b.value),
                range: a.range,
            }),
            (a, b) => a.or(b),
        };
        earlier.entry.why = why;
        let theirs = match later.kind {
            StatementKind::LeftToRight { items, .. } | StatementKind::TopToBottom { items, .. } => {
                items
            }
            _ => Vec::new(),
        };
        if let StatementKind::LeftToRight { items, .. } | StatementKind::TopToBottom { items, .. } =
            &mut earlier.kind
        {
            let written = [items.clone(), theirs].concat();
            *items = joined
                .iter()
                .filter_map(|name| written.iter().find(|r| r.name == *name).cloned())
                .collect();
        }
    }
    Ok(())
}

/// The first two lists of `statements` that are one split at `at`, by their
/// places, and the items of the one list.
#[allow(clippy::type_complexity)]
fn split_at(
    statements: &[Statement],
    at: &str,
) -> Result<Option<(usize, usize, Vec<String>)>, (crate::document::Span, String)> {
    let lists: Vec<(usize, List)> = (statements.iter().enumerate())
        .filter_map(|(i, s)| List::of(s).map(|l| (i, l)))
        .collect();
    for (n, (j, later)) in lists.iter().enumerate() {
        for (i, earlier) in &lists[..n] {
            let Some(split) = later.split_from(earlier).filter(|s| s.shared.contains(&at)) else {
                continue;
            };
            if let Some(twice) = split.twice() {
                return Err((statements[*j].range, twice.to_string()));
            }
            let joined = split.joined.iter().map(|i| i.to_string()).collect();
            return Ok(Some((*i, *j, joined)));
        }
    }
    Ok(None)
}

/// The reasons `a` and `b` as one, each once.
fn both(a: &str, b: &str) -> String {
    let (x, y) = (a.trim(), b.trim());
    if x == y {
        return a.to_string();
    }
    let between = if x.ends_with(['.', '!', '?']) {
        " "
    } else {
        "; "
    };
    format!("{x}{between}{y}")
}

/// Why a list of `word`, on `layers` where it names them, can't hold a step
/// from the thing `a` to the thing `b`, each by its name and the layers that
/// it has metal on, bottom up: nothing of the two is on one layer, so that
/// the list would read as if it held them and hold neither.
pub fn empty_step(
    word: &str,
    a: (&str, &[String]),
    b: (&str, &[String]),
    layers: Option<&[String]>,
) -> String {
    let on = |found: &[String]| match found {
        [] => "no metal of its own".to_string(),
        [one] => format!("metal on {one}"),
        [rest @ .., last] => format!("metal on {} and {last}", rest.join(", ")),
    };
    let shared = match layers {
        Some(named) => format!("none of `layers`, {}, has metal of both", named.join(", ")),
        None => "no layer has metal of both".to_string(),
    };
    format!(
        "nothing holds {} and {} in order, two neighbours in this `{word}`: {shared}, as {} has \
         {} and {} has {}; take one of the two out",
        a.0,
        b.0,
        a.0,
        on(a.1),
        b.0,
        on(b.1)
    )
}
