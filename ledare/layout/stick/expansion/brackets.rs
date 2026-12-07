// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A column in brackets against the joins that a run writes before and after
//! the brackets (stick_format.md, "Where the joins stand"): the column stands
//! at or between the leftmost and the rightmost stop in its brackets, right of
//! every stop written before them and left of every one written after them.
//! The run's groups hold a column written outside brackets against the stops
//! on either side of it, as each group stands right of the one before it, but
//! a column in brackets starts no group: the stops before and after the
//! brackets, up to the columns outside brackets, stand in one group with
//! those in them, placed as the rows place them. So the column's stops are
//! judged here, on the stops as placed: it lands among the stops in its
//! brackets that stand right of everything written before them and left of
//! everything written after ([`stand`]), and where none does, the later join
//! of the two that the rows place against the text is refused, naming the
//! column ([`Expander::refuse_bracket`]).
//!
//! The stops are the run's physical ones, each standing at the join that
//! keeps it: a via that a facing join shares, or that a join reaches along
//! the track, is one stop with the join that keeps it, at that join's place,
//! so a column can't land on a via that a join outside its brackets shares;
//! and each written occurrence of a stop counts, a contact on the frame's
//! axis that two halves' joins take, once in each, as the run keeps one stop
//! of it.
//!
//! Every run is judged so: a row of transistors' contacts, cells' pins and a
//! row of capacitor units' feet alike (decisions/routing.md, "A column in
//! brackets is held against the joins written before and after its
//! brackets, ...").

use stick_frontend::variant::Id;

use super::run::Run;
use super::{Expander, Taken};

/// A written occurrence of a stop of a run's group as the written order
/// reads it: the occurrence's index, which names its join; the stop's index
/// among what the run takes, which names its node; and the middle across of
/// the window of the contact that keeps the stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Written {
    pub index: usize,
    pub stop: usize,
    pub x: i64,
}

/// Where a column in brackets stands, by the stops' indices among what the
/// run takes, or why it stands nowhere that the text says, by the
/// occurrences' indices.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stand {
    /// Among the stops in its brackets from the first to the second, the
    /// leftmost and the rightmost of those that stand right of everything
    /// written before the brackets and left of everything written after.
    Among(usize, usize),
    /// The rows place `after`, written after the brackets, at or left of
    /// `before`, written before them.
    Crossed { after: usize, before: usize },
    /// The rows place every stop in the brackets, `member` the rightmost,
    /// at or left of `before`, written before them.
    Before { member: usize, before: usize },
    /// The rows place `after`, written after the brackets, at or left of
    /// every stop in them, `member` the leftmost.
    After { after: usize, member: usize },
    /// The rows place no stop in the brackets between `before`, the
    /// rightmost written before them, and `after`, the leftmost written after
    /// them, though they place some on each side.
    Straddled { before: usize, after: usize },
}

/// Where a column in brackets with `members` stands against `before` and
/// `after`, the stops of its group written before and after its brackets;
/// `None` where it has no member.
pub(super) fn stand(members: &[Written], before: &[Written], after: &[Written]) -> Option<Stand> {
    let lo = before.iter().max_by_key(|w| w.x);
    let hi = after.iter().min_by_key(|w| w.x);
    if let (Some(lo), Some(hi)) = (lo, hi)
        && hi.x <= lo.x
    {
        return Some(Stand::Crossed {
            after: hi.index,
            before: lo.index,
        });
    }
    let between = |w: &&Written| lo.is_none_or(|lo| lo.x < w.x) && hi.is_none_or(|hi| w.x < hi.x);
    let eligible: Vec<&Written> = members.iter().filter(between).collect();
    if let (Some(first), Some(last)) = (
        eligible.iter().min_by_key(|w| w.x),
        eligible.iter().max_by_key(|w| w.x),
    ) {
        return Some(Stand::Among(first.stop, last.stop));
    }
    let leftmost = members.iter().min_by_key(|w| w.x)?;
    let rightmost = members.iter().max_by_key(|w| w.x)?;
    Some(match (lo, hi) {
        (Some(lo), _) if rightmost.x <= lo.x => Stand::Before {
            member: rightmost.index,
            before: lo.index,
        },
        (_, Some(hi)) if hi.x <= leftmost.x => Stand::After {
            after: hi.index,
            member: leftmost.index,
        },
        (Some(lo), Some(hi)) => Stand::Straddled {
            before: lo.index,
            after: hi.index,
        },
        // Unreached: with one side alone, a member that no stop of it
        // passes is eligible.
        _ => Stand::Among(leftmost.stop, rightmost.stop),
    })
}

impl Expander<'_> {
    /// Refuses `stand`, a column's place in brackets that the rows leave it
    /// nowhere, of `via`, in brackets with `members` of `written`, the
    /// written occurrences of the stops of `run`, at the later join of the
    /// two that the rows place against the text, naming the column.
    pub(super) fn refuse_bracket(
        &mut self,
        run: &Run,
        written: &[&Taken],
        via: Id,
        members: &[usize],
        stand: &Stand,
    ) {
        let column = self.variant.name(self.variant.via(via).column);
        let words = &run.words;
        let set = |k: usize| written[k].set.as_str();
        // The sets in the brackets, each once, in the order written.
        let mut sets: Vec<&str> = Vec::new();
        for &k in members {
            if !sets.contains(&set(k)) {
                sets.push(set(k));
            }
        }
        let held = sets.join(" and ");
        let (at, message) = match *stand {
            Stand::Among(..) => return,
            Stand::Crossed { after, before } => (
                after,
                format!(
                    "the rows place {} at or left of {}, which {words} writes before it with \
                     {column} between, in brackets with {held}",
                    set(after),
                    set(before),
                ),
            ),
            Stand::Before { member, before } => (
                member,
                format!(
                    "the rows place {}, in brackets with {column}, at or left of {}, which \
                     {words} writes before the brackets, so the column can't stand among them \
                     and right of it",
                    set(member),
                    set(before)
                ),
            ),
            Stand::After { after, member } => (
                after,
                format!(
                    "the rows place {} at or left of {}, which {words} writes before it in \
                     brackets with {column}, so the column can't stand among them and left of it",
                    set(after),
                    set(member)
                ),
            ),
            Stand::Straddled { before, after } => (
                after,
                format!(
                    "the rows place none of {held}, in brackets with {column}, right of {} and \
                     left of {}, which {words} writes before and after the brackets, so the \
                     column can't stand among them and between those",
                    set(before),
                    set(after)
                ),
            ),
        };
        self.fail(
            written[at].range,
            format!("{message}: write the joins in the order that the rows place them"),
        );
    }
}
