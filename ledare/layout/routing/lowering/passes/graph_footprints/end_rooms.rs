// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rooms of the vias' end pads (decisions/routing.md, "The lowering
//! keeps the room of the end pad ..."): the metals that a via keeps them
//! on, the wires that leave it there and what they lead to, the rooms by
//! way and by option, and the stacked vias whose cuts would cross on such a
//! metal.

use std::collections::BTreeSet;

use constraints::Constraints;
use exact::Ordered;
use geometry::Rect;
use graph_rows::landing_layer;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Segment, Via};
use metric::Solver;
use reading::Read;
use results::{CutChoice, Way, way};
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;
use via_rows::{Leaving, OptionRows};

use super::pad_sets::{Pads, stands_at};
use super::{Error, add, of};

/// Whether `n` is a legacy bottom-layer track landing between two vias on
/// `layer`: `Via.on` with its track on `n.bottom` and both track ends vias,
/// where the endpoint vias already hold the track ends' end-pad rooms. Top-layer
/// landings and landings whose track ends include a junction or boundary can
/// sit at a qualifying narrow track end with no other via holding it, so they
/// reserve end-pad room on their track's layer.
fn legacy_bottom_landing(read: &Read, n: &Via, layer: &str) -> bool {
    let Some(on) = n.on.as_option() else {
        return false;
    };
    if landing_layer(n) != Some(layer) || layer != n.bottom {
        return false;
    }
    [&on.first, &on.second].into_iter().all(|end| {
        matches!(
            read.nodes
                .get(end.as_str())
                .and_then(|node| node.kind.as_ref()),
            Some(Kind::Via(_))
        )
    })
}

/// The metals of via `n`'s stack on which it keeps the room of its end
/// pads, bottom up (`room_metals`; decisions/routing.md, "The lowering
/// keeps the room of the end pad ..."): a metal above the PDK's first,
/// which a cut of the via's stack names for the end-pad guideline
/// (`Tech::end_pad_reach`) and the block's `no_end_pads` statements leave
/// (`Read::releases_end_pads`); none of a legacy bottom-layer track between
/// two vias (`legacy_bottom_landing`), nor the metal of the pin or the rail
/// that it stands at, where the line goes on as native metal.
fn room_metals(read: &Read, n: &Via) -> Result<Vec<String>, Error> {
    let tech = read.tech;
    let Some(first) = tech.pdk().layout.metals.first() else {
        return Ok(Vec::new());
    };
    let cuts = &tech.pdk().layout.cuts;
    let net = of(&read.nets, &n.name);
    let at_layer = n.at.as_deref().and_then(|at| {
        read.terminals
            .get(at)
            .map(|t| t.layer.clone())
            .or_else(|| read.rails.contains(at).then(|| n.bottom.clone()))
    });
    let mut layers: Vec<String> = Vec::new();
    for index in tech.stack(&n.bottom, &n.top)? {
        let cut = &cuts[index];
        for layer in cut.below.iter().chain([&cut.above]) {
            if layers.contains(layer)
                || layer == first
                || !tech.is_metal(layer)
                || tech.end_pad_reach(layer, &cut.name)?.is_none()
            {
                continue;
            }
            layers.push(layer.clone());
        }
    }
    Ok(layers
        .into_iter()
        .filter(|layer| {
            !(read.releases_end_pads(&n.name, net, layer)
                || legacy_bottom_landing(read, n, layer)
                || at_layer.as_ref() == Some(layer))
        })
        .collect())
}

