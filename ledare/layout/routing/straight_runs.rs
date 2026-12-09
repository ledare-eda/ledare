// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's straight runs: its explicit, monotone, same-layer chains of
//! segments, never inferred connectivity
//! (proposals/done/lowering_in_rust.md, "Helpers outside the package").
//! Canonical Rust, beside the graph's messages: the lowering reads the runs
//! (its crate `graph_rows`).
//!
//! A run chains segments of one width, so a segment's width bears on its
//! runs: a net's `width` statement sizes its segments before their runs
//! are found ([`stated_width`]), which the lowering's crate `widths` and
//! Stick's expansion apply alike.
//!
//! A landing between two nodes (`Via.on`) stands on the run of its layer
//! that joins them ([`track`], [`landing_layer`]), which the lowering reads
//! (`graph_rows::tracks`) and the procedural layouts' host holds a script's
//! landings to after its run, so that the two refuse the same landings, in
//! the same words.
//!
//! A perpendicular branch or via may use an interior point. Ambiguous
//! forks along the same direction stop a run. Endpoint spelling doesn't
//! determine physical direction: a segment that runs left or down is
//! turned to run right or up, its ends swapped, before the chains are
//! found. Each run comes in the graph's order of its first segment, so that
//! what follows the runs' order doesn't follow names.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Segment, Via, Width};

/// Why the graph's segments make no runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Some segments chain only in a cycle, which no run starts: the
    /// lowering raises it as a ConstraintError of its kind `run_cycle`.
    Cycle,
    /// An end of a segment that the aliases don't name: the first in the
    /// order that the ends are read, each segment's start and then each
    /// one's end.
    Unaliased(String),
}

/// The width that `width`, a graph's `width` statement of a segment's net,
/// gives the segment on `layer`: its own, where `layer` is a metal from m2
/// up of `metals`, the PDK's bottom up, and among the statement's layers
/// where it names some; `None` where it sizes nothing there. The lowering
/// sizes the graph's segments so before it finds their runs (the crate
/// `widths`), and Stick's expansion finds a run's runs on its pieces sized
/// alike, so that the two find the same runs.
pub fn stated_width(width: &Width, layer: &str, metals: &[String]) -> Option<i64> {
    let upper = metals.iter().skip(1).any(|m| m == layer);
    let named = width.layers.is_empty() || width.layers.iter().any(|l| l == layer);
    (upper && named).then_some(width.nm)
}

/// The direction that `segment` runs once turned to run right or up, where
/// it runs left or down; None where it runs right or up already.
pub fn turned(segment: &Segment) -> Option<Direction> {
    match segment.direction.as_known() {
        Some(Direction::LEFT) => Some(Direction::RIGHT),
        Some(Direction::DOWN) => Some(Direction::UP),
        _ => None,
    }
}

/// `segment` as its run holds it: turned, its ends swapped, where it runs
/// left or down, with what each end allows of its wire past it
/// (`start_overhang`, `end_overhang`) swapped with them.
pub fn as_run(segment: &Segment) -> Segment {
    match turned(segment) {
        Some(direction) => Segment {
            start: segment.end.clone(),
            end: segment.start.clone(),
            direction: EnumValue::from(direction),
            start_overhang: segment.end_overhang,
            end_overhang: segment.start_overhang,
            ..segment.clone()
        },
        None => segment.clone(),
    }
}

