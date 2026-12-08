// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a row's gate heads stand where the row draws a region without a
//! contact, as one problem over the row, or over a mirrored row's two
//! halves (proposals/done/uncontacted_stacks.md, "Gate heads";
//! decisions/rows.md, "A row's region drawn without a contact ..."): the
//! problem as plain data, which `mos` builds from the heads as it draws them,
//! and its exact solution.
//!
//! Each half is a chain of heads, left to right in its own frame, and of
//! the joins between its groups, one at each place where one group follows
//! another: a join within a head, or between two heads, across a gap of a
//! fixed length or across a region drawn without a contact, whose length
//! the solution chooses. Each head has its places, each an offset from the
//! centre of its run of gates, and how far it reaches there past that run
//! on each layer. The halves of a mirrored row have their groups at the
//! same places, and a region without a contact and its image are one join,
//! of one length; their last heads keep their spaces across the axis.
//!
//! The solution is the placement that makes the regions without a contact
//! shortest in sum; of those, the one whose heads stand nearest their
//! centres in sum; of those, the one whose heads, read in order, the left
//! half's left to right and then the right half's in its own frame, stand
//! nearest their centres first, a head left of its centre before one right
//! of it by as much, which is each head's order of its places. It is found
//! by dynamic programming over the groups' places, whose states are the
//! places of the heads that hold the group at that place in each half: the
//! heads that a state has placed are the same along every way to it, and
//! what is still to place depends on the state alone, so that the best way
//! to each state, by the three criteria in turn, is the start of the best
//! placement through it.

use std::cmp::Ordering;

/// A head of a half: its places, in the order that the choice prefers
/// among places as good, each its offset from its run's centre and, by
/// layer, how far it reaches past its run on the left and on the right
/// there, None on a layer that it draws nothing on; and whether its
/// straps keep their layers' spaces from its neighbours' (a matched head's,
/// and its neighbours').
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub offsets: Vec<i64>,
    pub reaches: Vec<Vec<Option<(i64, i64)>>>,
    pub matched: bool,
}

/// What a half has at a join, between the groups at two neighbouring
/// places: one head across both, or two heads across a gap of a fixed
/// length, Some, or across a region drawn without a contact, None.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Within,
    Between(Option<i64>),
}

/// A half of a row, or a whole row: its heads; the head that holds the
/// group at each place; what it has at each join, one fewer; and, of a
/// mirrored row's half whose last head isn't drawn across the axis, how
/// far its last head's run stands from the axis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Half {
    pub heads: Vec<Head>,
    pub head_of: Vec<usize>,
    pub joins: Vec<Join>,
    pub axis: Option<i64>,
}

/// The problem: its halves, one or two, of as many places each; by join,
/// the region without a contact that it is, of the halves' common
/// numbering, or None; the space that each layer keeps, poly's first, then
/// each strap's; the least length of a region without a contact; and the
/// grid that its length stands on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub halves: Vec<Half>,
    pub free: Vec<Option<usize>>,
    pub spaces: Vec<i64>,
    pub figure: i64,
    pub grid: i64,
}

/// The placement: by half, each head's offset; by region without a
/// contact, its length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub offsets: Vec<Vec<i64>>,
    pub lengths: Vec<i64>,
}

/// Why a problem has no placement, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unplaced(pub String);

/// What a way to a state has cost: the regions' lengths in sum, the heads'
/// distances from their centres in sum, and by head, in the order of the
/// third criterion, the place that it took among its own, or 0 where it
/// has none yet, as every way to a state has placed the same heads.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Cost {
    length: i64,
    distance: i64,
    chosen: Vec<u16>,
}

impl Cost {
    fn order(&self, other: &Cost) -> Ordering {
        (self.length, self.distance)
            .cmp(&(other.length, other.distance))
            .then_with(|| self.chosen.cmp(&other.chosen))
    }
}

/// A state's best way: its cost and the state before it.
#[derive(Clone, Debug)]
struct Best {
    cost: Cost,
    from: usize,
}

/// Each head's rank in the third criterion's order: the first half's
/// heads, then the second's.
fn ranks(problem: &Problem) -> Vec<usize> {
    let mut first = Vec::with_capacity(problem.halves.len());
    let mut count = 0;
    for half in &problem.halves {
        first.push(count);
        count += half.heads.len();
    }
    first
}

/// Whether `left` and `right`, neighbours across `gap`, keep each layer's
/// space where both draw on it, poly's always and the straps' where either
/// is matched, at places `a` and `b`: the least gap that they need, or None
/// where none of their layers asks one.
fn needed(problem: &Problem, left: &Head, a: usize, right: &Head, b: usize) -> Option<i64> {
    let straps = left.matched || right.matched;
    let mut need: Option<i64> = None;
    for (layer, space) in problem.spaces.iter().enumerate() {
        if layer > 0 && !straps {
            break;
        }
        let (Some(Some((_, past))), Some(Some((before, _)))) =
            (left.reaches[a].get(layer), right.reaches[b].get(layer))
        else {
            continue;
        };
        let asked = space + past + before;
        need = Some(need.map_or(asked, |n| n.max(asked)));
    }
    need
}

