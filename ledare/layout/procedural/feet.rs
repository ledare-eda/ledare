// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A capacitor unit's foot, the end of its leg, which the rows place as the
//! unit's terminal b (`<row>.<capacitor>.b.<k>`, docs/layout.md, "Rows of
//! capacitor units"), and what holds a pad off its own plate
//! (proposals/done/expressivity_gaps.md, "What holds a pad off its own plate").
//! The lowering takes a pad and the plate that a stub joins it to as one
//! conductor, and its last proof keeps no space between a shape and a
//! netless bound that it overlaps, so an order against the row's bound is
//! what holds the pad the plate's space from the plate as its decks take
//! it; the host holds a script to one:
//!
//! - at its call, a via that stands on a foot, and an access or a collector
//!   that escapes from one, whose via the lowering stands as near as it
//!   lets it ([`at_foot`]);
//! - after the run, each segment that leaves a foot, a stub, which ends at a
//!   via, or at a point that a via stands at whose stack takes the bottom
//!   plates' metal, at an end of it or within it, that one order holds
//!   beyond the row's bound, on its legs' side: an order that names the
//!   bound and, next to it, the via or a segment that ends at the via or at
//!   the point that it stands at, that orders their shapes with their
//!   pads (no `own`), from the top down with the via below the bound where
//!   the legs leave down, above it where they leave up, on every layer or
//!   on the bottom plates' ([`check`]). The lowering holds apart only an
//!   order's neighbours, each two by the space of the metal that both stand
//!   on, so a thing between the bound and the via, a shield on other metal,
//!   or a chain of orders through a third thing, holds nothing on the
//!   plates' metal.

use graph_rust_proto::ledare::routing::spatial_order::Direction;
use procedural_host::Diagnostic;
use rows::native::Native;

use crate::host::Inputs;
use crate::recorder::{Declared, Recorder};
use crate::things::{Kind, Thing, Via};

/// The row of capacitor units whose foot the rows' pin `source` is, and
/// whether its legs leave down; None of any other pin.
pub(crate) fn foot<'r>(rows: &'r [Declared], source: &str) -> Option<(&'r str, bool)> {
    let parts: Vec<&str> = source.split('.').collect();
    let [row, _, "b", _] = parts.as_slice() else {
        return None;
    };
    let declared = rows.iter().find(|r| r.name == *row)?;
    let Native::CapacitorUnits(units) = &declared.row else {
        return None;
    };
    Some((declared.name.as_str(), units.legs.str() != Some("up")))
}

/// The order that a script states to hold a via `via` beyond the bound of
/// the row `row`, whose legs leave down where `down`, as a refusal names it.
fn wanted(row: &str, via: &str, down: bool) -> String {
    if down {
        format!("above(bound({row:?}), {via})")
    } else {
        format!("above({via}, bound({row:?}))")
    }
}

/// Why `word` can't stand at, or escape from, the terminal `name` at the
/// rows' pin `source`, a foot of the row `row`, whose legs leave down where
/// `down`; None where `source` is no foot.
pub(crate) fn at_foot(rows: &[Declared], word: &str, name: &str, source: &str) -> Option<String> {
    let (row, down) = foot(rows, source)?;
    Some(format!(
        "`{word}` stands a via's pad on `{name}`, the foot of a unit of `{row}` (`{source}`), \
         where it stands within the plate's space of its own plate, as the decks take the plate \
         to reach to the foot: leave the foot by a segment on its metal, `segment(..., {name}, \
         via, ...)`, to a via that an order holds beyond the row's bound, `{}`",
        wanted(row, "via", down)
    ))
}

/// Why `order`, of `items` from the top down where `downward` and else
/// left to right, on `layers`, of its items' own shapes where `own`, named
/// `name`, holds no via of `held` beyond `bound` on `layer`, the bottom
/// plates' metal, where the legs leave down where `down`; None where it
/// does, or where it names no `bound` or none of `held`. The lowering holds
/// apart only an order's neighbours, each two by the space of the metal
/// that both stand on (routing/lowering/passes/graph_rows.rs), so one of `held`
/// stands next to `bound`: a shield between them, on other metal, holds
/// nothing on `layer`.
#[allow(clippy::too_many_arguments)]
fn failing(
    name: &str,
    items: &[String],
    downward: bool,
    layers: &[String],
    own: bool,
    bound: &str,
    held: &[&str],
    layer: &str,
    down: bool,
) -> Option<String> {
    let b = items.iter().position(|i| i == bound)?;
    let places: Vec<usize> = (0..items.len())
        .filter(|&k| held.contains(&items[k].as_str()))
        .collect();
    let nearest = places.iter().copied().min_by_key(|&k| k.abs_diff(b))?;
    if own {
        return Some(format!(
            "the order `{name}` is of its things' own shapes (`own = True`), which leaves their \
             pads out, the via's pad among them"
        ));
    }
    if !downward {
        return Some(format!(
            "the order `{name}` orders them left to right, which holds nothing of where the via \
             stands below or above the bound"
        ));
    }
    let v = nearest;
    if v.abs_diff(b) > 1 {
        let between: Vec<String> = items[b.min(v) + 1..b.max(v)]
            .iter()
            .map(|i| format!("`{i}`"))
            .collect();
        return Some(format!(
            "the order `{name}` puts {} between the bound and `{}`, and an order holds apart only \
             the things next to each other in it, each two on the metal that both stand on, \
             which may leave out {layer}",
            between.join(", "),
            items[v]
        ));
    }
    if (v > b) != down {
        let (side, legs) = if down {
            ("above", "down")
        } else {
            ("below", "up")
        };
        return Some(format!(
            "the order `{name}` puts `{}` {side} the bound, where the row's legs leave it {legs}",
            items[v]
        ));
    }
    if !layers.is_empty() && !layers.iter().any(|l| l == layer) {
        return Some(format!(
            "the order `{name}` holds them on {} alone, not on {layer}, the bottom plates' metal, \
             where the via's pad stands",
            layers.join(", ")
        ));
    }
    None
}

