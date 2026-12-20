// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A `shield`'s check of the written order (stick_format.md, "Each variant
//! checks", "Shields"): at every height of each of the net's columns on m3
//! or above, the nearest metal of its layer on each side that isn't the
//! net's, whose side of the column the written order binds, is the shield's
//! net's and joins one of its rails or is its pin, with no other net's column
//! on a neighbouring metal written between them.
//!
//! The metal whose side the order binds: a column of the layer whose height
//! reaches that height, a join's via there that spans the layer, at its
//! column's place, and a wire's run on the layer there whose end on the
//! column's side is a column. Other metal is `finish`'s to judge.

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::checks::{Index, X, all_straps};
use crate::document::Span;
use crate::facts::Facts;
use crate::variant::*;

/// What stands beside a column at a height: its place, its net, what a
/// diagnostic calls it, and whether it joins a rail of the shield's net.
struct Metal {
    at: X,
    net: String,
    what: String,
    /// The thing whose joining reaches a rail: a column or a wire.
    thing: Id,
}

pub(crate) fn check(
    ix: &Index,
    facts: &Facts,
    net: &str,
    by: &str,
    range: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let v = ix.variant;
    let level = |layer: &str| Index::level(facts, layer);
    let columns: Vec<Id> = ix
        .column
        .keys()
        .copied()
        .filter(|&c| {
            let column = v.column(c);
            column.net == net && level(&column.layer).is_some_and(|l| l >= 2)
        })
        .collect();
    if columns.is_empty() {
        diagnostics.push(Diagnostic::new(
            range,
            format!("{net:?} has no column on m3 or above for a shield to stand beside"),
        ));
        return;
    }
    let grounded = grounded(ix, by);
    for column in columns {
        let (decl_f, _) = ix.column[&column];
        let at = ix.column[&column];
        let layer = v.column(column).layer.clone();
        // When `column` lands solely in one foreign frame `lf`, evaluate its
        // shield coverage across `lf`'s heights (matching `Bound::Columns`),
        // while still checking any in-between metal whose height against `lf`
        // cannot be ruled out. When `column` has foreign landings outside a
        // single shared foreign frame (multi-foreign or mixed own-and-foreign),
        // check every line of `decl_f` that `reaches_line` cannot rule out.
        let (eval_f, span, filter_vertical) = match ix.foreign_only_frame(column) {
            Some(Some(lf)) => (lf, ix.span_in_frame(column, lf), false),
            Some(None) => (decl_f, ix.span.get(&column).copied(), true),
            None if ix.has_foreign_landing(column) => (decl_f, ix.effective_span(column), true),
            None => (decl_f, ix.span.get(&column).copied(), false),
        };
        let Some((top, bottom)) = span else {
            continue;
        };
        let lines = &ix.lines[eval_f];
        if lines.is_empty() {
            continue;
        }
        let top = top.max(0) as usize;
        let bottom = (bottom.max(0) as usize).min(lines.len().saturating_sub(1));
        // One diagnostic for each side of a column.
        let mut reported: BTreeSet<bool> = BTreeSet::new();
        for (h, &line) in lines.iter().enumerate().take(bottom + 1).skip(top) {
            if filter_vertical && !ix.reaches_line(column, line) {
                continue;
            }
            let metal = beside(ix, decl_f, eval_f, h, &layer, column, by);
            for left in [true, false] {
                if reported.contains(&left) {
                    continue;
                }
                let side: Vec<&Metal> = metal
                    .iter()
                    .filter(|m| m.net != net && if left { m.at < at } else { m.at > at })
                    .collect();
                let nearest = if left {
                    side.iter().map(|m| m.at).max()
                } else {
                    side.iter().map(|m| m.at).min()
                };
                let word = if left { "left" } else { "right" };
                let line = v.name(line);
                let problem = match nearest {
                    None => Some(format!(
                        "nothing of {by:?} stands at its {word} on {layer} at {line} that the \
                         written order binds"
                    )),
                    Some(place) => {
                        let nearest: Vec<&&Metal> = side.iter().filter(|m| m.at == place).collect();
                        if let Some(other) = nearest.iter().find(|m| m.net != by) {
                            Some(format!(
                                "the nearest metal at its {word} on {layer} at {line} is {}, on {:?}",
                                other.what, other.net
                            ))
                        } else if let Some(loose) =
                            nearest.iter().find(|m| !grounded.contains(&m.thing))
                        {
                            Some(format!(
                                "{} at its {word} at {line} joins no rail of {by:?} and isn't its pin",
                                loose.what
                            ))
                        } else {
                            between(ix, facts, eval_f, h, &layer, at, place, net, by)
                        }
                    }
                };
                if let Some(problem) = problem {
                    reported.insert(left);
                    diagnostics.push(Diagnostic::new(
                        range,
                        format!("{by:?} doesn't shield {}: {problem}", v.name(column)),
                    ));
                }
            }
        }
    }
}