/// The straight runs of `segments`, each its segments by index, in order
/// along it: each segment, turned to run right or up, chained to the one
/// that starts where it ends, by `alias` of their points, on its layer, of
/// its width and its direction, where that one is the only one and it is
/// the only one that ends there.
pub fn runs<'a>(
    segments: &[Segment],
    alias: impl Fn(&str) -> Option<&'a str>,
) -> Result<Vec<Vec<usize>>, Error> {
    let segments: Vec<Segment> = segments.iter().map(as_run).collect();
    // By what a successor shares with the segment before it, in order: its
    // layer, width and direction, and the point where the one ends and the
    // other starts.
    let shared = |s: &Segment, point: &str| -> Result<(String, i64, i32, &'a str), Error> {
        let at = alias(point).ok_or_else(|| Error::Unaliased(point.to_string()))?;
        Ok((s.layer.clone(), s.width, s.direction.to_i32(), at))
    };
    let mut starting: HashMap<(String, i64, i32, &str), Vec<usize>> = HashMap::new();
    for (i, t) in segments.iter().enumerate() {
        starting.entry(shared(t, &t.start)?).or_default().push(i);
    }
    let mut successors: Vec<Vec<usize>> = Vec::with_capacity(segments.len());
    for (i, s) in segments.iter().enumerate() {
        let next = starting
            .get(&shared(s, &s.end)?)
            .map(|ts| ts.iter().copied().filter(|&t| t != i).collect())
            .unwrap_or_default();
        successors.push(next);
    }
    let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); segments.len()];
    for (s, following) in successors.iter().enumerate() {
        for &t in following {
            predecessors[t].push(s);
        }
    }
    let following: HashMap<usize, usize> = successors
        .iter()
        .enumerate()
        .filter(|(_, next)| next.len() == 1 && predecessors[next[0]].len() == 1)
        .map(|(s, next)| (s, next[0]))
        .collect();
    let continued: HashSet<usize> = following.values().copied().collect();
    let mut found = Vec::new();
    let mut visited = HashSet::new();
    for first in 0..segments.len() {
        if continued.contains(&first) {
            continue;
        }
        let mut chain = vec![first];
        while let Some(&next) = following.get(chain.last().expect("a segment")) {
            chain.push(next);
        }
        visited.extend(chain.iter().copied());
        found.push(chain);
    }
    if visited.len() != segments.len() {
        return Err(Error::Cycle);
    }
    Ok(found)
}

/// `segments`' straight runs ([`runs`]), each its segments in order along
/// it, as it holds them, turned to run right or up ([`as_run`]).
pub fn chained<'a>(
    segments: &[Segment],
    alias: impl Fn(&str) -> Option<&'a str>,
) -> Result<Vec<Vec<Segment>>, Error> {
    Ok(runs(segments, alias)?
        .into_iter()
        .map(|run| run.into_iter().map(|i| as_run(&segments[i])).collect())
        .collect())
}

/// The layer of the track that `via` lands on (`Via.on`), its bottom where
/// the landing names none (`landing_layer`); None where it lands on no
/// track. The reading refuses a layer that is neither the via's bottom nor
/// its top.
pub fn landing_layer(via: &Via) -> Option<&str> {
    let on = via.on.as_option()?;
    Some(if on.layer.is_empty() {
        via.bottom.as_str()
    } else {
        on.layer.as_str()
    })
}

/// The track that a landing (`Via.on`) stands on: its straight run, or
/// None for a track of one via, which no run joins; and its two ends, the
/// left one first.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub run: Option<Vec<Segment>>,
    pub ends: (String, String),
}

/// The track of the landing `name`, on `layer` ([`landing_layer`]), between
/// `first` and `second`: the horizontal run of `runs`, as [`chained`] gives
/// them, on `layer` through both, by `alias` of their points, the two
/// ordered along it, as the graph may name them either way round; or None
/// where they are one via. Else the words of the lowering's LayoutError, as
/// no run joins them.
pub fn track<'a>(
    name: &str,
    layer: &str,
    (first, second): (&str, &str),
    runs: &[Vec<Segment>],
    alias: impl Fn(&str) -> &'a str,
) -> Result<Track, String> {
    let (mut first, mut last) = (first.to_string(), second.to_string());
    if first == last {
        return Ok(Track {
            run: None,
            ends: (first, last),
        });
    }
    let ends: BTreeSet<&str> = [alias(&first), alias(&last)].into();
    let run = runs.iter().find(|r| {
        let through: BTreeSet<&str> = r
            .iter()
            .flat_map(|s| [alias(&s.start), alias(&s.end)])
            .collect();
        matches!(
            r[0].direction.as_known(),
            Some(Direction::RIGHT | Direction::LEFT)
        ) && r[0].layer == layer
            && ends.is_subset(&through)
    });
    let Some(run) = run else {
        return Err(format!(
            "{name}: lands on a track of {layer} from {first} to {last}, but no straight run \
             of {layer} joins them"
        ));
    };
    // A run's segments run right, end to end ([`runs`]).
    let along: Vec<&str> = std::iter::once(alias(&run[0].start))
        .chain(run.iter().map(|s| alias(&s.end)))
        .collect();
    let at = |point: &str| {
        along
            .iter()
            .position(|&p| p == alias(point))
            .expect("an end along its run")
    };
    if at(&first) > at(&last) {
        (first, last) = (last, first);
    }
    Ok(Track {
        run: Some(run.clone()),
        ends: (first, last),
    })
}

#[cfg(test)]
#[path = "straight_runs_tests.rs"]
mod tests;
