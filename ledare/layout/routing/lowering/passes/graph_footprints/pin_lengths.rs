// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each exported pin piece as long as the pad of a parent's via that lands
//! on it (`pin_lengths`), a rail's with the segments that continue it as one
//! (`rail_pin_length`).

use std::collections::BTreeSet;

use constraints::Constraints;
use devices::primitives::{self};
use exact::Ordered;
use graph_rows::OverhangEnd;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Segment;
use metric::Solver;
use placing::{Expr, Footprint};
use proofs::{direction, um};
use reading::{Read, RowsHeld};
use routing_ir::horizontal;
use tech::Tech;

use super::{Error, of};

/// The least length along it of a pin piece on `layer`, `wide` across it,
/// that holds the pad on `layer` of a via of one cut from the conductor
/// next above, as a parent lands on the pin (`pin_length`): the pad's
/// shorter side where the piece is as wide as its longer, which the pad
/// then fits either way round, else its longer side where the piece is as
/// wide as its shorter, the pad along the piece, as the lowering lays a
/// parent's pad on a child's pin where only so it fits (`fits_pin`); with
/// the cut and the conductor above, by their names. None where the piece
/// is narrower than the pad either way, which no parent's via lands on
/// whatever its length, or where no conductor stands above `layer`.
fn pin_length(
    tech: &Tech,
    layer: &str,
    wide: i128,
) -> Result<Option<(i128, String, String)>, Error> {
    let conductors = tech.conductors();
    let Some(above) = conductors
        .iter()
        .position(|c| *c == layer)
        .and_then(|i| conductors.get(i + 1))
    else {
        return Ok(None);
    };
    let cut = &tech.pdk().layout.cuts[tech.cut_between(layer, above)?].name;
    let pad = primitives::via_pad(
        tech,
        layer,
        cut,
        primitives::default_horizontal(tech, layer),
    )?;
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    let (w, h) = (span(pad.x0, pad.x1), span(pad.y0, pad.y1));
    let (short, long) = (w.min(h), w.max(h));
    let length = if long <= wide {
        short
    } else if short <= wide {
        long
    } else {
        return Ok(None);
    };
    Ok(Some((length, cut.clone(), (*above).to_string())))
}

/// Each exported pin piece held at least as long along it as the pad of a
/// via from the conductor next above, wherever the piece is wide enough to
/// hold that pad across (`pin_length`), so that a parent lands on it: one
/// difference between the piece's two ends along it, the pad's length less
/// the piece's width, as its wire stands half its width past each end. The
/// piece is the export's segment, or with `run` the straight run that it is
/// in, one width; an export of a terminal alone is the rows', which the
/// lowering draws none of; one with `parts`, a rail's, is held whole
/// (`rail_pin_length`). Each piece's own width
/// says whether it holds the pad, so that two pins that a correspondence
/// pairs are held alike. It depends on no room for a via's cuts, so every
/// pass states it alike, the discovery problem's, the single-cut pass's
/// and the drawing request's, whose check holds its row as any other's; no
/// statement changes it, and the expansion and Stick's check read none of
/// it (decisions/routing.md, "A block whose pins a parent lands on draws
/// its pin columns a via's pad wide, ..."). Where its wire stands past a
/// free end of its run (`overhangs`), the piece is held from that far end,
/// as the pin is drawn to it.
pub(super) fn pin_lengths<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    local_segments: &Ordered<String, Footprint>,
    overhangs: &[OverhangEnd],
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    // The far end past a segment's low or high end, by the segment.
    let far = |segment: &str, high: bool| -> Option<&str> {
        overhangs
            .iter()
            .find(|e| e.segment == segment && e.high == high)
            .map(|e| e.variable.as_str())
    };
    let tech = read.tech;
    // An export's parts are a rail's, a pin of it among them, or a
    // straight run's segments in turn, none a pin (`check_parts`).
    let railed = |e: &&graph_rust_proto::ledare::routing::Export| {
        std::iter::once(&e.segment)
            .chain(&e.parts)
            .any(|m| read.terminals.contains_key(m.as_str()))
    };
    for export in read
        .graph
        .exports
        .iter()
        .filter(|e| !e.parts.is_empty())
        .filter(railed)
    {
        rail_pin_length(read, held_rows, local_segments, export, constraints)?;
    }
    for export in read
        .graph
        .exports
        .iter()
        .filter(|e| e.parts.is_empty() || !railed(e))
    {
        let Some(segment) = read
            .graph
            .segments
            .iter()
            .find(|s| s.name == export.segment)
        else {
            continue;
        };
        // The runs hold every segment; one that none holds is a bug.
        let run = || {
            read.runs
                .iter()
                .find(|r| r.iter().any(|s| s.name == export.segment))
                .expect("a run of every segment")
        };
        let piece: Vec<&Segment> = if export.run {
            run().iter().collect()
        } else if !export.parts.is_empty() {
            // The parts' straight run's segments that they name, in turn
            // along it, as the reading holds them.
            run()
                .iter()
                .filter(|s| s.name == export.segment || export.parts.contains(&s.name))
                .collect()
        } else {
            vec![segment]
        };
        let (first, last) = (piece[0], piece[piece.len() - 1]);
        let wide = placing::wide(tech, first.width, &first.layer)?;
        let Some((length, cut, above)) = pin_length(tech, &first.layer, wide)? else {
            continue;
        };
        let along = if horizontal(first) { "x" } else { "y" };
        let (before, after) = if matches!(direction(first), "right" | "up") {
            (&first.start, &last.end)
        } else {
            (&last.end, &first.start)
        };
        let names: Vec<String> = piece.iter().map(|s| s.name.clone()).collect();
        let reason = format!(
            "pin of {}, {}: {} um long at least, the {cut} pad from {above} that its {} um \
             of {} hold across",
            export.net,
            names.join(", "),
            um(length),
            um(wide),
            first.layer
        );
        let from =
            far(&first.name, false).map_or_else(|| format!("{before}.{along}"), String::from);
        let to = far(&last.name, true).map_or_else(|| format!("{after}.{along}"), String::from);
        constraints.add(&from, &to, length - wide, &reason, &names, "")?;
    }
    Ok(())
}