/// The metal on `layer` at the height `h` of `eval_f` whose side of
/// `column` (declared in `decl_f`) the written order binds. A column, via, or
/// same-frame wire endpoint of the shield's own net `by` counts only where it
/// is proven to cover `h` and horizontally bound against `column` on `layer`
/// (`columns_overlap` and `!via_disjoint_from_column`), so shield candidates
/// are credited only where the written order binds them; other nets use
/// `column_may_reach_line_in_frame` so any aggressor whose height against
/// `eval_f`'s line cannot be ruled out is still caught.
fn beside(
    ix: &Index,
    decl_f: usize,
    eval_f: usize,
    h: usize,
    layer: &str,
    column: Id,
    by: &str,
) -> Vec<Metal> {
    let v = ix.variant;
    let line = ix.lines[eval_f][h];
    let layer_filter = [layer.to_string()];
    let mut found = Vec::new();
    for (&other, &at) in &ix.column {
        if other == column || at.0 != decl_f {
            continue;
        }
        let c = v.column(other);
        if c.layer != layer {
            continue;
        }
        let at_height = if c.net == by {
            ix.span_in_frame(other, eval_f)
                .is_some_and(|(t, b)| t <= h as isize && h as isize <= b)
                && !ix
                    .columns_overlap(column, other, Some(&layer_filter))
                    .is_empty()
        } else {
            ix.column_may_reach_line_in_frame(other, eval_f, h)
        };
        if at_height {
            found.push(Metal {
                at,
                net: c.net.clone(),
                what: v.name(other),
                thing: other,
            });
        }
    }
    // Vias at the line (or own-frame aggressor vias whose height against `line`
    // cannot be ruled out) that span the layer, evaluating any merged
    // aligned-rail station's full metal span at its local landing.
    for (&other, landings) in &ix.landings {
        let Some(&at) = ix.column.get(&other) else {
            continue;
        };
        if other == column || at.0 != decl_f {
            continue;
        }
        let c = v.column(other);
        if c.layer == layer {
            continue;
        }
        let bound_shield = c.net != by
            || !ix
                .columns_overlap(column, other, Some(&layer_filter))
                .is_empty();
        for (at_line, via, _) in landings {
            let matches_height = if *at_line == line {
                c.net != by || (bound_shield && !ix.via_disjoint_from_column(*via, column))
            } else {
                c.net != by
                    && ix.line.get(at_line).is_some_and(|&(lf, _)| lf != eval_f)
                    && !ix.via_disjoint_from_line(*via, line)
            };
            if !matches_height {
                continue;
            }
            if ix.station_spans_layer(other, *at_line, layer) {
                found.push(Metal {
                    at,
                    net: c.net.clone(),
                    what: format!("the via of {}", v.name(other)),
                    thing: other,
                });
                break;
            }
        }
    }
    // Wires' runs on the layer, whose ends are columns.
    if let Def::Track(track) = &v.thing(line).def {
        let at = ix.column[&column];
        for &wire in &track.wires {
            let w = v.wire(wire);
            if w.layer != layer {
                continue;
            }
            let joins: Vec<&Join> = w.joins.iter().flat_map(Item::joins).collect();
            let place = |j: Option<&&Join>| -> Option<X> {
                let Some(Join::Via(via)) = j else {
                    return None;
                };
                let end_col = v.via(*via).column;
                let end_at = *ix.column.get(&end_col)?;
                if w.net == by {
                    if ix.via_disjoint_from_column(*via, column) {
                        return None;
                    }
                    if end_at.0 == decl_f
                        && ix
                            .columns_overlap(column, end_col, Some(&layer_filter))
                            .is_empty()
                    {
                        return None;
                    }
                }
                Some(end_at)
            };
            let (first, last) = (place(joins.first()), place(joins.last()));
            let metal = |x: X| Metal {
                at: x,
                net: w.net.clone(),
                what: format!("a wire's run on {}", v.name(line)),
                thing: wire,
            };
            match (first, last) {
                (_, Some(right)) if right < at => found.push(metal(right)),
                (Some(left), _) if left > at => found.push(metal(left)),
                _ => {}
            }
        }
    }
    found
}