/// The wires that leave via `n`, by each metal of its stack on which it
/// keeps the room of its end pads (`room_metals`), bottom up, as the IR
/// states them before the solve (`leaving`; decisions/routing.md, "The
/// lowering keeps the room of the end pad ..."), each with one or more
/// configurations of leaving wires: one configuration of the wires that meet
/// the via's point there (none where none do, as the via's pads may be a line
/// of their own); or, where the via lands on a track on that layer
/// (`landing_layer`), one configuration per track end where the via may stand,
/// with the track's wire leaving that end along the run.
fn leaving(
    read: &Read,
    pad_sets: &Pads,
    n: &Via,
) -> Result<Ordered<String, Vec<Vec<Leaving>>>, Error> {
    let tech = read.tech;
    let mut found: Ordered<String, Vec<Vec<Leaving>>> = Ordered::new();
    let point = of(&read.alias, &n.name);
    for layer in room_metals(read, n)? {
        let least = tech.width(&layer)?;
        let mut wires = Vec::new();
        // The places among them of those that lead to a free end alone, which may
        // stand next to the via, so that the line ends at it.
        let mut ending = Vec::new();
        for s in read.incident.get(point.as_str()).into_iter().flatten() {
            if s.layer != layer {
                continue;
            }
            let (far, open) = reached(read, pad_sets, &n.name, &layer, point, s)?;
            if leads_to_open_end(read, point, s) {
                ending.push(wires.len());
            }
            wires.push(Leaving {
                along: if horizontal(s) { Way::X } else { Way::Y },
                forward: away(read, s, point),
                width: if s.width == 0 { least } else { s.width },
                far,
                open,
            });
        }
        if landing_layer(n) != Some(layer.as_str()) {
            let mut configs = vec![wires.clone()];
            for &end in &ending {
                let without = wires.iter().enumerate().filter(|(k, _)| *k != end);
                configs.push(without.map(|(_, w)| w.clone()).collect());
            }
            if ending.len() > 1 {
                let without = wires
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| !ending.contains(k));
                configs.push(without.map(|(_, w)| w.clone()).collect());
            }
            found.insert(layer, configs);
            continue;
        }
        let track = of(&read.tracks, &n.name);
        let mut configs: Vec<Vec<Leaving>> = Vec::new();
        match &track.run {
            Some(run) => {
                let first_pt = of(&read.alias, &track.ends.0);
                let last_pt = of(&read.alias, &track.ends.1);
                let mut add_horiz =
                    |at_pt: &str, seg: &Segment, forward: bool| -> Result<(), Error> {
                        let mut cfg = wires.clone();
                        let (far, open) = reached(read, pad_sets, &n.name, &layer, at_pt, seg)?;
                        cfg.push(Leaving {
                            along: Way::X,
                            forward,
                            width: if seg.width == 0 { least } else { seg.width },
                            far,
                            open,
                        });
                        configs.push(cfg);
                        Ok(())
                    };
                if let Some(s_right) = run.iter().find(|s| of(&read.alias, &s.start) == first_pt) {
                    add_horiz(first_pt, s_right, true)?;
                }
                if let Some(s_left) = run.iter().find(|s| of(&read.alias, &s.end) == last_pt) {
                    add_horiz(last_pt, s_left, false)?;
                }
                // Check perpendicular branches at every vertex of the track
                // span (both track ends and every interior junction), as the
                // landing may stand at any vertex along its track.
                let along: Vec<&str> = std::iter::once(of(&read.alias, &run[0].start).as_str())
                    .chain(run.iter().map(|s| of(&read.alias, &s.end).as_str()))
                    .collect();
                let lo = along
                    .iter()
                    .position(|&p| p == first_pt.as_str())
                    .unwrap_or(0);
                let hi = along
                    .iter()
                    .position(|&p| p == last_pt.as_str())
                    .unwrap_or(along.len().saturating_sub(1));
                let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
                for &v_pt in &along[lo..=hi] {
                    for w in read.incident.get(v_pt).into_iter().flatten() {
                        if w.layer != layer || horizontal(w) {
                            continue;
                        }
                        // Evaluate each perpendicular branch one-sided so a
                        // short opposite stub at the same vertex cannot mask a
                        // long branch's G13 end-pad reservation.
                        let mut cfg = wires.clone();
                        let (far, open) = reached(read, pad_sets, &n.name, &layer, v_pt, w)?;
                        cfg.push(Leaving {
                            along: Way::Y,
                            forward: away(read, w, v_pt),
                            width: if w.width == 0 { least } else { w.width },
                            far,
                            open,
                        });
                        configs.push(cfg);
                    }
                }
                if configs.is_empty() {
                    configs.push(wires);
                }
            }
            None => {
                let end_pt = of(&read.alias, &track.ends.0);
                let mut cfg = wires;
                for s in read.incident.get(end_pt.as_str()).into_iter().flatten() {
                    if s.layer != layer {
                        continue;
                    }
                    let (far, open) = reached(read, pad_sets, &n.name, &layer, end_pt, s)?;
                    cfg.push(Leaving {
                        along: if horizontal(s) { Way::X } else { Way::Y },
                        forward: away(read, s, end_pt),
                        width: if s.width == 0 { least } else { s.width },
                        far,
                        open,
                    });
                }
                configs.push(cfg);
            }
        }
        found.insert(layer, configs);
    }
    Ok(found)
}