/// An export with `parts`, a rail's pin and the segments that continue it,
/// held as one pin a pad long along the rail wherever the rail is a pad
/// wide across (`pin_length`): the rectangle that its members cover, from
/// its outer end on one side of the rail to its outer end on the other, as
/// the drawing makes one pin of it (`one_rectangle`). An outer end is the
/// far edge of a member segment that goes that way and that no member goes
/// on from, as a segment that continues the rail runs from its end or from
/// the end of the one before, outward; on a side where none goes, the
/// rail's own end, which moves with the rail's frame along x and with its
/// row along y, as the continuations' anchors do (`anchored_nodes`). A
/// difference for each pair of outer ends, of which there is one on each
/// side unless two members go the same way from different ends, when each
/// is held so. A rail that no segment continues is the rows' alone, which
/// the lowering draws none of, and takes none.
fn rail_pin_length<S: Solver + Clone>(
    read: &Read,
    held_rows: &RowsHeld,
    local_segments: &Ordered<String, Footprint>,
    export: &graph_rust_proto::ledare::routing::Export,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = read.tech;
    let members: Vec<&str> = std::iter::once(export.segment.as_str())
        .chain(export.parts.iter().map(String::as_str))
        .collect();
    let segments: Vec<&Segment> = members
        .iter()
        .filter_map(|m| read.graph.segments.iter().find(|s| s.name == *m))
        .collect();
    // The reading holds a pin of the rail among the members, and every
    // member of one rail, so the first pin's rectangle is the rail's.
    let Some((pin, rail)) = members
        .iter()
        .find_map(|m| read.terminals.get(*m).map(|t| (*m, t)))
    else {
        return Ok(());
    };
    let Some(first) = segments.first() else {
        return Ok(());
    };
    let along_x = horizontal(first);
    let r = rail.rect;
    let (low, high, across) = if along_x {
        (r.x0, r.x1, i128::from(r.y1) - i128::from(r.y0))
    } else {
        (r.y0, r.y1, i128::from(r.x1) - i128::from(r.x0))
    };
    let Some((length, cut, above)) = pin_length(tech, &rail.layer, across)? else {
        return Ok(());
    };
    // The rail's end as a row of the solve: an offset from its frame's x or
    // its row's y, or from 0 where neither moves.
    let bases = if along_x {
        &held_rows.pin_frames
    } else {
        &held_rows.pin_rows
    };
    let base = bases.get(pin).map_or("$zero", String::as_str);
    let at = i128::from(held_rows.rows_at.get(base).copied().unwrap_or(0));
    let rail_end = |edge: i64| Expr::new(base, i128::from(edge) - at);
    // Derive each side's outer end strictly from the resolved continuation
    // anchors leaving this rail (independent of each segment's authored
    // start-to-end orientation or intermediate via aliases), falling back to
    // the rail's own end when no member extends on that side.
    let rail_source = match of(&read.nodes, pin).kind.as_ref() {
        Some(Kind::Pin(p)) => p.source.as_str(),
        _ => return Ok(()),
    };
    let member_set: BTreeSet<&str> = segments.iter().map(|s| s.name.as_str()).collect();
    let mut lows: Vec<Expr> = Vec::new();
    let mut highs: Vec<Expr> = Vec::new();
    for anchor in &read.continuation_anchors {
        if anchor.source != rail_source {
            continue;
        }
        let Some(outermost) = anchor
            .path_segments
            .iter()
            .rev()
            .find(|s| member_set.contains(s.as_str()))
        else {
            continue;
        };
        let f = of(local_segments, outermost);
        match anchor.outward {
            "left" => lows.push(f.x0.clone()),
            "down" => lows.push(f.y0.clone()),
            "right" => highs.push(f.x1.clone()),
            _ => highs.push(f.y1.clone()),
        }
    }
    if lows.is_empty() {
        lows.push(rail_end(low));
    }
    if highs.is_empty() {
        highs.push(rail_end(high));
    }
    let names: Vec<String> = members.iter().map(|m| m.to_string()).collect();
    let reason = format!(
        "pin of {}, {}: {} um long at least, the {cut} pad from {above} that its {} um of {} \
         hold across",
        export.net,
        names.join(", "),
        um(length),
        um(across),
        rail.layer
    );
    for l in &lows {
        for h in &highs {
            constraints.add(
                &l.variable,
                &h.variable,
                length + l.offset - h.offset,
                &reason,
                &names,
                "",
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "pin_lengths_tests.rs"]
mod tests;