/// Why a column of another net than `net` and `by` on a neighbouring metal,
/// written between the column at `from` and the shield at `to`, stands
/// between them at the height `h` of `eval_f`; `None` where none does.
#[allow(clippy::too_many_arguments)]
fn between(
    ix: &Index,
    facts: &Facts,
    eval_f: usize,
    h: usize,
    layer: &str,
    from: X,
    to: X,
    net: &str,
    by: &str,
) -> Option<String> {
    let v = ix.variant;
    let here = Index::level(facts, layer)?;
    let (lo, hi) = (from.min(to), from.max(to));
    ix.column.iter().find_map(|(&other, &at)| {
        let c = v.column(other);
        let level = Index::level(facts, &c.layer)?;
        let neighbouring = level.abs_diff(here) == 1;
        (lo < at
            && at < hi
            && neighbouring
            && c.net != net
            && c.net != by
            && ix.column_may_reach_line_in_frame(other, eval_f, h))
        .then(|| {
            format!(
                "{} on {:?}, on {}, a neighbouring metal, is written between it and its shield",
                v.name(other),
                c.net,
                c.layer
            )
        })
    })
}

/// A node of the graph of what a net's things join: a thing, or a net's
/// contacts (`gate` false) or gate straps in a row or a half.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Thing(Id),
    Set(Of, bool),
}

/// The nodes of a set of contacts or gate straps: the set's, and where it is
/// a whole row's that has halves, each half's too, which it takes.
fn sets(ix: &Index, of: Of, gate: bool) -> Vec<Node> {
    let halves = match &ix.variant.thing(of.band).def {
        Def::Row(row) => row.pattern.right.is_some(),
        Def::Resistors(r) => r.pattern.right.is_some(),
        Def::CapacitorUnits(u) => u.pattern.right.is_some(),
        Def::Cells(c) => c.pattern.right.is_some(),
        _ => false,
    };
    let mut nodes = vec![Node::Set(of, gate)];
    if of.half.is_none() && halves {
        for half in [Half::Left, Half::Right] {
            nodes.push(Node::Set(
                Of {
                    band: of.band,
                    half: Some(half),
                },
                gate,
            ));
        }
    }
    nodes
}