/// Whether segment `s`, which meets `point`, leaves it forward, right or
/// up: its direction from its start, the other way where it ends there.
fn away(read: &Read, s: &Segment, point: &str) -> bool {
    let forward = matches!(
        s.direction.as_known(),
        Some(Direction::RIGHT | Direction::UP)
    );
    if of(&read.alias, &s.start) == point {
        forward
    } else {
        !forward
    }
}

/// The routing on `layer` that wire `s`, which leaves `point`, leads to,
/// along its line from its other end on (`reached`;
/// decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."), as metal that may stand at G13's far station wherever the
/// solve sets it: the spans across the line, about the line, of each wire
/// at its points, as G13 widens it where it is the least wide, one that
/// turns off it as it is drawn past its point by half its width, and of
/// each pad on the layer of each via at its points, in every way and
/// option of its cuts, and of a pin's metal on the layer at its points,
/// which holds the line, as far either side as it is wide; and whether
/// metal of its own may reach any distance below and above the line
/// (`open`): a wire that turns off it, that way, or a rail's or a track's
/// native metal on the layer at its points, either way. Of a run with an open
/// end ([`open_end`]), the pads too of the vias that land on it but `via`, whose
/// room it is, each of which may stand anywhere along it.
#[allow(clippy::type_complexity)]
fn reached(
    read: &Read,
    pad_sets: &Pads,
    via: &str,
    layer: &str,
    point: &str,
    s: &Segment,
) -> Result<(Vec<(i64, i64)>, (bool, bool)), Error> {
    let tech = read.tech;
    let least = tech.width(layer)?;
    let relaxed = tech.relaxed_width(layer)?.unwrap_or(least);
    let along_x = horizontal(s);
    let forward = away(read, s, point);
    let width = |w: &Segment| -> i64 {
        let drawn = if w.width == 0 { least } else { w.width };
        if drawn == least { relaxed } else { drawn }
    };
    let span = |r: &Rect| -> (i64, i64) { if along_x { (r.y0, r.y1) } else { (r.x0, r.x1) } };
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let mut open = (false, false);
    for (name, track) in read.tracks.iter() {
        let on_it = |run: &Vec<Segment>| {
            let (first, last) = (&run[0], &run[run.len() - 1]);
            run.iter().any(|t| t.name == s.name)
                && [&first.start, &last.end]
                    .into_iter()
                    .any(|end| open_end(read, end))
        };
        if name != via && track.run.as_ref().is_some_and(on_it) {
            for p in pads_at(pad_sets, name).filter(|p| p.layer == layer) {
                let found = span(&p.rect);
                if !spans.contains(&found) {
                    spans.push(found);
                }
            }
        }
    }
    let mut came = s;
    let mut from = point.to_string();
    let mut visited: BTreeSet<String> = BTreeSet::from([from.clone()]);
    loop {
        let start = of(&read.alias, &came.start);
        let at = if *start == from {
            of(&read.alias, &came.end).clone()
        } else {
            start.clone()
        };
        if !visited.insert(at.clone()) {
            break;
        }
        for n in &read.graph.nodes {
            let name = proofs::name(n);
            if *of(&read.alias, name) != at {
                continue;
            }
            match &n.kind {
                Some(Kind::Via(v)) => {
                    for p in pads_at(pad_sets, name).filter(|p| p.layer == layer) {
                        let found = span(&p.rect);
                        if !spans.contains(&found) {
                            spans.push(found);
                        }
                    }
                    if landing_layer(v) == Some(layer) {
                        open = (true, true);
                    }
                }
                Some(Kind::Pin(_)) => {
                    // A pin's metal holds the line through its point, so it
                    // stands across the line within its width either side:
                    // at its two furthest, as each between stands within.
                    if let Some(t) = read.terminals.get(name).filter(|t| t.layer == layer) {
                        let (low, high) = span(&t.rect);
                        let width = high - low;
                        for found in [(-width, 0), (0, width)] {
                            if !spans.contains(&found) {
                                spans.push(found);
                            }
                        }
                    } else if read.rails.contains(name) {
                        open = (true, true);
                    }
                }
                _ => {}
            }
        }
        let mut next: Option<&Segment> = None;
        for w in read.incident.get(at.as_str()).into_iter().flatten() {
            if w.layer != layer || w.name == came.name {
                continue;
            }
            // A wire's span about the line, as it is drawn past its point by
            // half its width: one that turns off reaches the other side so.
            let found = about_line(width(w));
            if !spans.contains(&found) {
                spans.push(found);
            }
            if horizontal(w) == along_x {
                if away(read, w, &at) == forward {
                    next = Some(w);
                }
            } else if away(read, w, &at) {
                open.1 = true;
            } else {
                open.0 = true;
            }
        }
        let Some(w) = next else {
            break;
        };
        came = w;
        from = at;
    }
    Ok((spans, open))
}

