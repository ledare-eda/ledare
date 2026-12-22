// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's withins (`withins`) and distances (`distances`); and the
//! end-aligned withins of a via whose pads may run either way, by each way,
//! which the choice of the way states (`orient_end_withins`).

use std::collections::BTreeSet;

use constraints::Constraints;
use exact::Ordered;
use graph_rust_proto::ledare::routing::within::End as WithinEnd;
use metric::Solver;
use placing::{Expr, Footprint, Wide};
use reading::{Read, RowsHeld};
use shapes::Shape;
use via_rows::OptionRows;

use super::Error;
use super::pad_sets::Pads;

/// Footprint of placed object `name` moving with its frame and row, matching `extents`.
fn object_footprint(read: &Read, held_rows: &RowsHeld, name: &str) -> Footprint {
    let o = read.objects.get(name).expect("an object's box");
    let rect = o.rect;
    let row = held_rows.object_rows.get(name).filter(|r| !r.is_empty());
    let at = row.map_or(0, |r| {
        held_rows.rows_at.get(r.as_str()).copied().unwrap_or(0)
    });
    let across = held_rows
        .object_frames
        .get(name)
        .map_or("$zero", String::as_str);
    let dx = i128::from(held_rows.rows_at.get(across).copied().unwrap_or(0));
    let at = i128::from(at);
    let up = row.map_or("$zero", String::as_str);
    Footprint {
        owner: name.to_string(),
        layer: String::new(),
        net: String::new(),
        x0: Expr::new(across, i128::from(rect.x0) - dx),
        y0: Expr::new(up, i128::from(rect.y0) - at),
        x1: Expr::new(across, i128::from(rect.x1) - dx),
        y1: Expr::new(up, i128::from(rect.y1) - at),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// Evaluates end-aligned (`End::LEFT` / `End::RIGHT`) `within` differences on
/// `via` for one concrete pad orientation `shapes` when `!dry`, returning
/// `(within_index, within_name, diffs)` triples and marking each handled index.
pub(super) fn orient_end_withins(
    read: &Read,
    held_rows: &RowsHeld,
    via: &str,
    shapes: &[Shape],
    dry: bool,
    handled: &mut BTreeSet<usize>,
) -> Result<Vec<(usize, String, Vec<Wide>)>, Error> {
    if dry {
        return Ok(Vec::new());
    }
    let held: Vec<Footprint> = shapes
        .iter()
        .map(|s| placing::at(via, via, s, BTreeSet::new()))
        .collect();
    let mut out = Vec::new();
    for (idx, within) in read.graph.withins.iter().enumerate() {
        if within.item != via || within.points {
            continue;
        }
        if !matches!(
            within.end.as_known(),
            Some(WithinEnd::LEFT | WithinEnd::RIGHT)
        ) {
            continue;
        }
        let object = object_footprint(read, held_rows, &within.object);
        let label = routing_ir::within_labelled(within);
        let diffs = graph_rows::within_differences(
            within,
            &held,
            &object,
            &label,
            &read.widened_by,
            read.tech.grid(),
        )?;
        handled.insert(idx);
        out.push((idx, within.name.clone(), diffs));
    }
    Ok(out)
}

/// The graph's withins, each held in the one solve as the graph's orders
/// are, before them, each difference naming its item and its object, and
/// its within by its name as its source, as a correspondence's rows do, so
/// that a conflict says which within it holds. They are the IR's, which
/// every pass's assembly states, in the discovery problem too, so that the
/// orders' candidates, the keep-off and the arrays' selection read them, as
/// they read the graph's orders; no statement changes them. Each pass
/// states them so that its problem holds every layout that a later pass's
/// does, as a via's pads, and with them a flush end's place, depend on its
/// room for its cuts, which the passes learn in turn
/// (decisions/routing.md, "A column written within a band's ends
/// is held there by the IR's own relation, ..."):
///
/// - a within by its points (`Within.points`), a via's or a junction's
///   point or a segment's two ends' points, alike in every pass, the
///   discovery problem's too, as a point depends on no room
///   (`graph_rows::within_point_differences`);
/// - a segment's wire, its own footprint (`own`), which no room changes,
///   exactly in every pass (`graph_rows::within_differences`);
/// - a via in the single-cut pass (`dry`), which draws every via at one
///   cut before it knows which take two, by its point alone
///   (`graph_rows::within_point_differences`);
/// - a via whose cuts the pass chooses, by each option's own pads, exact,
///   which hold where it takes that option (`option_rows`), and by the
///   least that any of its options asks (`via_rows::edge_bounds`), which
///   holds whichever it takes, in the discovery problem too: its every
///   room's, whatever statements give it, as the pass reads every room
///   (`every_way`); with one option, the draw pass's, its pads exactly;
/// - any other via, whose pads the pass draws as they stay, exactly.
///
/// A via's held shapes are its own pads and cuts (`Pads::own`,
/// `option_pads`) about its point, never what else stands at its node. A
/// within by its points holds no shape, so none of the shapes' forms reads
/// it: it states no option's rows and no bound of the options'
/// (`via_rows::edge_bounds`), and the reading has refused one at an end or
/// on layers (`proofs::checked`).
#[allow(clippy::too_many_arguments)]
pub(super) fn withins<S: Solver + Clone>(
    read: &Read,
    extents: &Ordered<String, Vec<Footprint>>,
    own: &Ordered<String, Vec<Footprint>>,
    pad_sets: &Pads,
    handled_withins: &BTreeSet<usize>,
    option_rows: &mut OptionRows,
    dry: bool,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    for (idx, within) in read.graph.withins.iter().enumerate() {
        if handled_withins.contains(&idx) {
            continue;
        }
        // The reading's check holds the item a via or a segment, or by
        // its points a junction too, and the object one of the
        // placement's (`proofs::checked`): a segment's own footprint is in
        // `own`, a via's pads in `pad_sets`, and an object's box in
        // `extents`.
        let object = extents
            .get(within.object.as_str())
            .and_then(|f| f.first())
            .expect("an object's box");
        let label = routing_ir::within_labelled(within);
        let item = within.item.as_str();
        let exact = |shapes: &[Shape]| -> Result<Vec<Wide>, Error> {
            let held: Vec<Footprint> = shapes
                .iter()
                .map(|s| placing::at(item, item, s, BTreeSet::new()))
                .collect();
            Ok(graph_rows::within_differences(
                within,
                &held,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?)
        };
        let stated: Vec<Wide> = if within.points {
            // A node's x, a via's or a junction's, is `<node>.x`; a
            // segment's ends are two nodes, held equal across a vertical
            // segment and apart along a horizontal one, so both stand
            // within.
            let points = match read.graph.segments.iter().find(|s| s.name == item) {
                Some(s) => vec![format!("{}.x", s.start), format!("{}.x", s.end)],
                None => vec![format!("{item}.x")],
            };
            graph_rows::within_point_differences(within, &points, object, &label, false)
        } else if let Some(wire) = own.get(item) {
            graph_rows::within_differences(
                within,
                wire,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if !dry && pad_sets.option_orientations.contains_key(item) {
            let fps = pad_sets
                .choice_fps
                .get(item)
                .expect("a choice via's footprints");
            graph_rows::within_differences(
                within,
                fps,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if !dry && pad_sets.fixed_orient_fps.contains_key(item) {
            let fps = pad_sets
                .fixed_orient_fps
                .get(item)
                .expect("a multi-orientation via's footprints");
            graph_rows::within_differences(
                within,
                fps,
                object,
                &label,
                &read.widened_by,
                tech.grid(),
            )?
        } else if let Some((choice, _)) = pad_sets.chosen_of.get(item)
            && (!dry || choice.options.len() == 1)
        {
            let options = pad_sets
                .option_pads
                .get(item)
                .expect("a via's pads by option");
            let mut by_option: Vec<Vec<Wide>> = Vec::new();
            for pads in options {
                by_option.push(exact(pads)?);
            }
            if let [only] = by_option.as_slice() {
                only.clone()
            } else {
                let bounds = via_rows::edge_bounds(&by_option);
                for (k, rows) in by_option.into_iter().enumerate() {
                    option_rows.of(&vec![(choice.name.clone(), k)]).extend(rows);
                }
                bounds
            }
        } else if dry {
            graph_rows::within_point_differences(
                within,
                &[format!("{item}.x")],
                object,
                &label,
                true,
            )
        } else {
            exact(pad_sets.own.get(item).expect("a via's own pads"))?
        };
        for d in stated {
            constraints.add(
                &d.before,
                &d.after,
                d.distance,
                &d.reason,
                &d.names,
                &within.name,
            )?;
        }
    }
    Ok(())
}

/// The graph's distances, each held in the one solve as a within by its
/// points is, after the withins and before the orders, its two differences
/// naming its two items, and its distance by its name as their source, so
/// that a conflict says which distance it holds
/// (`graph_rows::distance_differences`). An item's point is a via's, a
/// junction's or a pin's, `<node>.x`, or `<node>.y` across y
/// (`Distance.across_y`), a pin's where the graph's segments meet it, which
/// its window holds within its terminal on both axes, from its row's offset
/// up and down (`windows`), or a segment's start's, which its end shares, as
/// the run holds them equal: a vertical one's x, a horizontal one's y; the
/// reading has refused any other item (`proofs::checked`). A point depends
/// on no room for a via's cuts, so every pass states them alike, the
/// discovery problem's and the single-cut pass's too, and so the orders'
/// candidates, the keep-off and the arrays' selection read them, as they
/// read a within's; no statement changes them. Across y the points of two
/// rows' things, or of two frames', are differences of the rows' offsets,
/// which are the solve's variables where the gaps are free, as every
/// relation of theirs is, so a distance across y bounds the gaps with no
/// code of its own, in the room's solve too, which takes these rows
/// (decisions/routing.md, "Two items of the graph are held at most a
/// distance apart, across x or across y, by the IR's own relation, ...").
pub(super) fn distances<S: Solver + Clone>(
    read: &Read,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    for distance in &read.graph.distances {
        let axis = if distance.across_y { "y" } else { "x" };
        let point = |item: &str| match read.graph.segments.iter().find(|s| s.name == item) {
            Some(s) => format!("{}.{axis}", s.start),
            None => format!("{item}.{axis}"),
        };
        let label = routing_ir::distance_labelled(distance);
        let (first, second) = (point(&distance.first), point(&distance.second));
        for d in
            graph_rows::distance_differences(distance, &first, &second, &label, read.tech.grid())
        {
            constraints.add(
                &d.before,
                &d.after,
                d.distance,
                &d.reason,
                &d.names,
                &distance.name,
            )?;
        }
    }
    Ok(())
}

/// Per-orientation end-aligned `within` differences collected for
/// multi-orientation `access()` landing vias before [`withins`] runs, so
/// [`withins`] skips them (avoiding mixed-variable panics) and
/// [`access_landing_site_containment`] attaches each orientation's exact rows.
#[derive(Default)]
pub(super) struct AccessOrientEndWithins {
    pub(super) fixed: Ordered<String, Vec<Vec<Wide>>>,
    pub(super) choice: Ordered<String, Vec<Vec<Vec<Wide>>>>,
}

pub(super) fn collect_access_orient_end_withins<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    dry: bool,
    handled_withins: &mut BTreeSet<usize>,
    constraints: &mut Constraints<S>,
) -> Result<AccessOrientEndWithins, Error> {
    let mut collected = AccessOrientEndWithins::default();
    if dry || read.graph.accesses.is_empty() || read.pin_sites.is_empty() {
        return Ok(collected);
    }
    for access in &read.graph.accesses {
        if !read.pin_sites.contains_key(access.pin.as_str()) {
            continue;
        }
        let v = access.landing.as_str();
        if let Some(by_opt_orients) = pad_sets.option_orientations.get(v) {
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Vec<Wide>>> = Vec::with_capacity(by_opt_orients.len());
            for orients_k in by_opt_orients {
                let mut per_k = Vec::with_capacity(orients_k.len());
                for shapes in orients_k {
                    let found =
                        orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                    let mut flat = Vec::new();
                    for (idx, wname, diffs) in found {
                        flat.extend(diffs.iter().cloned());
                        by_within
                            .setdefault(idx, || (wname, Vec::new()))
                            .1
                            .push(diffs);
                    }
                    per_k.push(flat);
                }
                orient_end.push(per_k);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            collected.choice.insert(v.to_string(), orient_end);
        } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v) {
            let mut by_within: Ordered<usize, (String, Vec<Vec<Wide>>)> = Ordered::new();
            let mut orient_end: Vec<Vec<Wide>> = Vec::with_capacity(orients.len());
            for shapes in orients {
                let found = orient_end_withins(read, held_rows, v, shapes, dry, handled_withins)?;
                let mut flat = Vec::new();
                for (idx, wname, diffs) in found {
                    flat.extend(diffs.iter().cloned());
                    by_within
                        .setdefault(idx, || (wname, Vec::new()))
                        .1
                        .push(diffs);
                }
                orient_end.push(flat);
            }
            for (_, (wname, per_orient)) in by_within.iter() {
                for d in via_rows::edge_bounds(per_orient) {
                    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, wname)?;
                }
            }
            collected.fixed.insert(v.to_string(), orient_end);
        }
    }
    Ok(collected)
}