/// The columns and wires of `by` that join a rail of `by`, through what the
/// diagram joins, columns, wires, straps and the contacts and gate straps
/// that they take, or are its pins, or join such a pin: a wire, column or
/// rail that pins `by`, or the contacts of `by` of a row of cells that a
/// `pass_through` passes as the cell's pin of `by`, its cells' own, a row
/// of instances or a subcell's.
fn grounded(ix: &Index, by: &str) -> BTreeSet<Id> {
    let v = ix.variant;
    let mut edges: BTreeMap<Node, BTreeSet<Node>> = BTreeMap::new();
    let mut link = |a: Node, b: Node| {
        edges.entry(a).or_default().insert(b);
        edges.entry(b).or_default().insert(a);
    };
    let mut roots = BTreeSet::new();
    for (index, thing) in v.things.iter().enumerate() {
        let id = Id(index as u32);
        let node = Node::Thing(id);
        match &thing.def {
            Def::Wire(wire) if wire.net == by => {
                if wire.pin.is_some() || v.is_interface_exported(id) {
                    roots.insert(node);
                }
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        Join::Via(via) => link(node, Node::Thing(v.via(*via).column)),
                        Join::Contacts(c) => {
                            for set in sets(ix, c.of, false) {
                                link(node, set);
                            }
                        }
                        Join::Gate(g) => {
                            for set in sets(ix, g.of, true) {
                                link(node, set);
                            }
                        }
                        Join::End(_) => {}
                    }
                }
            }
            Def::Rail(rail) if rail.net == by => {
                roots.insert(node);
                for join in &rail.joins {
                    match join {
                        RailJoin::Via(via) => link(node, Node::Thing(v.via(*via).column)),
                        RailJoin::Contacts(c) => {
                            for set in sets(ix, c.of, false) {
                                link(node, set);
                            }
                        }
                        RailJoin::Gate(g) => {
                            for set in sets(ix, g.of, true) {
                                link(node, set);
                            }
                        }
                    }
                }
            }
            Def::Column(column)
                if column.net == by && (column.pin.is_some() || v.is_interface_exported(id)) =>
            {
                roots.insert(node);
            }
            _ => {}
        }
    }
    for strap in all_straps(v) {
        if strap.net != by {
            continue;
        }
        let nodes: Vec<Node> = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .flat_map(|j| match j {
                StrapJoin::Rail(Landing { rail, .. }) => vec![Node::Thing(*rail)],
                StrapJoin::Via(via) => vec![Node::Thing(v.via(*via).column)],
                StrapJoin::Contacts(c) => sets(ix, c.of, false),
                StrapJoin::Gate(g) => sets(ix, g.of, true),
            })
            .collect();
        for pair in nodes.windows(2) {
            link(pair[0], pair[1]);
        }
        // A strap that is `by`'s pin is a root, as a pinned wire is.
        if strap.pin.is_some() || v.is_interface_strap_exported(strap) {
            roots.extend(nodes.iter().copied());
        }
    }
    for statement in &v.statements {
        if let StatementKind::PassThrough { rows, ports } = &statement.kind
            && ports.iter().any(|port| port == by)
        {
            for &row in rows {
                roots.extend(sets(
                    ix,
                    Of {
                        band: row,
                        half: None,
                    },
                    false,
                ));
            }
        }
    }
    if let Some(iface) = &v.interface {
        fn collect_child_roots(
            ix: &Index,
            expr: &crate::variant::AccessExpr,
            roots: &mut BTreeSet<Node>,
        ) {
            use crate::variant::AccessExpr;
            let v = ix.variant;
            match expr {
                AccessExpr::Site { pin, .. } => {
                    for (index, thing) in v.things.iter().enumerate() {
                        let Def::Cells(cells) = &thing.def else {
                            continue;
                        };
                        let id = Id(index as u32);
                        let in_left = cells.pattern.left.iter().any(|d| d == &pin.device);
                        let in_right = cells
                            .pattern
                            .right
                            .as_ref()
                            .is_some_and(|r| r.iter().any(|d| d == &pin.device));
                        if in_left || in_right {
                            let half = if cells.pattern.right.is_none() {
                                None
                            } else if in_left && !in_right {
                                Some(Half::Left)
                            } else if in_right && !in_left {
                                Some(Half::Right)
                            } else {
                                None
                            };
                            roots.extend(sets(ix, Of { band: id, half }, false));
                        }
                    }
                }
                AccessExpr::ContactSet(set) => {
                    roots.extend(sets(ix, set.of, false));
                }
                AccessExpr::Union { items, .. } => {
                    for item in items {
                        collect_child_roots(ix, item, roots);
                    }
                }
                _ => {}
            }
        }
        for port in &iface.ports {
            if port.name != by {
                continue;
            }
            match &port.body {
                crate::variant::PortBody::Single(expr) => collect_child_roots(ix, expr, &mut roots),
                crate::variant::PortBody::Sites { sites, .. } => {
                    for site in sites {
                        collect_child_roots(ix, &site.access, &mut roots);
                    }
                }
            }
        }
    }
    let mut reached = roots.clone();
    let mut stack: Vec<Node> = roots.into_iter().collect();
    while let Some(node) = stack.pop() {
        for &next in edges.get(&node).into_iter().flatten() {
            if reached.insert(next) {
                stack.push(next);
            }
        }
    }
    reached
        .into_iter()
        .filter_map(|node| match node {
            Node::Thing(id) => Some(id),
            Node::Set(..) => None,
        })
        .collect()
}
