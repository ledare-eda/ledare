// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the separation proof takes as one conductor (`one_conductor`), and
//! what it reads of the rails for it: the rails that each run continues
//! (`continued_runs`), the pads that a rail holds within it (`holding`,
//! `held`), and the side from which a run enters a rail (`rail_sides`).

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, Segment};
use placing::Footprint;
use request::Request;
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;

use super::continuing::Continued;
use super::name;

/// The rail sources continued by each straight run, keyed by the run's owner
/// (its first segment's name): a straight run of uniform width is collinear and
/// flush with every rail any of its segments continues (including two opposing
/// equal-width aligned rails meeting at a shared station).
pub type ContinuedRuns = Ordered<String, Vec<String>>;

/// Builds [`ContinuedRuns`] from `runs` and the per-segment `continued` map.
pub fn continued_runs(runs: &[Vec<Segment>], continued: &Continued) -> ContinuedRuns {
    let mut found = ContinuedRuns::new();
    if continued.is_empty() {
        return found;
    }
    for run in runs {
        let Some(first) = run.first() else {
            continue;
        };
        let mut origins: Vec<String> = Vec::new();
        for s in run {
            if let Some(sources) = continued.get(&s.name) {
                for source in sources {
                    if !origins.contains(source) {
                        origins.push(source.clone());
                    }
                }
            }
        }
        if !origins.is_empty() {
            found.insert(first.name.clone(), origins);
        }
    }
    found
}

/// The rail or terminal sources and layers holding each via pad or pin
/// (`held`, `holding`). A via where two opposing rail continuations meet may
/// be covered by both rails.
pub type HeldRails = Ordered<String, Vec<(String, String)>>;

/// The rail continuations covering each via, with each continuation's source,
/// layer and half width (`holding`).
pub type CoveredRails = Ordered<String, Vec<(String, String, i64)>>;