/// Whether the via `via`, of a stack of metals from its bottom to its top,
/// stands on `layer` among `metals`, the PDK's from the bottom up: at its
/// ends or between them, as the lowering takes each metal of a stack.
fn stands_on(metals: &[String], via: &Via, layer: &str) -> bool {
    let rank = |m: &str| metals.iter().position(|n| n == m);
    match (rank(&via.bottom), rank(layer), rank(&via.top)) {
        (Some(bottom), Some(at), Some(top)) => bottom <= at && at <= top,
        _ => via.bottom == layer || via.top == layer,
    }
}

/// Each stub that leaves a foot of `recorder`'s rows of capacitor units
/// whose via no order holds beyond the row's bound, and each that ends at
/// no via, nor at a point that one stands at with a pad on the plates'
/// metal, at the stub's call; of `inputs`' PDK's metals.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    let metals = &inputs.tech().pdk().layout.metals;
    let mut failures = Vec::new();
    let things = &recorder.routing.things;
    for thing in things {
        let Kind::Segment(segment) = &thing.kind else {
            continue;
        };
        let ends: [(&Thing, &Thing); 2] = [
            (segment.start.as_ref(), segment.end.as_ref()),
            (segment.end.as_ref(), segment.start.as_ref()),
        ];
        for (at, other) in ends {
            let Kind::Terminal(terminal) = &at.kind else {
                continue;
            };
            let Some((row, down)) = foot(&recorder.rows, &terminal.source) else {
                continue;
            };
            // The via at the stub's end: the end itself, or each via that
            // stands at it with a pad on the plates' metal, at an end of
            // its stack or within it.
            let vias: Vec<&Thing> = match &other.kind {
                Kind::Via(_) => vec![other],
                _ => things
                    .iter()
                    .filter(|t| {
                        matches!(&t.kind, Kind::Via(v)
                            if v.at.as_ref().is_some_and(|a| a.index == other.index)
                                && stands_on(metals, v, &terminal.layer))
                    })
                    .map(|t| t.as_ref())
                    .collect(),
            };
            if vias.is_empty() {
                failures.push(Diagnostic::at(
                    &thing.place,
                    format!(
                        "the segment `{}` leaves `{}`, the foot of a unit of `{row}`, to the {} \
                         `{}`, where no via stands with a pad on {}: a stub from a foot ends at a \
                         via, or at a point that one stands at, which an order holds beyond the \
                         row's bound, `{}`",
                        thing.name,
                        at.name,
                        other.word(),
                        other.name,
                        terminal.layer,
                        wanted(row, "via", down)
                    ),
                ));
                continue;
            }
            for via in vias {
                if let Some(failure) =
                    unheld(recorder, thing, at, other, via, row, down, &terminal.layer)
                {
                    failures.push(failure);
                }
            }
        }
    }
    failures
}

/// Why no order of `recorder`'s holds `via`, at the end `other` of the stub
/// `stub` from the foot `at` of a unit of the row `row`, whose legs leave
/// down where `down`, beyond the row's bound on `layer`, the bottom plates'
/// metal: an order of the via, or of a segment that ends at it or at
/// `other`; None where one does.
#[allow(clippy::too_many_arguments)]
fn unheld(
    recorder: &Recorder,
    stub: &Thing,
    at: &Thing,
    other: &Thing,
    via: &Thing,
    row: &str,
    down: bool,
    layer: &str,
) -> Option<Diagnostic> {
    // The via, and every segment but the stub that ends at it or at the
    // point that it stands at, whose footprint there holds the via's pad
    // in the lowering, so that an order holds the pad with the segment.
    let ends = [via.index, other.index];
    let mut held: Vec<&str> = vec![via.name.as_str()];
    for t in &recorder.routing.things {
        if let Kind::Segment(s) = &t.kind
            && t.index != stub.index
            && (ends.contains(&s.start.index) || ends.contains(&s.end.index))
        {
            held.push(t.name.as_str());
        }
    }
    let bound = format!("row.{row}");
    let mut reasons: Vec<String> = Vec::new();
    for order in &recorder.routing.graph.orders {
        let downward = order.direction.as_known() == Some(Direction::TOP_TO_BOTTOM);
        match failing(
            &order.name,
            &order.items,
            downward,
            &order.layers,
            order.own,
            &bound,
            &held,
            layer,
            down,
        ) {
            None if order.items.contains(&bound)
                && order.items.iter().any(|i| held.contains(&i.as_str())) =>
            {
                return None;
            }
            None => {}
            Some(reason) => reasons.push(reason),
        }
    }
    let why = match reasons.first() {
        Some(reason) => format!("{reason}; "),
        None => format!(
            "no order names the row's bound, `{bound}`, and the via or a segment that it stands \
             on; "
        ),
    };
    let standing = if via.index == other.index {
        String::new()
    } else {
        format!(", at the {} `{}`", other.word(), other.name)
    };
    Some(Diagnostic::at(
        &stub.place,
        format!(
            "the stub `{}` leaves `{}`, the foot of a unit of `{row}`, to the via `{}`{standing}, \
             which nothing holds off its own plate: {why}state `{}`, so that its pad stands the \
             plate's space beyond the bound, on the legs' side, on every layer or the bottom \
             plates', {}",
            stub.name,
            at.name,
            via.name,
            wanted(row, &via.name, down),
            layer
        ),
    ))
}

#[cfg(test)]
#[path = "feet_tests.rs"]
mod tests;
