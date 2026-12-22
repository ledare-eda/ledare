// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's copper groups (graph.proto's `CopperGroup`), each proved one
//! conductor by the differences stated so far and joined as one
//! (`copper_groups`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::cover_edge::Side as CoverSide;
use graph_rust_proto::ledare::routing::{CopperGroup, CoverEdge};
use metric::Solver;
use placing::{Expr, Footprint};
use reading::Read;
use shapes::Shape;
use via_rows::OptionRows;

use super::pad_sets::Pads;
use super::wires::{RunKey, Runs, run_least};
use super::{Error, of};

/// The least that `b - a` can be by the differences stated so far
/// (`Apart`): exact where a path of them leads from `a`'s variable to
/// `b`'s; unbounded where none does; and contradictory where they hold no
/// placement at all, which the solve then reports as its conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Apart {
    At(i128),
    Unbounded,
    Contradictory,
}

/// How far apart the differences stated so far hold `b` from `a`, at least
/// (`apart`; `Constraints::distance`).
fn apart<S: Solver + Clone>(constraints: &mut Constraints<S>, a: &Expr, b: &Expr) -> Apart {
    match constraints.distance(&a.variable, &b.variable) {
        Ok(Some(found)) => Apart::At(found + b.offset - a.offset),
        Ok(None) => Apart::Unbounded,
        Err(_) => Apart::Contradictory,
    }
}

/// Whether the differences stated so far hold `b` at least `least` past
/// `a` in every placement (`proved_apart`); Err(()) where they hold no
/// placement at all, of which anything holds.
fn proved_apart<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Expr,
    b: &Expr,
    least: i128,
) -> Result<bool, ()> {
    match apart(constraints, a, b) {
        Apart::At(found) => Ok(found >= least),
        Apart::Unbounded => Ok(false),
        Apart::Contradictory => Err(()),
    }
}