/// The pads of via `name` about its point, in every way and option of its cuts.
fn pads_at<'p>(pad_sets: &'p Pads, name: &str) -> impl Iterator<Item = &'p Shape> {
    let own = pad_sets.own.get(name).into_iter().flatten();
    let options = pad_sets
        .option_pads
        .get(name)
        .into_iter()
        .flatten()
        .flatten();
    let orientations = (pad_sets.option_orientations.get(name).into_iter())
        .flatten()
        .flatten()
        .flatten();
    let fixed = (pad_sets.fixed_orient_pads.get(name).into_iter())
        .flatten()
        .flatten();
    own.chain(options).chain(orientations).chain(fixed)
}

/// Whether `node` is an end of a run that nothing but what lands up to it holds:
/// a junction that ends one segment, that a via lands between and another node
/// (`Via.on`), and that no distance holds, as the free end that Stick's expansion
/// gives a run beyond whose stops a column may stand
/// (stick/expansion/run/open.rs). The solve stands it as near the run's outermost
/// via as the least area allows.
fn open_end(read: &Read, node: &str) -> bool {
    let junction = matches!(
        read.nodes.get(node).and_then(|n| n.kind.as_ref()),
        Some(Kind::Junction(j)) if !j.reaching
    );
    let distances = &read.graph.distances;
    junction
        && read.incident.get(node).is_some_and(|s| s.len() == 1)
        && !distances
            .iter()
            .any(|d| d.first == node || d.second == node)
        && (read.landings.iter())
            .filter_map(|(_, v)| v.on.as_option())
            .any(|on| on.first == node || on.second == node)
}

