// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cell's edges and its box's, beyond every node's pads and the rooms of
//! its end pads (`cell_edges`) and beyond the wires' far ends past their
//! runs' free ends (`overhang_edges`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rows::OverhangEnd;
use metric::Solver;
use placing::Wide;
use reading::{Read, RowsHeld};
use shapes::Shape;
use tech::Tech;
use via_rows::{OptionRows, Pick};

use super::pad_sets::{Pads, picked};
use super::{Error, add, names, of};

/// Each wire's far end past a free end of its run (`overhangs`) held within
/// the cell's box and within each cell's edge that a boundary reaches
/// (`overhang_edges`), as the edges hold the nodes' pads (graph_rows.rs's
/// `edges`): the end's square about its point, with its margin from an edge
/// where the cell abuts there (`graph_rows::end_margin`). Only along its
/// run, toward the edge that it stands past its node toward, as across the
/// run the end is the node's, whose pads the edges hold.
pub(super) fn overhang_edges<S: Solver + Clone>(
    read: &Read,
    overhangs: &[OverhangEnd],
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    if overhangs.is_empty() {
        return Ok(());
    }
    let abutting: BTreeSet<&str> = read
        .request
        .placed
        .abutting
        .iter()
        .map(|e| e.name())
        .collect();
    for end in overhangs {
        let side = match (end.axis, end.high) {
            ("x", false) => "left",
            ("x", true) => "right",
            (_, false) => "bottom",
            (_, true) => "top",
        };
        let half = floor_div_wide(end.wide, 2);
        for (edge, whose) in [
            (format!("$box.{side}"), "cell's box's"),
            (format!("${side}"), "cell's"),
        ] {
            let boxed = whose == "cell's box's";
            let held = if boxed {
                constraints.cell_box.contains_key(edge.as_str())
            } else {
                constraints.extent.contains_key(edge.as_str())
            };
            if !held {
                continue;
            }
            let margin = if !boxed && abutting.contains(side) {
                graph_rows::end_margin(read.tech, &end.layer, &end.net, end.wide)?
            } else {
                0
            };
            let reason = format!(
                "{}: its wire's far end past {} within the {whose} {side} edge",
                end.segment, end.node
            );
            let named = names(&[end.segment.as_str()]);
            if end.high {
                constraints.add(&end.variable, &edge, half + margin, &reason, &named, "")?;
            } else {
                constraints.add(&edge, &end.variable, half + margin, &reason, &named, "")?;
            }
        }
    }
    Ok(())
}

/// A room of an end pad as the cell's edge holds it (`at_the_edge`): the
/// pad that G13 would draw, without what the room keeps for a line of
/// another net's that G13 widens toward it (`via_rows::widening`), as no
/// line widens beyond the edge.
fn at_the_edge(tech: &Tech, room: Shape) -> Result<Shape, Error> {
    let by = via_rows::widening(tech, &room.layer)?;
    let by = i64::try_from(by).expect("a widening within the rules' 64 bits");
    let r = room.rect;
    Ok(Shape::new(
        &room.layer,
        Rect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by),
        &room.net,
    ))
}

