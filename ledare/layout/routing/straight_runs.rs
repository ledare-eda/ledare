//! The graph's straight runs: its explicit, monotone, same-layer chains of
//! segments, never inferred connectivity
//! (proposals/done/lowering_in_rust.md, "Helpers outside the package").
//! Canonical Rust, beside the graph's messages: the lowering reads the runs
//! (its crate `graph_rows`), and the pictures' expansion through `_core`,
//! by routing/runs.py's `straight_runs`.
//!
//! A perpendicular branch or via may use an interior point. Ambiguous
//! forks along the same direction stop a run. Endpoint spelling doesn't
//! determine physical direction: a segment that runs left or down is
//! turned to run right or up, its ends swapped, before the chains are
//! found. Each run comes in the graph's order of its first segment, so that
//! what follows the runs' order doesn't follow names.

use std::collections::{HashMap, HashSet};

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::Segment;
use graph_rust_proto::ledare::routing::segment::Direction;

/// Why the graph's segments make no runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Some segments chain only in a cycle, which no run starts: the
    /// lowering and routing/runs.py raise it as a ConstraintError of its
    /// kind `run_cycle`.
    Cycle,
    /// An end of a segment that the aliases don't name, which
    /// routing/runs.py raises as a KeyError: the first in the order that the
    /// ends are read, each segment's start and then each one's end.
    Unaliased(String),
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
/// left or down.
pub fn as_run(segment: &Segment) -> Segment {
    match turned(segment) {
        Some(direction) => Segment {
            start: segment.end.clone(),
            end: segment.start.clone(),
            direction: EnumValue::from(direction),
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

#[cfg(test)]
#[path = "straight_runs_tests.rs"]
mod tests;