/// Whether segment `s`, which leaves `point`, leads straight on to an open end
/// ([`open_end`]) past junctions alone.
fn leads_to_open_end(read: &Read, point: &str, s: &Segment) -> bool {
    let forward = away(read, s, point);
    let mut from = point.to_string();
    let mut came = s;
    loop {
        let start = of(&read.alias, &came.start);
        let at = if *start == from {
            of(&read.alias, &came.end)
        } else {
            start
        };
        if open_end(read, at) {
            return true;
        }
        let through = matches!(
            read.nodes.get(at.as_str()).and_then(|n| n.kind.as_ref()),
            Some(Kind::Junction(_))
        );
        let next = (read.incident.get(at.as_str()).into_iter().flatten())
            .find(|w| w.name != came.name && w.layer == s.layer && horizontal(w) == horizontal(s));
        match next.filter(|w| through && away(read, w, at) == forward) {
            Some(w) => {
                from.clone_from(at);
                came = w;
            }
            None => return false,
        }
    }
}

/// A span `width` wide about the line, its extra nanometer high, as a wire
/// about its point is drawn.
fn about_line(width: i64) -> (i64, i64) {
    (-width.div_euclid(2), width - width.div_euclid(2))
}

/// Via `n`'s rooms of its end pads at its pads `pads` about its point, by
/// the metals that `ends` holds, with the wires that leave it there
/// (`via_rows::end_room`), in their order.
fn rooms_at(
    tech: &Tech,
    n: &Via,
    pads: &[Shape],
    ends: &Ordered<String, Vec<Vec<Leaving>>>,
) -> Result<Ordered<String, Shape>, Error> {
    let mut found = Ordered::new();
    for (layer, configs) in ends.iter() {
        let mut rects: Vec<Rect> = Vec::new();
        let mut net = String::new();
        for at in configs {
            if let Some(room) = via_rows::end_room(tech, n, pads, layer, at)? {
                net = room.net;
                rects.push(room.rect);
            }
        }
        if let Some(bounds) = Rect::bounding(rects) {
            found.insert(layer.clone(), Shape::new(layer, bounds, &net));
        }
    }
    Ok(found)
}

/// Via `n`'s rooms of its end pads (`Pads::end_rooms`), where G13 would draw
/// a pad at its cuts (`leaving`): its pads' at each metal where they have one;
/// of a via whose cuts the solve chooses (`choice`), each way's and each
/// option's, a metal that some way's pads have room on having it in every
/// way, its pads' box there where that way's have none, as footprints
/// whose edges are the solve's where the options differ
/// (`via_rows::choice_footprints`), each option's rows held where it takes
/// that option and the least of them in every pass, as its pads' are. In
/// the draw pass, the rooms that the decide pass read at the option that it
/// took (`held`, by via, none where it read none), which read the routing
/// that the via's wires lead to at every option of its cuts, where the draw
/// pass's choices have one each (`reached`), so that its rooms are the
/// decide pass's (docs/proposals/done/lowering_objective.md, "One derivation").
#[allow(clippy::too_many_arguments)]
pub(super) fn end_rooms<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    pads: &[Shape],
    choice: Option<&CutChoice>,
    held: Option<&Ordered<String, Vec<Shape>>>,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    let joins = BTreeSet::from([alias.clone()]);
    let fixed = |pad_sets: &mut Pads, shapes: Vec<Shape>| {
        if !shapes.is_empty() {
            let fps = shapes
                .iter()
                .map(|s| placing::at(&n.name, &n.name, s, joins.clone()))
                .collect();
            pad_sets.end_rooms.insert(n.name.clone(), fps);
            pad_sets.room_shapes.insert(n.name.clone(), shapes);
            stands_at(&mut pad_sets.room_at, n);
        }
    };
    if let Some(held) = held {
        let shapes = held.get(n.name.as_str()).cloned().unwrap_or_default();
        match choice {
            None => fixed(pad_sets, shapes),
            Some(choice) if !shapes.is_empty() => {
                let by_option = vec![shapes; choice.options.len()];
                chosen_rooms(
                    read,
                    pad_sets,
                    n,
                    choice,
                    by_option,
                    constraints,
                    option_rows,
                )?;
            }
            Some(_) => {}
        }
        return Ok(());
    }
    let ends = leaving(read, pad_sets, n)?;
    if ends.is_empty() {
        return Ok(());
    }
    let Some(choice) = choice else {
        let rooms = rooms_at(tech, n, pads, &ends)?;
        fixed(pad_sets, rooms.iter().map(|(_, s)| s.clone()).collect());
        return Ok(());
    };
    let ways = of(&pad_sets.kind_pads, &n.name).clone();
    let mut by_way: Ordered<Way, Ordered<String, Shape>> = Ordered::new();
    let mut layers: Vec<String> = Vec::new();
    for (way, shapes) in ways.iter() {
        let rooms = rooms_at(tech, n, shapes, &ends)?;
        for (layer, _) in rooms.iter() {
            if !layers.contains(layer) {
                layers.push(layer.clone());
            }
        }
        by_way.insert(*way, rooms);
    }
    if layers.is_empty() {
        return Ok(());
    }
    let mut room_ways: Ordered<Way, Vec<Shape>> = Ordered::new();
    for (way, rooms) in by_way.iter() {
        let shapes = of_way(&ways, *way);
        let mut held = Vec::new();
        for layer in &layers {
            let room = match rooms.get(layer.as_str()) {
                Some(room) => room.clone(),
                None => {
                    let bounds =
                        Rect::bounding(shapes.iter().filter(|s| s.layer == *layer).map(|s| s.rect))
                            .expect("a way's pads on a metal of the via's stack");
                    Shape::new(layer, bounds, &net)
                }
            };
            held.push(room);
        }
        room_ways.insert(*way, held);
    }
    let by_option: Vec<Vec<Shape>> = choice
        .options
        .iter()
        .map(|o| of_way(&room_ways, way(o)).clone())
        .collect();
    pad_sets.room_ways.insert(n.name.clone(), room_ways);
    chosen_rooms(
        read,
        pad_sets,
        n,
        choice,
        by_option,
        constraints,
        option_rows,
    )
}