/// `length` rounded up to `grid`.
fn on_grid(length: i64, grid: i64) -> i64 {
    let steps = length.div_euclid(grid) + i64::from(length.rem_euclid(grid) != 0);
    steps * grid
}

/// The heads' places of each half at a state, its code: the places of the
/// halves' heads that hold the group at `place`, as one number, the first
/// half's the most significant.
fn decoded(problem: &Problem, place: usize, mut code: usize) -> Vec<usize> {
    let mut found = vec![0; problem.halves.len()];
    for (k, half) in problem.halves.iter().enumerate().rev() {
        let count = half.heads[half.head_of[place]].offsets.len();
        found[k] = code % count;
        code /= count;
    }
    found
}

fn encoded(problem: &Problem, place: usize, at: &[usize]) -> usize {
    let mut code = 0;
    for (half, &index) in problem.halves.iter().zip(at) {
        let count = half.heads[half.head_of[place]].offsets.len();
        code = code * count + index;
    }
    code
}

fn states(problem: &Problem, place: usize) -> usize {
    problem
        .halves
        .iter()
        .map(|half| half.heads[half.head_of[place]].offsets.len())
        .product()
}

/// Checks that the problem is whole: halves of as many places, one more
/// than their joins and than `free`, each head of as many reaches as
/// places, and of at least one place, its heads in order along them.
fn checked(problem: &Problem) -> Result<usize, Unplaced> {
    let wrong = |what: &str| Err(Unplaced(format!("the heads' problem {what}")));
    let Some(first) = problem.halves.first() else {
        return wrong("has no half");
    };
    let places = first.head_of.len();
    if places == 0 || problem.free.len() + 1 != places {
        return wrong("has no place, or its regions aren't one fewer than its places");
    }
    for half in &problem.halves {
        if half.head_of.len() != places || half.joins.len() + 1 != places {
            return wrong("has halves of unlike places");
        }
        for head in &half.heads {
            if head.offsets.is_empty() || head.offsets.len() != head.reaches.len() {
                return wrong("has a head of no place, or of reaches unlike its places");
            }
            if head.offsets.len() > usize::from(u16::MAX) {
                return wrong("has a head of more places than it ranks");
            }
        }
        for (place, pair) in half.head_of.windows(2).enumerate() {
            let within = matches!(half.joins[place], Join::Within);
            if pair[1] != pair[0] + usize::from(!within) || pair[1] >= half.heads.len() {
                return wrong("has heads out of order along its places");
            }
        }
        if half.head_of[0] != 0 || half.head_of[places - 1] + 1 != half.heads.len() {
            return wrong("has heads that hold no place");
        }
    }
    if problem.grid <= 0 {
        return wrong("has no grid");
    }
    Ok(places)
}