/// What [`held`] reads (`holding`): the vias at a pin of a rail, a tap
/// row's or a row of cells' rail pin (`Rows::rails`), or of a passive
/// row's or a cell's terminal, whatever their pads, with the rail's or the
/// terminal's source and layer, and the pins of such a terminal, whose
/// window holds within its metal the end of each wire on its layer that
/// meets it; and the vias that wires continuing rails end at, each with the
/// rails' sources, layers and the half widths within which each wire covers
/// a pad centred on its end.
pub fn holding(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    continued: &Continued,
) -> (HeldRails, CoveredRails) {
    let native = request.placed.native_rows.as_ref();
    let mut rails: Ordered<String, String> = Ordered::new();
    let mut holding: Ordered<String, String> = Ordered::new();
    if let Some(native) = native {
        for (rail, _) in native.rails() {
            rails.insert(rail.name.clone(), rail.shape.layer.clone());
            holding.insert(rail.name.clone(), rail.shape.layer.clone());
        }
        for r in &native.rows {
            for c in &r.contacts {
                if c.kind == lowered_rows::Kind::Terminal {
                    holding.insert(c.name.clone(), c.shape.layer.clone());
                }
            }
        }
    }
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    let mut found: HeldRails = Ordered::new();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let Some(at) = via.at.as_deref() else {
            continue;
        };
        if let Some(source) = sources.get(at)
            && holding.contains_key(source)
        {
            let terminal = terminals.get(at).expect("the pin's terminal");
            let entry = (source.clone(), terminal.layer.clone());
            let list = found.setdefault(via.name.clone(), Vec::new);
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        if let Some(source) = sources.get(&pin.name)
            && holding.contains_key(source)
            && !rails.contains_key(source)
            && let Some(terminal) = terminals.get(&pin.name)
        {
            let entry = (source.clone(), terminal.layer.clone());
            let list = found.setdefault(pin.name.clone(), Vec::new);
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    let mut covered: CoveredRails = Ordered::new();
    for s in &graph.segments {
        let Some(origins) = continued.get(&s.name) else {
            continue;
        };
        let half = exact::floor_div(s.width, 2);
        for origin in origins {
            if holding.get(origin) != Some(&s.layer) {
                continue;
            }
            for end in [&s.start, &s.end] {
                if vias.contains(end.as_str()) {
                    let list = covered.setdefault(end.clone(), Vec::new);
                    if let Some(existing) = list
                        .iter_mut()
                        .find(|(r, l, _)| r == origin && l == &s.layer)
                    {
                        existing.2 = existing.2.max(half);
                    } else {
                        list.push((origin.clone(), s.layer.clone(), half));
                    }
                }
            }
        }
    }
    (found, covered)
}

/// The vias whose pad on a rail's layer is the rail's metal, a tap row's
/// rail or a row of cells' rail pin, wherever the via stands along it,
/// each with the rails' sources and layers (`held`): a via at a pin of
/// the rail, and a via that one or more wires continuing rails end at, whose
/// pad such a wire covers, centred on its end, within its width across and
/// the half width that it reaches past its end along; so is a via at a pin
/// of a passive row's or a cell's terminal. `sources` are the graph's pins'
/// sources.
pub fn held(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    footprints: &[Footprint],
    continued: &Continued,
) -> HeldRails {
    let (mut found, covered) = holding(request, graph, terminals, sources, continued);
    for (end, entries) in covered.iter() {
        for (source, layer, half) in entries {
            let pads: Vec<&Footprint> = footprints
                .iter()
                .filter(|f| &f.owner == end && &f.layer == layer)
                .collect();
            let half = i128::from(*half);
            if !pads.is_empty()
                && pads.iter().all(|f| {
                    (-f.x0.offset)
                        .max(f.x1.offset)
                        .max(-f.y0.offset)
                        .max(f.y1.offset)
                        <= half
                })
            {
                let entry = (source.clone(), layer.clone());
                let list = found.setdefault(end.clone(), Vec::new);
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
        }
    }
    found
}

/// Whether any pin among `joins` has source `target`.
#[inline]
fn has_joined_source(
    joins: &BTreeSet<String>,
    sources: &Ordered<String, String>,
    target: &str,
) -> bool {
    !joins.is_empty()
        && !sources.is_empty()
        && joins
            .iter()
            .any(|j| sources.get(j.as_str()).is_some_and(|s| s == target))
}

/// Whether `a` and `b` share any join without allocating: uses direct lookups
/// only for tiny sets (at most 2 joins) and `BTreeSet::intersection` for all
/// larger sets so stdlib's range-endpoint shortcut and linear merge apply.
#[inline]
fn shares_join(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if small.len() <= 2 {
        small.iter().any(|j| large.contains(j))
    } else {
        small.intersection(large).next().is_some()
    }
}

/// Which side of a rail a perpendicular run enters it from (`RailSide`):
/// `Low` (below a horizontal rail, or left of an upright one, its high end
/// pinned within the rail) or `High` (above a horizontal rail, or right of
/// an upright one, its low end pinned within the rail).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailSide {
    Low,
    High,
}

/// One rail that a perpendicular straight run meets at an end on the rail's
/// layer (`RailEntry`): the rail's source, its layer, and the side from
/// which the run enters it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailEntry {
    pub source: String,
    pub layer: String,
    pub side: RailSide,
}

/// The rail entries of each straight run that meets a rail's pin at an end
/// on the rail's layer, perpendicular to the rail (`RailSides`), by the
/// run's owner (its first segment's name).
pub type RailSides = Ordered<String, Vec<RailEntry>>;

/// For each straight run of `runs` that meets an on-grid rail of `request`
/// (`Rows::rails`) at its low or high end on the rail's layer and
/// perpendicular to the rail, the rail's source, layer and entry side
/// (`rail_sides`), where the rail is thick enough across to keep exterior
/// corners on its two sides at least the layer's largest same-layer space
/// apart (including `wide_space_nm` for wide-metal / attached-edge rules).
///
/// For an on-grid rail pin, the pin window holds each end cap at it within
/// the rail's rectangle (`graph_footprints::pin_windows::window`): a vertical run whose
/// low end is pinned on a horizontal rail stays above the rail's bottom edge
/// (`RailSide::High`), while one whose high end is pinned on it stays below
/// its top edge (`RailSide::Low`), both within the rail's span along `x`;
/// for an upright rail (`upright == true`) and a horizontal run, the same
/// holds with `x` and `y` swapped. Requiring both the rail and the pin
/// window to lie on `tech.grid()` and be at least `max(min_space_nm,
/// wide_space_nm)` thick across guarantees that opposing external shafts
/// stay at least that distance apart even inside a wide-metal attached-edge
/// halo (such as SKY130's `m1.3a` / `m3.3c` or GF180MCU's `MT.2b`) and
/// prevents off-grid window snapping from protruding past a rail edge. A run
/// that passes through a rail pin at an interior point only, or a run
/// parallel to the rail, is not recorded: it may protrude on both sides or
/// form an unshielded corner at the rail's end. A run bridging two rails
/// records both ends, one entry per rail.
pub fn rail_sides(
    request: &Request,
    graph: &Graph,
    runs: &[Vec<Segment>],
    terminals: &Ordered<String, Shape>,
    sources: &Ordered<String, String>,
    tech: &Tech,
) -> RailSides {
    let mut found = Ordered::new();
    let Some(native) = request.placed.native_rows.as_ref() else {
        return found;
    };
    let grid = tech.grid();
    if grid <= 0 {
        return found;
    }
    let on_grid = |r: &Rect| -> bool {
        r.x0 % grid == 0 && r.y0 % grid == 0 && r.x1 % grid == 0 && r.y1 % grid == 0
    };
    let thickness = |r: &Rect, upright: bool| -> i128 {
        if upright {
            i128::from(r.x1) - i128::from(r.x0)
        } else {
            i128::from(r.y1) - i128::from(r.y0)
        }
    };
    let required_space = |layer: &str| -> Option<i128> {
        let rule = tech.layer(layer).ok()?;
        if rule.min_space_nm <= 0 {
            return None;
        }
        let wide = if rule.wide_width_nm > 0 {
            i128::from(rule.wide_space_nm)
        } else {
            0
        };
        Some(i128::from(rule.min_space_nm).max(wide))
    };
    let rails: HashMap<&str, (&str, bool, i128)> = native
        .rails()
        .filter_map(|(rail, upright)| {
            let layer = rail.shape.layer.as_str();
            let space = required_space(layer)?;
            if !on_grid(&rail.shape.rect) || thickness(&rail.shape.rect, upright) < space {
                return None;
            }
            Some((rail.name.as_str(), (layer, upright, space)))
        })
        .collect();
    if rails.is_empty() {
        return found;
    }
    let alias: HashMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(Kind::Via(via)) if via.at.is_some() => {
                (via.name.as_str(), via.at.as_deref().expect("its pin"))
            }
            _ => (name(n), name(n)),
        })
        .collect();
    let rail_of = |endpoint: &str, layer: &str| -> Option<(&str, bool)> {
        let pin = *alias.get(endpoint).unwrap_or(&endpoint);
        let source = sources.get(pin)?;
        let &(rail_layer, upright, space) = rails.get(source.as_str())?;
        if rail_layer != layer {
            return None;
        }
        let terminal = terminals.get(pin)?;
        if terminal.layer != layer
            || !on_grid(&terminal.rect)
            || thickness(&terminal.rect, upright) < space
        {
            return None;
        }
        Some((source.as_str(), upright))
    };
    for run in runs {
        let Some(first) = run.first() else {
            continue;
        };
        let last = run.last().expect("non-empty run");
        let layer = first.layer.as_str();
        if !run
            .iter()
            .all(|s| s.layer == layer && s.direction == first.direction)
        {
            continue;
        }
        let (low_end, high_end) = match first.direction.as_known() {
            Some(Direction::RIGHT | Direction::UP) => (&first.start, &last.end),
            Some(Direction::LEFT | Direction::DOWN) => (&last.end, &first.start),
            Some(Direction::DIRECTION_UNSPECIFIED) | None => continue,
        };
        let horiz = horizontal(first);
        let mut entries = Vec::new();
        if let Some((source, upright)) = rail_of(low_end, layer)
            && horiz == upright
        {
            entries.push(RailEntry {
                source: source.to_string(),
                layer: layer.to_string(),
                side: RailSide::High,
            });
        }
        if let Some((source, upright)) = rail_of(high_end, layer)
            && horiz == upright
        {
            entries.push(RailEntry {
                source: source.to_string(),
                layer: layer.to_string(),
                side: RailSide::Low,
            });
        }
        if !entries.is_empty() {
            found.insert(first.name.clone(), entries);
        }
    }
    found
}