/// The rooms of the end pads of via `n`, whose cuts the solve chooses by
/// `choice`, by its options (`by_option`, each its rooms about its point)
/// (`chosen_rooms`): footprints whose edges are the solve's where the
/// options differ (`via_rows::choice_footprints`), each option's rows held
/// where it takes that option and the least of them in every pass.
fn chosen_rooms<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    n: &Via,
    choice: &CutChoice,
    by_option: Vec<Vec<Shape>>,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let alias = of(&read.alias, &n.name).clone();
    let net = of(&read.nets, &n.name).clone();
    let (fps, _, rows) =
        via_rows::choice_footprints(&n.name, &net, &by_option, &alias, read.tech.grid(), "room");
    let by = option_rows
        .by
        .get_mut(choice.name.as_str())
        .expect("a choice's options");
    for (k, differences) in rows.iter().enumerate() {
        by[k].extend(differences.iter().cloned());
    }
    for difference in via_rows::edge_bounds(&rows) {
        add(constraints, &difference)?;
    }
    pad_sets.end_rooms.insert(n.name.clone(), fps);
    pad_sets.room_options.insert(n.name.clone(), by_option);
    stands_at(&mut pad_sets.room_at, n);
    Ok(())
}

/// `ways`' shapes of `way`. Panics where it lacks it: a via whose cuts the
/// solve chooses has its pads for each of the kind's ways.
fn of_way(ways: &Ordered<Way, Vec<Shape>>, way: Way) -> &Vec<Shape> {
    ways.get(&way).expect("a way's pads")
}

/// The point at which via `n` stands, as the IR states it, for the vias
/// stacked on it (`stack_point`): its own, or its pin's or junction's
/// (`Read.alias`); of a landing on a track of one via (`Track.run` None),
/// that via's point, so that a chain of such landings, each on the one
/// below, stands at the point of the first via that is none; and of a
/// landing on a track of several vias, which stands wherever between its
/// ends the solve sets it, its own, which the landings on it stand at. A
/// chain that comes back to a via stands at that via, as nothing below it
/// is its point.
fn stack_point<'a>(read: &'a Read, n: &'a Via) -> &'a str {
    let mut at = n.name.as_str();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    while seen.insert(at) {
        let Some(track) = read.tracks.get(at) else {
            return of(&read.alias, at);
        };
        if track.run.is_some() {
            return at;
        }
        at = &track.ends.0;
    }
    at
}