/// The problem's placement (the module's criteria), or why it has none:
/// where no way through it keeps every space.
pub fn placed(problem: &Problem) -> Result<Placement, Unplaced> {
    let places = checked(problem)?;
    let ranks = ranks(problem);
    let heads: usize = problem.halves.iter().map(|h| h.heads.len()).sum();
    let regions = problem.free.iter().flatten().max().map_or(0, |&r| r + 1);
    // The first place: each half's first head at each of its places.
    let mut layer: Vec<Option<Best>> = vec![None; states(problem, 0)];
    for (code, slot) in layer.iter_mut().enumerate() {
        let at = decoded(problem, 0, code);
        let mut cost = Cost {
            length: 0,
            distance: 0,
            chosen: vec![0; heads],
        };
        for (k, (half, &index)) in problem.halves.iter().zip(&at).enumerate() {
            let head = &half.heads[half.head_of[0]];
            cost.distance += head.offsets[index].abs();
            cost.chosen[ranks[k] + half.head_of[0]] = index as u16;
        }
        *slot = Some(Best { cost, from: 0 });
    }
    let mut back: Vec<Vec<Option<Best>>> = Vec::with_capacity(places);
    for place in 0..places - 1 {
        let next = place + 1;
        let mut found: Vec<Option<Best>> = vec![None; states(problem, next)];
        for (code, best) in layer.iter().enumerate() {
            let Some(best) = best else {
                continue;
            };
            let at = decoded(problem, place, code);
            // Each half's places at the next place: its head's own where
            // the join is within it, else every place of the next head.
            let choices: Vec<Vec<usize>> = problem
                .halves
                .iter()
                .zip(&at)
                .map(|(half, &index)| match half.joins[place] {
                    Join::Within => vec![index],
                    Join::Between(_) => (0..half.heads[half.head_of[next]].offsets.len()).collect(),
                })
                .collect();
            let mut pick = vec![0usize; choices.len()];
            'combinations: loop {
                let then: Vec<usize> = pick.iter().zip(&choices).map(|(&p, c)| c[p]).collect();
                if let Some(cost) = stepped(problem, &ranks, place, &at, &then, &best.cost) {
                    let target = encoded(problem, next, &then);
                    let better = match &found[target] {
                        Some(known) => cost.order(&known.cost) == Ordering::Less,
                        None => true,
                    };
                    if better {
                        found[target] = Some(Best { cost, from: code });
                    }
                }
                // The next combination, the last half's choice fastest.
                let mut k = choices.len();
                loop {
                    if k == 0 {
                        break 'combinations;
                    }
                    k -= 1;
                    pick[k] += 1;
                    if pick[k] < choices[k].len() {
                        break;
                    }
                    pick[k] = 0;
                }
            }
        }
        back.push(layer);
        layer = found;
    }
    // The last place: the halves' last heads across the axis.
    let mut end: Option<(usize, &Best)> = None;
    for (code, best) in layer.iter().enumerate() {
        let Some(best) = best else {
            continue;
        };
        if !across_axis(problem, places - 1, &decoded(problem, places - 1, code)) {
            continue;
        }
        if end.is_none_or(|(_, known)| best.cost.order(&known.cost) == Ordering::Less) {
            end = Some((code, best));
        }
    }
    let Some((mut code, _)) = end else {
        return Err(Unplaced(
            "no place of the heads keeps poly's space, and where a head is matched its \
             straps', between every two neighbours"
                .to_string(),
        ));
    };
    // Back along the best way, each head's place and each region's length.
    let mut offsets: Vec<Vec<i64>> = problem
        .halves
        .iter()
        .map(|h| vec![0; h.heads.len()])
        .collect();
    let mut lengths = vec![problem.figure; regions];
    back.push(layer);
    for place in (0..places).rev() {
        let at = decoded(problem, place, code);
        for (k, half) in problem.halves.iter().enumerate() {
            let head = &half.heads[half.head_of[place]];
            offsets[k][half.head_of[place]] = head.offsets[at[k]];
        }
        let Some(best) = &back[place][code] else {
            return Err(Unplaced("the heads' best way lost a state".to_string()));
        };
        if place > 0 {
            let before = decoded(problem, place - 1, best.from);
            if let Some(region) = problem.free[place - 1] {
                lengths[region] = region_length(problem, place - 1, &before, &at);
            }
        }
        code = best.from;
    }
    Ok(Placement { offsets, lengths })
}

/// The length of the region without a contact at join `place`, between
/// the heads' places `at` before it and `then` after it: the figure, or
/// what the heads across it need in either half, on the grid.
fn region_length(problem: &Problem, place: usize, at: &[usize], then: &[usize]) -> i64 {
    let mut length = problem.figure;
    for (k, half) in problem.halves.iter().enumerate() {
        if let Join::Between(None) = half.joins[place] {
            let (left, right) = (
                &half.heads[half.head_of[place]],
                &half.heads[half.head_of[place + 1]],
            );
            if let Some(need) = needed(problem, left, at[k], right, then[k]) {
                length = length.max(need);
            }
        }
    }
    on_grid(length, problem.grid)
}

/// The cost of the way to the heads' places `then` at the place after
/// `place` from those `at` it, whose cost is `before`; None where a gap of
/// a fixed length between two of its heads is short of what they need.
fn stepped(
    problem: &Problem,
    ranks: &[usize],
    place: usize,
    at: &[usize],
    then: &[usize],
    before: &Cost,
) -> Option<Cost> {
    let mut cost = before.clone();
    for (k, half) in problem.halves.iter().enumerate() {
        let Join::Between(gap) = half.joins[place] else {
            continue;
        };
        let (left, right) = (
            &half.heads[half.head_of[place]],
            &half.heads[half.head_of[place + 1]],
        );
        if let Some(gap) = gap
            && needed(problem, left, at[k], right, then[k]).is_some_and(|need| need > gap)
        {
            return None;
        }
        cost.distance += right.offsets[then[k]].abs();
        cost.chosen[ranks[k] + half.head_of[place + 1]] = then[k] as u16;
    }
    if problem.free[place].is_some() {
        cost.length += region_length(problem, place, at, then);
    }
    Some(cost)
}

/// Whether the halves' last heads, at `at`, keep their spaces across the
/// axis, where both stand apart from it.
fn across_axis(problem: &Problem, place: usize, at: &[usize]) -> bool {
    let [left, right] = &problem.halves[..] else {
        return true;
    };
    let (Some(a), Some(b)) = (left.axis, right.axis) else {
        return true;
    };
    let (l, r) = (
        &left.heads[left.head_of[place]],
        &right.heads[right.head_of[place]],
    );
    let straps = l.matched || r.matched;
    for (layer, space) in problem.spaces.iter().enumerate() {
        if layer > 0 && !straps {
            break;
        }
        let (Some(Some((_, past_l))), Some(Some((_, past_r)))) =
            (l.reaches[at[0]].get(layer), r.reaches[at[1]].get(layer))
        else {
            continue;
        };
        if a + b < space + past_l + past_r {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "heads_tests.rs"]
mod tests;
