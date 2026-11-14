//! What the routing IR states, as rows of the solve, in Rust
//! (proposals/lowering_in_rust.md, step 6): of graph_rows.py, the straight
//! runs (`straight_runs`), the landings' tracks (`Track`, `tracks`) and
//! the vias whose pads on a layer are one conductor (`joined`), which the
//! reading reads; the rest of the module, the lanes and the accesses'
//! bounds, the correspondences, the orders' differences, the anchors and
//! the cell's edges, comes with the assembly. The graph is graph.proto's
//! messages, its names unique, as the reading's check holds them
//! (proofs.py's `checked`); its mappings keep their order of insertion, as
//! the Python's dicts do (`exact::Ordered`).

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Node, Segment, Via};

/// The track that a landing (`Via.on`) stands on (`Track`): its straight
/// run, or None for a track of one via, which no run joins; and its two
/// ends, the left one first.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub run: Option<Vec<Segment>>,
    pub ends: (String, String),
}

/// The graph's straight runs in a cycle, which no run starts: the
/// ConstraintError that `straight_runs` raises, of its kind `run_cycle`
/// (failures.py's `Held`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunCycle;

/// Whether `segment` runs left or right (graph.py's `horizontal`).
pub fn horizontal(segment: &Segment) -> bool {
    matches!(
        segment.direction.as_known(),
        Some(Direction::RIGHT | Direction::LEFT)
    )
}

/// `alias`'s point of `name`. Panics where it has none, where the Python
/// raises KeyError: every end of a segment is a node, as the reading's
/// check holds them.
fn alias_of<'a>(alias: &'a Ordered<String, String>, name: &str) -> &'a str {
    alias.get(name).expect("a node's alias")
}

/// The graph's explicit, monotone, same-layer chains (`straight_runs`):
/// each segment that runs left or down turned to run right or up, its ends
/// swapped, and each chained to the one that starts where it ends, on its
/// layer, of its width and its direction, where that one is the only one
/// and it is the only one that ends there; each run in the graph's order of
/// its first segment. RunCycle where some segments chain only in a cycle.
pub fn straight_runs(
    segments: &[Segment],
    alias: &Ordered<String, String>,
) -> Result<Vec<Vec<Segment>>, RunCycle> {
    let segments: Vec<Segment> = segments
        .iter()
        .map(|s| match s.direction.as_known() {
            Some(Direction::LEFT | Direction::DOWN) => Segment {
                start: s.end.clone(),
                end: s.start.clone(),
                direction: EnumValue::from(if horizontal(s) {
                    Direction::RIGHT
                } else {
                    Direction::UP
                }),
                ..s.clone()
            },
            _ => s.clone(),
        })
        .collect();
    // By what a successor shares with the segment before it, in order: its
    // layer, width and direction, and the point where the one ends and the
    // other starts.
    let shared = |s: &Segment, end: &str| -> (String, i64, i32, String) {
        (
            s.layer.clone(),
            s.width,
            s.direction.to_i32(),
            alias_of(alias, end).to_string(),
        )
    };
    let mut starting: HashMap<(String, i64, i32, String), Vec<usize>> = HashMap::new();
    for (i, t) in segments.iter().enumerate() {
        starting.entry(shared(t, &t.start)).or_default().push(i);
    }
    let successors: Vec<Vec<usize>> = segments
        .iter()
        .enumerate()
        .map(|(i, s)| {
            starting
                .get(&shared(s, &s.end))
                .map(|ts| ts.iter().copied().filter(|&t| t != i).collect())
                .unwrap_or_default()
        })
        .collect();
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
    let mut runs = Vec::new();
    let mut visited = HashSet::new();
    // In the graph's order, so that what follows the runs' order (the
    // separations that the proof lacks, first of all) doesn't follow names.
    for first in 0..segments.len() {
        if continued.contains(&first) {
            continue;
        }
        let mut chain = vec![first];
        while let Some(&next) = following.get(chain.last().expect("a segment")) {
            chain.push(next);
        }
        visited.extend(chain.iter().copied());
        runs.push(chain.iter().map(|&i| segments[i].clone()).collect());
    }
    if visited.len() != segments.len() {
        return Err(RunCycle);
    }
    Ok(runs)
}