/// Whether the differences stated so far hold `f` and `g` overlapping, by
/// a nanometre at least both ways, in every placement (`proved_overlap`):
/// each one's low edges below the other's high ones. Err(()) as
/// `proved_apart`.
fn proved_overlap<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    f: &Footprint,
    g: &Footprint,
) -> Result<bool, ()> {
    for (low, high) in [
        (&f.x0, &g.x1),
        (&g.x0, &f.x1),
        (&f.y0, &g.y1),
        (&g.y0, &f.y1),
    ] {
        if !proved_apart(constraints, low, high, 1)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The name that the separation proof joins a copper group's shapes by
/// (`Footprint.joins`), one of the lowering's own, as `$` begins none of
/// the graph's.
pub(super) fn copper_token(group: &str) -> String {
    format!("$copper:{group}")
}

/// The edge `side` of a copper group's member `member` on `layer`
/// (`member_edge`): of a segment's own wire (`local_segments`), or of a
/// via's pads there among `footprints`, the outermost where several stand
/// by one variable; refused where a via draws no pad there or its pads
/// stand by different variables, as no edge of the solve's is then theirs.
fn member_edge(
    footprints: &[Footprint],
    local_segments: &Ordered<String, Footprint>,
    group: &str,
    layer: &str,
    member: &str,
    side: CoverSide,
) -> Result<Expr, Error> {
    let pick = |f: &Footprint| -> Expr {
        match side {
            CoverSide::LEFT => f.x0.clone(),
            CoverSide::BOTTOM => f.y0.clone(),
            CoverSide::RIGHT => f.x1.clone(),
            // The reading holds each cover's edges of a known side.
            _ => f.y1.clone(),
        }
    };
    if let Some(wire) = local_segments.get(member) {
        return Ok(pick(wire));
    }
    let low = matches!(side, CoverSide::LEFT | CoverSide::BOTTOM);
    let mut found: Option<Expr> = None;
    for f in footprints
        .iter()
        .filter(|f| f.owner == member && f.layer == layer)
    {
        let edge = pick(f);
        found = Some(match found {
            None => edge,
            Some(held) if held.variable != edge.variable => {
                return Err(Error::Layout(format!(
                    "copper group {group}: {member}'s pads on {layer} stand by different \
                     variables, so no one edge of theirs bounds a cover"
                )));
            }
            Some(held) => {
                let outward = if low {
                    edge.offset < held.offset
                } else {
                    edge.offset > held.offset
                };
                if outward { edge } else { held }
            }
        });
    }
    found.ok_or_else(|| {
        Error::Layout(format!(
            "copper group {group}: {member} draws no pad on {layer}"
        ))
    })
}

/// The area of the union of `shapes` on `layer`, exact (`area_on`).
fn area_on(shapes: &[Shape], layer: &str) -> i128 {
    let rects: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect();
    geometry::union_area(&rects).expect("an area of 128 bits")
}

/// A copper group of the graph as it is proved and joined: the reading, the
/// group, the name that its shapes share (`copper_token`), and the run that
/// each segment is drawn in, by its place among the runs (`run_of`).
struct Group<'a> {
    read: &'a Read<'a>,
    group: &'a CopperGroup,
    token: String,
    run_of: &'a HashMap<&'a str, usize>,
}

impl Group<'_> {
    fn refused(&self, why: String) -> Error {
        Error::Layout(format!("copper group {}: {why}", self.group.name))
    }

    /// The members' footprints on the layer, by their places in `footprints`,
    /// each once, in the members' order: a segment's run's, which its first
    /// segment owns, and a via's pads.
    fn member_shapes(&self, footprints: &[Footprint]) -> Result<Vec<usize>, Error> {
        let layer = &self.group.layer;
        let mut shapes: Vec<usize> = Vec::new();
        for member in &self.group.members {
            let owner = match self.run_of.get(member.as_str()) {
                Some(&i) => &self.read.runs[i][0].name,
                None => member,
            };
            let mut drawn = false;
            for (k, f) in footprints.iter().enumerate() {
                if f.owner != *owner || f.layer != *layer {
                    continue;
                }
                drawn = true;
                if !shapes.contains(&k) {
                    shapes.push(k);
                }
            }
            if !drawn {
                return Err(self.refused(format!("{member} draws no shape on {layer}")));
            }
        }
        Ok(shapes)
    }

    /// The group's covers, each a footprint whose edges are its members'
    /// (`member_edge`).
    fn covers(&self, runs: &Runs) -> Result<Vec<Footprint>, Error> {
        let Group { group, token, .. } = self;
        // The reading holds each edge set, of a member and a side.
        let edge = |field: Option<&CoverEdge>| -> Result<Expr, Error> {
            let edge = field.expect("a cover's edge");
            member_edge(
                &runs.physical,
                &runs.local_segments,
                &group.name,
                &group.layer,
                &edge.member,
                edge.side.as_known().expect("a cover edge's side"),
            )
        };
        let mut covers: Vec<Footprint> = Vec::new();
        for (k, cover) in group.covers.iter().enumerate() {
            // Each cover has its own `$copper:<group>:<k>` geometric identity
            // (so it never aliases a choice via's pads or bypasses separation
            // with an unproved `cover.owner`) and carries its declared owner
            // in `of` for extents, orders, sides, keep-off and drawing.
            covers.push(Footprint {
                owner: format!("{token}:{k}"),
                layer: group.layer.clone(),
                net: group.net.clone(),
                x0: edge(cover.left.as_option())?,
                y0: edge(cover.bottom.as_option())?,
                x1: edge(cover.right.as_option())?,
                y1: edge(cover.top.as_option())?,
                joins: BTreeSet::from([token.clone()]),
                of: vec![cover.owner.clone()],
            });
        }
        Ok(covers)
    }

    /// Each cover at least a nanometre across both ways, and the shapes,
    /// `members` and `covers`, one piece, in every placement: the first refusal
    /// where not, none where so, and anything, Err(()), where no placement
    /// holds.
    fn unproven<'f, S: Solver + Clone>(
        &self,
        members: impl Iterator<Item = &'f Footprint>,
        covers: &'f [Footprint],
        constraints: &mut Constraints<S>,
    ) -> Result<Option<Error>, ()> {
        for (k, cover) in covers.iter().enumerate() {
            for (low, high, way) in [
                (&cover.x0, &cover.x1, "left to right"),
                (&cover.y0, &cover.y1, "bottom to top"),
            ] {
                if !proved_apart(constraints, low, high, 1)? {
                    return Ok(Some(self.refused(format!(
                        "its cover {k}, owned by {}, isn't proved to span {way} in every \
                         placement: its edges, as the solve may place them, may meet or cross",
                        cover.object()
                    ))));
                }
            }
        }
        let all: Vec<&Footprint> = members.chain(covers).collect();
        let mut reached = vec![false; all.len()];
        reached[0] = true;
        let mut pending = vec![0];
        while let Some(i) = pending.pop() {
            for j in 0..all.len() {
                if !reached[j] && proved_overlap(constraints, all[i], all[j])? {
                    reached[j] = true;
                    pending.push(j);
                }
            }
        }
        Ok(reached.iter().position(|r| !r).map(|j| {
            self.refused(format!(
                "{}'s shape on {} isn't proved to overlap the group's others, nor through them, in \
                 every placement and every way of the vias' cuts, as one conductor's shapes do",
                all[j].object(),
                self.group.layer
            ))
        }))
    }

    /// Joined: the members' shapes, `shapes` among the footprints, and their
    /// runs' segments' own, by the name that the covers have.
    fn join(&self, shapes: &[usize], runs: &mut Runs) {
        for &k in shapes {
            runs.physical[k].joins.insert(self.token.clone());
        }
        for member in &self.group.members {
            if let Some(&i) = self.run_of.get(member.as_str()) {
                for s in &self.read.runs[i] {
                    runs.local_segments
                        .get_mut(s.name.as_str())
                        .expect("a segment's footprint")
                        .joins
                        .insert(self.token.clone());
                }
            }
        }
    }

    /// Whether some one metal of the group's, without its waived runs, meets
    /// its layer's minimum area. Only runs with an independent area guarantee
    /// (`area_backed`) count, never waived runs.
    fn meets_area<S: Solver + Clone>(
        &self,
        pad_sets: &Pads,
        area_backed: &BTreeSet<usize>,
        covers: &[Footprint],
        constraints: &mut Constraints<S>,
    ) -> Result<bool, Error> {
        let Group { read, group, .. } = self;
        let layer = group.layer.as_str();
        let need = i128::from(read.tech.area(layer)?);
        if group.members.iter().any(|m| {
            self.run_of
                .get(m.as_str())
                .is_some_and(|i| area_backed.contains(i))
        }) {
            return Ok(true);
        }
        let native = |node: &str| {
            read.native_area
                .contains(&(of(&read.alias, node).clone(), group.layer.clone()))
        };
        for member in &group.members {
            let meets = match self.run_of.get(member.as_str()) {
                Some(&i) => read.runs[i]
                    .iter()
                    .any(|s| native(&s.start) || native(&s.end)),
                None => {
                    native(member)
                        || least_pads_area(pad_sets, member, layer).is_some_and(|a| a >= need)
                }
            };
            if meets {
                return Ok(true);
            }
        }
        for cover in covers {
            let across = (
                apart(constraints, &cover.x0, &cover.x1),
                apart(constraints, &cover.y0, &cover.y1),
            );
            if let (Apart::At(w), Apart::At(h)) = across
                && w > 0
                && h > 0
                && w * h >= need
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The least area on `layer` of a via's pads in every way and feasible
/// orientation of its cuts, where the solve chooses them, else as they stand.
fn least_pads_area(pad_sets: &Pads, via: &str, layer: &str) -> Option<i128> {
    if let Some(turning) = pad_sets.turning(via) {
        return turning
            .ways
            .iter()
            .flatten()
            .map(|o| area_on(o, layer))
            .min();
    }
    match pad_sets.option_pads.get(via) {
        Some(options) => options.iter().map(|o| area_on(o, layer)).min(),
        None => pad_sets.own.get(via).map(|p| area_on(p, layer)),
    }
}

/// Each copper group of the graph (graph.proto's `CopperGroup`; the
/// reading's `copper_groups_checked`) proved one conductor in every
/// placement and joined as one (`copper_groups`; decisions/routing.md, "A
/// copper group is drawn as one conductor only where the lowering proves
/// it one, ..."): its members' shapes on its layer, a member segment's
/// straight run's and a member via's pads (its options' bounds where the
/// solve chooses its cuts), and its covers, each a footprint of its owner's
/// whose edges are its members' (`member_edge`). Before any is joined, the
/// differences stated so far must hold each cover at least a nanometre
/// across both ways, and the shapes overlapping one another, two by two,
/// into one piece (`proved_overlap`), in every placement: so the group is
/// one conductor whatever the solve and the cut choices make of it, which a
/// pass that states more only keeps. Where the differences hold no
/// placement, the solve reports that, and the group is joined as stated.
/// Its shapes then share one name among their joins (`copper_token`), the
/// runs' segments' own footprints too, so that the separation proof takes
/// them as one conductor and the fills close a gap between two of them
/// (`proofs::one_conductor`, `realization::filled`); the covers join the
/// footprints, which the orders, their completion, the keep-off and the
/// drawing read, and each run that a group's `area_waived` names a segment
/// of (`waived`) is granted its group's area where some other metal of a
/// group that names it meets its layer's minimum area alone: a member run
/// that isn't waived, which meets it with its ends' pads; a member via's
/// pads in every option; native metal that a member stands on
/// (`Read::native_area`); or a cover proved as large. Else it is held as
/// long as its own pads need (`run_least`). Refused, in the group's words,
/// where a proof fails.
pub(super) fn copper_groups<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    runs: &mut Runs,
) -> Result<(), Error> {
    if read.graph.copper_groups.is_empty() {
        return Ok(());
    }
    let mut run_of: HashMap<&str, usize> = HashMap::new();
    for (i, run) in read.runs.iter().enumerate() {
        for s in run {
            run_of.insert(s.name.as_str(), i);
        }
    }
    // The runs that each group grants its other metal's area.
    let mut granted: BTreeSet<usize> = BTreeSet::new();
    for group in &read.graph.copper_groups {
        let group = Group {
            read,
            group,
            token: copper_token(&group.name),
            run_of: &run_of,
        };
        let shapes = group.member_shapes(&runs.physical)?;
        let covers = group.covers(runs)?;
        let members = shapes.iter().map(|&k| &runs.physical[k]);
        if let Ok(Some(refusal)) = group.unproven(members, &covers, constraints) {
            return Err(refusal);
        }
        group.join(&shapes, runs);
        if group.meets_area(pad_sets, &runs.area_backed, &covers, constraints)? {
            for w in &group.group.area_waived {
                granted.insert(*run_of.get(w.as_str()).expect("a segment's run"));
            }
        }
        runs.physical.extend(covers);
    }
    let mut least_lengths: HashMap<RunKey, i128> = HashMap::new();
    for w in runs.waived.iter().filter(|w| !granted.contains(&w.run)) {
        run_least(
            read,
            pad_sets,
            constraints,
            option_rows,
            &mut least_lengths,
            &read.runs[w.run],
            (&w.from, &w.to),
            w.overhung,
        )?;
    }
    Ok(())
}
