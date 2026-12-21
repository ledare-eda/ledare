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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::node;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Node, Segment, Via, Width};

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

/// Returns the name of `node`, or `None` if its `kind` is unset.
pub fn node_name(node: &Node) -> Option<&str> {
    match &node.kind {
        Some(node::Kind::Pin(pin)) => Some(pin.name.as_str()),
        Some(node::Kind::Junction(junction)) => Some(junction.name.as_str()),
        Some(node::Kind::Via(via)) => Some(via.name.as_str()),
        Some(node::Kind::Boundary(boundary)) => Some(boundary.name.as_str()),
        None => None,
    }
}

/// Builds the canonical endpoint alias map for `nodes`, matching lowering's
/// `Via.at` co-location rule: every `Pin`, `Junction`, and `Boundary` maps to
/// itself, and every `Via` with a non-empty `at` maps transitively (guarded
/// against cycles) to its anchor point's canonical name.
pub fn node_aliases(nodes: &[Node]) -> BTreeMap<String, String> {
    let mut direct: BTreeMap<&str, &str> = BTreeMap::new();
    for node in nodes {
        let Some(name) = node_name(node) else {
            continue;
        };
        let target = match &node.kind {
            Some(node::Kind::Via(via)) => via
                .at
                .as_deref()
                .filter(|at| !at.is_empty())
                .unwrap_or(name),
            _ => name,
        };
        direct.insert(name, target);
    }
    let mut resolved = BTreeMap::new();
    for (&name, &initial) in &direct {
        let mut cur = initial;
        let mut seen: BTreeSet<&str> = BTreeSet::from([name]);
        while let Some(&next) = direct.get(cur) {
            if next == cur || !seen.insert(cur) {
                break;
            }
            cur = next;
        }
        resolved.insert(name.to_string(), cur.to_string());
    }
    resolved
}

/// Resolves `name` to its canonical alias in `aliases`, returning `name`
/// unchanged if it is absent.
pub fn alias_of<'a>(aliases: &'a BTreeMap<String, String>, name: &'a str) -> &'a str {
    aliases.get(name).map_or(name, String::as_str)
}

/// Opposite cardinal direction of `dir`.
pub fn opposite_direction(dir: Direction) -> Direction {
    match dir {
        Direction::LEFT => Direction::RIGHT,
        Direction::RIGHT => Direction::LEFT,
        Direction::UP => Direction::DOWN,
        Direction::DOWN => Direction::UP,
        Direction::DIRECTION_UNSPECIFIED => Direction::DIRECTION_UNSPECIFIED,
    }
}

/// Outward direction of `segment` leaving canonical point `root` (comparing
/// endpoints through `alias`), together with the opposite endpoint's raw node
/// name. Returns `None` if neither or both endpoints alias to `root`, or if
/// `segment.direction` is unspecified.
pub fn depart_from<'s, 'm>(
    segment: &'s Segment,
    root: &str,
    alias: impl Fn(&'m str) -> &'m str,
) -> Option<(Direction, &'s str)>
where
    's: 'm,
{
    let start_root = alias(segment.start.as_str());
    let end_root = alias(segment.end.as_str());
    let dir = segment
        .direction
        .as_known()
        .filter(|&d| d != Direction::DIRECTION_UNSPECIFIED)?;
    match (start_root == root, end_root == root) {
        (true, false) => Some((dir, segment.end.as_str())),
        (false, true) => Some((opposite_direction(dir), segment.start.as_str())),
        _ => None,
    }
}

/// Result of tracing a collinear same-layer continuation path from a
/// requesting terminal along one outward direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollinearTrace {
    /// Ordered segment names along the traced straight path, starting with the
    /// first segment leaving the requesting terminal.
    pub segments: Vec<String>,
    /// Canonical pin node name where the trace stopped, if it ended at a pin
    /// node (either another `Pin.continues` terminal or an ordinary pin on the
    /// continuation layer).
    pub stopped_at_pin: Option<String>,
}

/// Failure while tracing a collinear continuation path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceError {
    /// Two or more collinear same-layer segments leave canonical point `at` in
    /// the trace direction.
    Competing { at: String, segments: Vec<String> },
    /// Tracing cycled back onto `segment`.
    Cycle { segment: String },
}

/// Traces the collinear same-layer continuation path starting from
/// `first_segment` leaving canonical endpoint `start_root` in `out_dir` on
/// `layer`, normalizing every intermediate via/junction/pin endpoint via
/// `alias`.
///
/// Tracing stops at boundaries, reaching junctions, any `Pin` with
/// `continues == true`, and any ordinary `Pin` on `layer` (including a via
/// placed `at` such a pin), while passing through free vias, non-reaching
/// junctions, vias placed `at` junctions, and vias placed `at` ordinary pins
/// on other layers.
#[allow(clippy::too_many_arguments)]
pub fn trace_collinear_continuation<'g, 'n, 'm>(
    segments: &'g [Segment],
    first_segment: &'g Segment,
    out_dir: Direction,
    start_root: &str,
    layer: &str,
    node_by_name: impl Fn(&str) -> Option<&'n Node>,
    alias: impl Fn(&'m str) -> &'m str,
    pin_on_layer: impl Fn(&str) -> bool,
) -> Result<CollinearTrace, TraceError>
where
    'g: 'm,
{
    let mut path_segments: Vec<String> = vec![first_segment.name.clone()];
    let mut visited: HashSet<&str> = HashSet::from([first_segment.name.as_str()]);
    let mut cur_seg = first_segment;
    let mut cur_node: &'g str = if alias(first_segment.start.as_str()) == start_root {
        first_segment.end.as_str()
    } else {
        first_segment.start.as_str()
    };
    let mut stopped_at_pin: Option<String> = None;

    loop {
        let root = alias(cur_node);
        match node_by_name(cur_node).and_then(|n| n.kind.as_ref()) {
            Some(node::Kind::Boundary(_)) => break,
            Some(node::Kind::Junction(j)) if j.reaching => break,
            _ => {}
        }
        if let Some(node::Kind::Pin(dest_pin)) = node_by_name(root).and_then(|n| n.kind.as_ref())
            && (dest_pin.continues || pin_on_layer(root))
        {
            stopped_at_pin = Some(dest_pin.name.clone());
            break;
        }
        let mut nexts: Vec<(&'g Segment, &'g str)> = Vec::new();
        for cand in segments {
            if cand.name == cur_seg.name || cand.layer != layer {
                continue;
            }
            if let Some((dir, next_end)) = depart_from(cand, root, &alias)
                && dir == out_dir
            {
                nexts.push((cand, next_end));
            }
        }
        if nexts.is_empty() {
            break;
        }
        if nexts.len() > 1 {
            let mut names_list: Vec<String> = nexts.iter().map(|(s, _)| s.name.clone()).collect();
            names_list.sort_unstable();
            return Err(TraceError::Competing {
                at: root.to_string(),
                segments: names_list,
            });
        }
        let (next_seg, next_end) = nexts[0];
        if !visited.insert(next_seg.name.as_str()) {
            return Err(TraceError::Cycle {
                segment: next_seg.name.clone(),
            });
        }
        path_segments.push(next_seg.name.clone());
        cur_node = next_end;
        cur_seg = next_seg;
    }

    Ok(CollinearTrace {
        segments: path_segments,
        stopped_at_pin,
    })
}

#[cfg(test)]
#[path = "straight_runs_tests.rs"]
mod tests;