/// The track that each landing of `landings` stands on (`tracks`): the
/// horizontal run on its bottom layer through both of its ends, which are
/// ordered along the run, as the graph may name them either way round, or
/// None where its ends are one via; a LayoutError's words where no run
/// joins them.
pub fn tracks(
    landings: &Ordered<String, Via>,
    runs: &[Vec<Segment>],
    alias: &Ordered<String, String>,
) -> Result<Ordered<String, Track>, String> {
    let mut found = Ordered::new();
    for (name, landing) in landings.iter() {
        let on = landing.on.as_option().expect("a landing's track");
        let (mut first, mut last) = (on.first.clone(), on.second.clone());
        if first == last {
            found.insert(
                name.clone(),
                Track {
                    run: None,
                    ends: (first, last),
                },
            );
            continue;
        }
        let ends: BTreeSet<&str> = [alias_of(alias, &first), alias_of(alias, &last)].into();
        let run = runs.iter().find(|r| {
            let through: BTreeSet<&str> = r
                .iter()
                .flat_map(|s| [alias_of(alias, &s.start), alias_of(alias, &s.end)])
                .collect();
            horizontal(&r[0]) && r[0].layer == landing.bottom && ends.is_subset(&through)
        });
        let Some(run) = run else {
            return Err(format!(
                "{name}: lands on a track of {} from {first} to {last}, but no straight run \
                 of {} joins them",
                landing.bottom, landing.bottom
            ));
        };
        // A run's segments run right, end to end (`straight_runs`).
        let along: Vec<&str> = std::iter::once(alias_of(alias, &run[0].start))
            .chain(run.iter().map(|s| alias_of(alias, &s.end)))
            .collect();
        let at = |point: &str| {
            along
                .iter()
                .position(|&p| p == alias_of(alias, point))
                .expect("an end along its run")
        };
        if at(&first) > at(&last) {
            (first, last) = (last, first);
        }
        found.insert(
            name.clone(),
            Track {
                run: Some(run.clone()),
                ends: (first, last),
            },
        );
    }
    Ok(found)
}

/// Two vias' names as a pair that is the same either way round (Python's
/// `frozenset((a, b))` of two).
pub type Pair = (String, String);

/// `a` and `b` as a pair.
pub fn pair(a: &str, b: &str) -> Pair {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

/// Whether `nodes` holds `name` as a via.
fn is_via(nodes: &Ordered<String, Node>, name: &str) -> bool {
    matches!(
        nodes.get(name).and_then(|n| n.kind.as_ref()),
        Some(Kind::Via(_))
    )
}

/// The pairs of vias whose pads on a layer are one conductor, by their
/// names, each with those layers, in the order found (`joined`): the two
/// vias that end one segment, on its layer, not two farther apart along one
/// straight run; and a landing of `tracks`, whose pad on its track's layer
/// is the track's metal wherever along the track it stands, with every via
/// that ends a segment of the track's run, or the track's one via, and
/// every other landing on the track, on that layer.
pub fn joined(
    nodes: &Ordered<String, Node>,
    segments: &[Segment],
    tracks: &Ordered<String, Track>,
) -> Ordered<Pair, BTreeSet<String>> {
    let mut found: Ordered<Pair, BTreeSet<String>> = Ordered::new();
    let mut join = |a: &str, b: &str, layer: &str| {
        if a != b {
            found
                .setdefault(pair(a, b), BTreeSet::new)
                .insert(layer.to_string());
        }
    };
    for s in segments {
        if is_via(nodes, &s.start) && is_via(nodes, &s.end) {
            join(&s.start, &s.end, &s.layer);
        }
    }
    // The landings by their track, a run by its first segment.
    let mut landed: Ordered<(String, String), Vec<String>> = Ordered::new();
    for (name, track) in tracks.iter() {
        let Some(Kind::Via(landing)) = nodes.get(name).and_then(|n| n.kind.as_ref()) else {
            panic!("a landing is a via");
        };
        // The track's layer, its run's.
        let layer = &landing.bottom;
        let ends: Vec<&str> = match &track.run {
            Some(run) => run
                .iter()
                .flat_map(|s| [s.start.as_str(), s.end.as_str()])
                .collect(),
            None => vec![track.ends.0.as_str()],
        };
        let mut seen = HashSet::new();
        for end in ends {
            if seen.insert(end) && is_via(nodes, end) {
                join(name, end, layer);
            }
        }
        let key = match &track.run {
            Some(run) => run[0].name.clone(),
            None => track.ends.0.clone(),
        };
        landed
            .setdefault((key, layer.clone()), Vec::new)
            .push(name.clone());
    }
    for ((_, layer), names) in landed.iter() {
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                join(a, b, layer);
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "graph_rows_tests.rs"]
mod tests;