/// The cell's edges, beyond every node's pads, by option where the solve
/// chooses them (`edges`).
pub(super) fn cell_edges<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    pad_sets: &Pads,
    boxed: bool,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
) -> Result<(), Error> {
    // The cell's edges hold each choice's pads at each node where its
    // option holds, an edge being a max of the pads, and always as far as
    // the least of each group's reach, which any way does, read by the
    // groups that the vias form without statements, each alone
    // (`free_groups`).
    let mut by_option: Ordered<String, Vec<Pick>> = Ordered::new();
    for (node, _) in pad_sets.choice_at.iter() {
        let picks = pad_sets
            .choices_at(&[node.as_str()])
            .iter()
            .flat_map(|c| (0..c.options.len()).map(move |k| vec![(c.name.clone(), k)]))
            .collect();
        by_option.insert(node.clone(), picks);
    }
    let mut least: Ordered<String, Vec<Vec<Pick>>> = Ordered::new();
    for (node, _) in pad_sets.choice_at.iter() {
        let groups = via_rows::free_groups(&pad_sets.choices_at(&[node.as_str()]), node)?;
        least.insert(
            node.clone(),
            groups.into_iter().map(|(_, picks)| picks).collect(),
        );
    }
    let mut flat: Ordered<String, Vec<Pick>> = Ordered::new();
    for (n, picks) in by_option.iter() {
        let mut all = picks.clone();
        all.extend(of(&least, n).iter().flatten().cloned());
        flat.insert(n.clone(), all);
    }
    let mut edge_rows: HashMap<String, Vec<Vec<Wide>>> = flat
        .iter()
        .map(|(n, picks)| (n.clone(), vec![Vec::new(); picks.len()]))
        .collect();
    // Each node's pads with the rooms of its vias' end pads, which the
    // edges hold as the pads (decisions/routing.md, "The lowering
    // keeps the room of the end pad ..."). When a via keeps its pad
    // orientation open on a nonrectangular site's layer, exclude that pad
    // from the fixed-offset edge bounds below and bound its symbolic
    // `$pad.*` edges directly against the active cell edges instead.
    let caps_without_orient = |node: &str, pick: Option<&Pick>| -> Vec<Shape> {
        let mut out: Vec<Shape> = pad_sets.fixed_caps(node).cloned().collect();
        let layers = pad_sets.layers.get(node).expect("a node's metals");
        for v in pad_sets.fixed_orient_at.get(node).into_iter().flatten() {
            let orient_layers = pad_sets.orient_layers.get(v.as_str());
            let shapes = &pad_sets
                .fixed_orient_pads
                .get(v.as_str())
                .expect("fixed orient pads")[0];
            out.extend(
                shapes
                    .iter()
                    .filter(|s| {
                        (node == v || layers.contains(&s.layer))
                            && !orient_layers.is_some_and(|ls| ls.contains(&s.layer))
                    })
                    .cloned(),
            );
        }
        for v in pad_sets.choice_at.get(node).into_iter().flatten() {
            let orient_layers = pad_sets.orient_layers.get(v.as_str());
            let choice = &pad_sets
                .chosen_of
                .get(v.as_str())
                .expect("a via's choice")
                .0;
            let k = match pick {
                Some(pick) => match picked(pick, &choice.name) {
                    Some(k) => k,
                    None => continue,
                },
                None => 0,
            };
            let option = &pad_sets
                .option_pads
                .get(v.as_str())
                .expect("a via's pads by option")[k];
            out.extend(
                option
                    .iter()
                    .filter(|s| {
                        (node == v || layers.contains(&s.layer))
                            && !orient_layers.is_some_and(|ls| ls.contains(&s.layer))
                    })
                    .cloned(),
            );
        }
        out
    };
    let mut options: Ordered<String, Vec<Vec<Shape>>> = Ordered::new();
    for (n, picks) in flat.iter() {
        options.insert(
            n.clone(),
            picks
                .iter()
                .map(|pick| -> Result<Vec<Shape>, Error> {
                    let mut caps = if pad_sets.orient_layers.is_empty() {
                        pad_sets.caps_of(n, pick)
                    } else {
                        caps_without_orient(n, Some(pick))
                    };
                    for room in pad_sets.rooms_at(n, Some(pick)) {
                        caps.push(at_the_edge(read.tech, room)?);
                    }
                    Ok(caps)
                })
                .collect::<Result<Vec<_>, Error>>()?,
        );
    }
    let mut caps = if pad_sets.orient_layers.is_empty() {
        pad_sets.caps.clone()
    } else {
        let mut filtered: Ordered<String, Vec<Shape>> = Ordered::new();
        for (node, _) in pad_sets.caps.iter() {
            filtered.insert(node.clone(), caps_without_orient(node, None));
        }
        filtered
    };
    for (node, _) in pad_sets.room_at.iter() {
        let rooms = pad_sets.rooms_at(node, None);
        if !rooms.is_empty() {
            let held = caps.get_mut(node.as_str()).expect("a node's pads");
            for room in rooms {
                held.push(at_the_edge(read.tech, room)?);
            }
        }
    }
    let mut edge_option = |node: &str, i: usize, difference: Wide| {
        edge_rows.get_mut(node).expect("a node's options' rows")[i].push(difference);
    };
    let boundaries: Vec<_> = read.boundaries.iter().map(|(_, b)| b).collect();
    graph_rows::edges(
        read.request,
        constraints,
        &caps,
        &boundaries,
        held_rows.placed,
        Some(&held_rows.rows_at),
        Some(&options),
        Some(&mut edge_option),
        boxed,
        read.tech,
    )?;
    if !pad_sets.orient_layers.is_empty() {
        let abutting: BTreeSet<&str> = read
            .request
            .placed
            .abutting
            .iter()
            .map(|e| e.name())
            .collect();
        for (v, layers) in pad_sets.orient_layers.iter() {
            for layer in layers {
                let Some(fp) = pad_sets
                    .choice_fps
                    .get(v.as_str())
                    .or_else(|| pad_sets.fixed_orient_fps.get(v.as_str()))
                    .and_then(|fps| fps.iter().find(|f| f.layer == *layer))
                else {
                    continue;
                };
                let margin = if !abutting.is_empty() {
                    let mut widest: i128 = 0;
                    if let Some(by_opt) = pad_sets.option_orientations.get(v.as_str()) {
                        for s in by_opt
                            .iter()
                            .flatten()
                            .flatten()
                            .filter(|s| s.layer == *layer)
                        {
                            let w = (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                                .min(i128::from(s.rect.y1) - i128::from(s.rect.y0));
                            widest = widest.max(w);
                        }
                    } else if let Some(orients) = pad_sets.fixed_orient_pads.get(v.as_str()) {
                        for s in orients.iter().flatten().filter(|s| s.layer == *layer) {
                            let w = (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                                .min(i128::from(s.rect.y1) - i128::from(s.rect.y0));
                            widest = widest.max(w);
                        }
                    }
                    if widest > 0 {
                        graph_rows::end_margin(read.tech, layer, &fp.net, widest)?
                    } else {
                        0
                    }
                } else {
                    0
                };
                for (side, axis, outward) in [
                    ("left", "x", false),
                    ("right", "x", true),
                    ("bottom", "y", false),
                    ("top", "y", true),
                ] {
                    for (edge, is_box) in
                        [(format!("$box.{side}"), true), (format!("${side}"), false)]
                    {
                        let held = if is_box {
                            constraints.cell_box.contains_key(edge.as_str())
                        } else {
                            constraints.extent.contains_key(edge.as_str())
                        };
                        if !held {
                            continue;
                        }
                        let keep_margin = if !is_box && abutting.contains(side) {
                            margin
                        } else {
                            0
                        };
                        let whose = if is_box { "cell's box's" } else { "cell's" };
                        let reason = format!("{v} within the {whose} {side} edge");
                        let named = names(&[v.as_str()]);
                        if outward {
                            let expr = if axis == "x" { &fp.x1 } else { &fp.y1 };
                            constraints.add(
                                &expr.variable,
                                &edge,
                                expr.offset + keep_margin,
                                &reason,
                                &named,
                                "",
                            )?;
                        } else {
                            let expr = if axis == "x" { &fp.x0 } else { &fp.y0 };
                            constraints.add(
                                &edge,
                                &expr.variable,
                                -expr.offset + keep_margin,
                                &reason,
                                &named,
                                "",
                            )?;
                        }
                    }
                }
            }
        }
    }
    for (node, picks) in by_option.iter() {
        let rows = edge_rows
            .get(node.as_str())
            .expect("a node's options' rows");
        let mut at = picks.len();
        for group in of(&least, node) {
            let free = &rows[at..at + group.len()];
            at += group.len();
            for difference in via_rows::edge_bounds(free) {
                add(constraints, &difference)?;
            }
        }
        for (pick, differences) in picks.iter().zip(rows) {
            option_rows.of(pick).extend(differences.iter().cloned());
        }
    }
    Ok(())
}
