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

/// The sides on which the cell abuts others.
fn abutting<'a>(read: &'a Read) -> BTreeSet<&'a str> {
    read.request
        .placed
        .abutting
        .iter()
        .map(|e| e.name())
        .collect()
}

/// An edge of the cell's on a side: its variable (`name`), of the cell's box
/// (`boxed`) or of the cell, and which of them a reason says (`whose`).
struct Edge {
    name: String,
    boxed: bool,
    whose: &'static str,
}

/// The edges on `side` that the solve holds: the cell's box's, then the
/// cell's.
fn held_edges<S: Solver + Clone>(constraints: &Constraints<S>, side: &str) -> Vec<Edge> {
    let boxed = Edge {
        name: format!("$box.{side}"),
        boxed: true,
        whose: "cell's box's",
    };
    let cell = Edge {
        name: format!("${side}"),
        boxed: false,
        whose: "cell's",
    };
    let mut held = Vec::new();
    if constraints.cell_box.contains_key(boxed.name.as_str()) {
        held.push(boxed);
    }
    if constraints.extent.contains_key(cell.name.as_str()) {
        held.push(cell);
    }
    held
}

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
    let abutting = abutting(read);
    for end in overhangs {
        let side = match (end.axis, end.high) {
            ("x", false) => "left",
            ("x", true) => "right",
            (_, false) => "bottom",
            (_, true) => "top",
        };
        let half = floor_div_wide(end.wide, 2);
        for Edge {
            name: edge,
            boxed,
            whose,
        } in held_edges(constraints, side)
        {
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

/// The ways that the vias at a node may take their cuts, by which the cell's
/// edges hold their pads. The cell's edges hold each choice's pads at each
/// node where its option holds, an edge being a max of the pads (`by_option`,
/// each option of each choice), and always as far as the least of each
/// group's reach, which any way does, read by the groups that the vias form
/// without statements, each alone (`least`; `free_groups`).
struct NodePicks {
    by_option: Vec<Pick>,
    least: Vec<Vec<Pick>>,
}

impl NodePicks {
    fn of(pad_sets: &Pads, node: &str) -> Result<NodePicks, Error> {
        let choices = pad_sets.choices_at(&[node]);
        let by_option = choices
            .iter()
            .flat_map(|c| (0..c.options.len()).map(move |k| vec![(c.name.clone(), k)]))
            .collect();
        let least = via_rows::free_groups(&choices, node)?
            .into_iter()
            .map(|(_, picks)| picks)
            .collect();
        Ok(NodePicks { by_option, least })
    }

    /// Every pick, those of the options and then each group's.
    fn all(&self) -> impl Iterator<Item = &Pick> {
        self.by_option.iter().chain(self.least.iter().flatten())
    }
}

/// The pads at `node`, which stand at fixed offsets from their vias, as the
/// cell's edges hold them: a via's whose cuts the solve chooses at the option
/// that `pick` names, none where it names none, or without a pick at its
/// first. When a via keeps its pad orientation open on a nonrectangular
/// site's layer, exclude that pad: `turning_pads_edges` bounds its symbolic
/// `$pad.*` edges directly against the active cell edges instead.
fn caps_at_offsets(pad_sets: &Pads, node: &str, pick: Option<&Pick>) -> Vec<Shape> {
    if pad_sets.orient_layers.is_empty() {
        return match pick {
            Some(pick) => pad_sets.caps_of(node, pick),
            None => of(&pad_sets.caps, node).clone(),
        };
    }
    let mut out: Vec<Shape> = pad_sets.fixed_caps(node).cloned().collect();
    let layers = pad_sets.layers.get(node).expect("a node's metals");
    let mut stand = |v: &String, shapes: &[Shape]| {
        let orient_layers = pad_sets.orient_layers.get(v.as_str());
        out.extend(
            shapes
                .iter()
                .filter(|s| {
                    (node == v || layers.contains(&s.layer))
                        && !orient_layers.is_some_and(|ls| ls.contains(&s.layer))
                })
                .cloned(),
        );
    };
    for v in pad_sets.fixed_orient_at.get(node).into_iter().flatten() {
        let ways = pad_sets
            .fixed_orient_pads
            .get(v.as_str())
            .expect("fixed orient pads");
        stand(v, &ways[0]);
    }
    for v in pad_sets.choice_at.get(node).into_iter().flatten() {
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
        let options = pad_sets
            .option_pads
            .get(v.as_str())
            .expect("a via's pads by option");
        stand(v, &options[k]);
    }
    out
}

/// The pads whose edges are the solve's own, as their vias keep their
/// orientation open (`Pads::orient_layers`), within the cell's box and within
/// each cell's edge that a boundary reaches, with the margin of the widest
/// such pad from an edge where the cell abuts there
/// (`graph_rows::end_margin`).
fn turning_pads_edges<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let abutting = abutting(read);
    for (v, layers) in pad_sets.orient_layers.iter() {
        let Some(turning) = pad_sets.turning(v) else {
            continue;
        };
        for layer in layers {
            let Some(fp) = turning.fps.iter().find(|f| f.layer == *layer) else {
                continue;
            };
            // How wide a pad there is across its shorter side, the most.
            let widest = turning
                .ways
                .iter()
                .flatten()
                .flatten()
                .filter(|s| s.layer == *layer)
                .map(|s| {
                    (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                        .min(i128::from(s.rect.y1) - i128::from(s.rect.y0))
                })
                .max()
                .unwrap_or(0);
            let margin = if !abutting.is_empty() && widest > 0 {
                graph_rows::end_margin(read.tech, layer, &fp.net, widest)?
            } else {
                0
            };
            for (side, end, outward) in [
                ("left", &fp.x0, false),
                ("right", &fp.x1, true),
                ("bottom", &fp.y0, false),
                ("top", &fp.y1, true),
            ] {
                for edge in held_edges(constraints, side) {
                    let keep_margin = if !edge.boxed && abutting.contains(side) {
                        margin
                    } else {
                        0
                    };
                    let reason = format!("{v} within the {} {side} edge", edge.whose);
                    let named = names(&[v.as_str()]);
                    let (before, after, distance) = if outward {
                        (&end.variable, &edge.name, end.offset + keep_margin)
                    } else {
                        (&edge.name, &end.variable, -end.offset + keep_margin)
                    };
                    constraints.add(before, after, distance, &reason, &named, "")?;
                }
            }
        }
    }
    Ok(())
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
    let mut picks_at: Ordered<String, NodePicks> = Ordered::new();
    for (node, _) in pad_sets.choice_at.iter() {
        picks_at.insert(node.clone(), NodePicks::of(pad_sets, node)?);
    }
    let mut edge_rows: HashMap<String, Vec<Vec<Wide>>> = picks_at
        .iter()
        .map(|(n, picks)| (n.clone(), vec![Vec::new(); picks.all().count()]))
        .collect();
    // Each node's pads with the rooms of its vias' end pads, which the
    // edges hold as the pads (decisions/routing.md, "The lowering
    // keeps the room of the end pad ...").
    let mut options: Ordered<String, Vec<Vec<Shape>>> = Ordered::new();
    for (n, picks) in picks_at.iter() {
        let by_pick = picks
            .all()
            .map(|pick| {
                let mut caps = caps_at_offsets(pad_sets, n, Some(pick));
                for room in pad_sets.rooms_at(n, Some(pick)) {
                    caps.push(at_the_edge(read.tech, room)?);
                }
                Ok(caps)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        options.insert(n.clone(), by_pick);
    }
    let mut caps: Ordered<String, Vec<Shape>> = Ordered::new();
    for (node, _) in pad_sets.caps.iter() {
        caps.insert(node.clone(), caps_at_offsets(pad_sets, node, None));
    }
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
    turning_pads_edges(read, pad_sets, constraints)?;
    for (node, picks) in picks_at.iter() {
        let rows = edge_rows
            .get(node.as_str())
            .expect("a node's options' rows");
        let mut at = picks.by_option.len();
        for group in &picks.least {
            let free = &rows[at..at + group.len()];
            at += group.len();
            for difference in via_rows::edge_bounds(free) {
                add(constraints, &difference)?;
            }
        }
        for (pick, differences) in picks.by_option.iter().zip(rows) {
            option_rows.of(pick).extend(differences.iter().cloned());
        }
    }
    Ok(())
}