/// Whether the separation proof takes `a` and `b` as one conductor, and
/// so doesn't hold them apart (`one_conductor`): shapes of one object, or
/// that meet at a point of the graph (their joins); and of one net, what
/// touches a native terminal and a wire that continues it, a via's pad
/// that a rail holds within it and what else of its net touches the rail
/// on that layer, two shapes on a layer that each meet a pin of a native
/// terminal on it, or a via at one, whose ends the pin's window holds
/// within the terminal's metal, where the two pins are of one piece of
/// merged metal (`pieces`, [`pin_pieces`]), which joins them, as two
/// columns that stand on one cell's pin are, and two perpendicular runs on
/// a rail's layer that end at pins of the same rail from opposite sides
/// (`rail_sides`, [`rail_sides`]), where the rail's metal joins them and
/// keeps their external shafts on opposite sides of the rail. `sources` are
/// the graph's pins' sources, `held` the vias whose pads a rail holds and
/// the terminals' pins ([`held`]).
pub fn one_conductor(
    a: &Footprint,
    b: &Footprint,
    continued: &ContinuedRuns,
    sources: &Ordered<String, String>,
    held: &HeldRails,
    pieces: &Ordered<String, usize>,
    rail_sides: &RailSides,
) -> bool {
    if a.owner == b.owner || shares_join(&a.joins, &b.joins) {
        return true;
    }
    if a.net != b.net {
        return false;
    }
    // What touches a native terminal is joined, through it, to a wire that
    // continues it.
    if !continued.is_empty() {
        for (f, g) in [(a, b), (b, a)] {
            if let Some(rails) = continued.get(&f.owner)
                && rails
                    .iter()
                    .any(|rail| has_joined_source(&g.joins, sources, rail))
            {
                return true;
            }
        }
    }
    if a.layer != b.layer {
        return false;
    }
    // Two shapes that each meet a pin of a native terminal on its layer
    // stand on its metal, the pin's window holding each end within it: where
    // the pins are of one piece of merged metal, that piece joins them.
    if !held.is_empty()
        && !a.joins.is_empty()
        && !b.joins.is_empty()
        && !sources.is_empty()
        && !pieces.is_empty()
    {
        let layer = a.layer.as_str();
        let piece_of = |j: &str| -> Option<usize> {
            if !sources.contains_key(j) {
                return None;
            }
            if !held
                .get(j)
                .is_some_and(|hs| hs.iter().any(|(_, l)| l == layer))
            {
                return None;
            }
            pieces.get(j).copied()
        };
        let (small, large) = if a.joins.len() <= b.joins.len() {
            (&a.joins, &b.joins)
        } else {
            (&b.joins, &a.joins)
        };
        if small.len() <= 8 {
            let mut small_pieces = [0_usize; 8];
            let mut count = 0_usize;
            for j in small {
                if let Some(p) = piece_of(j.as_str())
                    && !small_pieces[..count].contains(&p)
                {
                    small_pieces[count] = p;
                    count += 1;
                }
            }
            if count > 0
                && large.iter().any(|j| {
                    piece_of(j.as_str()).is_some_and(|p| small_pieces[..count].contains(&p))
                })
            {
                return true;
            }
        } else {
            let small_pieces: HashSet<usize> =
                small.iter().filter_map(|j| piece_of(j.as_str())).collect();
            if !small_pieces.is_empty()
                && large
                    .iter()
                    .any(|j| piece_of(j.as_str()).is_some_and(|p| small_pieces.contains(&p)))
            {
                return true;
            }
        }
    }
    // Two perpendicular runs on a rail's layer that end at pins of the same
    // rail from opposite sides stay on opposite sides of the rail outside it,
    // with the rail's metal joining them and covering any gap between them.
    if let (Some(a_entries), Some(b_entries)) = (rail_sides.get(&a.owner), rail_sides.get(&b.owner))
        && a_entries.iter().any(|ae| {
            ae.layer == a.layer
                && b_entries
                    .iter()
                    .any(|be| be.source == ae.source && be.layer == b.layer && be.side != ae.side)
        })
    {
        return true;
    }
    // A via's pad that a rail holds within it adds no metal to the rail, so
    // it needs no space from what else of its net touches the rail on that
    // layer.
    !held.is_empty()
        && [(a, b), (b, a)].into_iter().any(|(f, g)| {
            held.get(&f.owner).is_some_and(|hs| {
                hs.iter().any(|(source, layer)| {
                    layer == &f.layer && has_joined_source(&g.joins, sources, source)
                })
            })
        })
}

#[cfg(test)]
#[path = "conductor_tests.rs"]
mod tests;