/// The crossed stacks that the rooms of the vias' end pads hold
/// (`crossed_stacks`; decisions/routing.md, "The lowering keeps the room
/// of the end pad ..."): of two vias of one net that the IR stands at one
/// point (`stack_point`), a chain of landings each on the one below at its
/// first via's, the one's top the other's bottom, a metal on
/// which either keeps its room (`room_metals`), each a choice of its own
/// at its cut next to the metal, each pick of the lower's two cuts along
/// one axis and the upper's along the other barred: their pads would cross
/// on the metal, where G13 can pad the ends of neither line, as a same-net
/// corner neck or the same room that two pads want. A choice of one option
/// is barred so too, as a pick of the other's options, and two that the
/// statements give crossed are refused (`via_rows::joint_rows`), each
/// barred pick naming the statement that would release the rooms, every
/// via's that keeps one there. Two vias of one choice take their cuts
/// alike, and no cross; nor does a via whose cut next to the metal the
/// solve doesn't choose, whose one cut's pad is no line.
pub(super) fn crossed_stacks(
    read: &Read,
    pad_sets: &Pads,
    vias: &[Via],
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    let tech = read.tech;
    let cuts = &tech.pdk().layout.cuts;
    for lower in vias {
        let point = stack_point(read, lower);
        let Some((low_choice, low_cuts)) = pad_sets.chosen_of.get(lower.name.as_str()) else {
            continue;
        };
        let metal = &lower.top;
        let net = of(&read.nets, &lower.name);
        // A via's stack has a cut: the reading refuses a via whose layers
        // aren't ordered.
        let below = &cuts[*tech
            .stack(&lower.bottom, &lower.top)?
            .last()
            .expect("a cut")]
        .name;
        if !low_cuts.contains(below) {
            continue;
        }
        for upper in vias {
            if upper.bottom != *metal
                || of(&read.nets, &upper.name) != net
                || stack_point(read, upper) != point
            {
                continue;
            }
            let Some((up_choice, up_cuts)) = pad_sets.chosen_of.get(upper.name.as_str()) else {
                continue;
            };
            let above = &cuts[*tech
                .stack(&upper.bottom, &upper.top)?
                .first()
                .expect("a cut")]
            .name;
            if up_choice.name == low_choice.name || !up_cuts.contains(above) {
                continue;
            }
            let mut keeping: Vec<&str> = Vec::new();
            for v in [lower, upper] {
                if room_metals(read, v)?.contains(metal) {
                    keeping.push(&v.name);
                }
            }
            if keeping.is_empty() {
                continue;
            }
            let why = format!(
                "{} and {}, stacked at one point, take their cuts along one axis on {metal}, as \
                 two along x and two along y would cross there, where G13 pads the ends of \
                 neither line, keeping the rooms of their end pads, which {} would release",
                lower.name,
                upper.name,
                graph_rows::releasing(net, metal, &keeping)
            );
            let at = |option: &[(String, Way)], cut: &str| -> Way {
                option
                    .iter()
                    .find(|(c, _)| c == cut)
                    .map_or_else(|| way(option), |(_, w)| *w)
            };
            for (kl, low) in low_choice.options.iter().enumerate() {
                for (ku, up) in up_choice.options.iter().enumerate() {
                    let ways = (at(low, below), at(up, above));
                    if matches!(ways, (Way::X, Way::Y) | (Way::Y, Way::X)) {
                        option_rows.drop(
                            &vec![(low_choice.name.clone(), kl), (up_choice.name.clone(), ku)],
                            &why,
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
