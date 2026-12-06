// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether a contact or gate strap of the row above and one of the row
//! below that a wire takes face each other and share one via, the upper
//! one's, or take a via each, or stand where neither can be drawn
//! (decisions/routing.md, "Two rows' contacts, or two rows' gate straps,
//! that face each other on one wire share one via, ...").
//!
//! Each escapes to its via straight up or down, which holds the via at its
//! point across (lowering.md's "up alignment"), and the lowering keeps that
//! point within its window shrunk by the escape's end, at least half the
//! layer's least width each side, as `placing::wide` rounds it, to twice
//! the grid. So one via can stand on both only where those two ranges
//! meet, and two vias, which stand on the wire at one height, can't stand
//! nearer than their least cuts and pads allow, which the PDK's descriptor
//! gives: neither depends on what the lowering chooses beyond it.

use cell_rust_proto::ledare::Rect;
use stick_frontend::PdkLayers;

/// What two such joins' windows, as placed, make of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Facing {
    /// They share one via: the ranges of their points meet, or, where the
    /// descriptor gives no width to judge them by, their windows overlap
    /// across.
    Shared,
    /// A via each: one via can't stand on both, and nothing that the
    /// descriptor gives rules out two.
    Apart(Near),
    /// Neither: one via can't stand on both, and two can't stand that near.
    TooNear(Near, TwoVias),
}

/// How near two joins that can't share one via stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Near {
    /// The farthest apart across that their points can stand, in nm.
    pub most: i64,
    /// How far their windows overlap across, in nm; 0 where they don't.
    pub overlap: i64,
    /// The width of an escape, by which their windows overlap where one
    /// via shares them, in nm.
    pub escape: i64,
}

/// The least that two vias up from a layer stand apart across, centre to
/// centre, at one height, and why, in the diagram's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TwoVias {
    pub least: i64,
    pub why: String,
}

/// The least width of an escape on `layer`, as the lowering rounds a
/// segment's width to twice the grid; `None` where the descriptor states
/// no least width of it.
fn escape(pdk: &PdkLayers, layer: &str) -> Option<i64> {
    let width = *pdk.min_widths.get(layer)?;
    let step = 2 * pdk.grid.max(1);
    Some((width + step - 1) / step * step)
}

/// The least that two vias up from `layer` stand apart across, centre to
/// centre: their cuts, each at least its size, at least the cuts' space
/// apart, and their pads on `layer`, each at least the narrower side of the
/// least pad, at least the layer's least space apart, as two shapes of one
/// net that the routing doesn't join on it; `None` where the descriptor
/// gives neither.
fn two_vias(pdk: &PdkLayers, layer: &str) -> Option<TwoVias> {
    let cuts = pdk.cuts.get(layer).map(|(name, size, space)| TwoVias {
        least: size + space,
        why: format!("their {name} cuts are {size} nm with {space} nm between them"),
    });
    let pads = match (pdk.pads.get(layer), pdk.min_spaces.get(layer)) {
        (Some(&(a, b)), Some(&space)) => {
            let pad = a.min(b);
            Some(TwoVias {
                least: pad + space,
                why: format!(
                    "their pads on {layer} are at least {pad} nm across with {space} nm \
                     between them"
                ),
            })
        }
        _ => None,
    };
    match (cuts, pads) {
        (Some(c), Some(p)) => Some(if p.least > c.least { p } else { c }),
        (c, p) => c.or(p),
    }
}

/// What `lower`'s and `upper`'s windows, both on `layer`, make of a
/// contact or gate strap of the row below and one of the row above that
/// one wire takes with no column between them.
pub(super) fn facing(pdk: &PdkLayers, layer: &str, lower: &Rect, upper: &Rect) -> Facing {
    let overlap = (lower.x1.min(upper.x1) - lower.x0.max(upper.x0)).max(0);
    // A window narrower than an escape holds none, which the lowering
    // refuses of either alone: judged by its overlap, as before.
    let Some(e) =
        escape(pdk, layer).filter(|&e| lower.x1 - lower.x0 >= e && upper.x1 - upper.x0 >= e)
    else {
        return if overlap > 0 {
            Facing::Shared
        } else {
            Facing::Apart(Near {
                most: 0,
                overlap,
                escape: 0,
            })
        };
    };
    let h = e / 2;
    let (l0, l1) = (lower.x0 + h, lower.x1 - h);
    let (u0, u1) = (upper.x0 + h, upper.x1 - h);
    if l0.max(u0) <= l1.min(u1) {
        return Facing::Shared;
    }
    let near = Near {
        most: (u1 - l0).max(l1 - u0),
        overlap,
        escape: e,
    };
    match two_vias(pdk, layer) {
        Some(two) if near.most < two.least => Facing::TooNear(near, two),
        _ => Facing::Apart(near),
    }
}

/// How `near`'s windows overlap, against the escape that one shared via
/// needs, on `layer`.
fn overlap_words(near: &Near, layer: &str) -> String {
    let overlap = if near.overlap > 0 {
        format!("they overlap by {} nm", near.overlap)
    } else {
        "they don't overlap".to_string()
    };
    format!(
        "one via that both share needs their windows to overlap across by {} nm, the width of \
         its escapes on {layer}, and {overlap}",
        near.escape
    )
}

/// What to write instead, of two rows' gate straps or contacts.
fn remedy(gate: bool, net: &str) -> String {
    format!(
        "put each row's {} on a track of its own, and join the two tracks' wires of {net:?} by \
         the net's column",
        if gate { "gate straps" } else { "contacts" }
    )
}

/// The refusal of `upper` and `lower`, the sets of a gate strap or contact
/// of each in the diagram's words, which `words`, a run on `net`, takes,
/// that stand as `near` and `two` say, on `layer`.
#[allow(clippy::too_many_arguments)]
pub(super) fn too_near(
    upper: &str,
    lower: &str,
    gate: bool,
    words: &str,
    net: &str,
    layer: &str,
    near: &Near,
    two: &TwoVias,
) -> String {
    format!(
        "one of {upper} and one of {lower}, which {words} takes, stand too near across for a via \
         each and not aligned for one via that both share: their vias can stand at most {} nm \
         apart across, and two vias need {} nm, as {}; and {}: {}",
        near.most,
        two.least,
        two.why,
        overlap_words(near, layer),
        remedy(gate, net)
    )
}

/// What a lowering's failure to keep apart `upper`'s and `lower`'s vias or
/// escapes, which stand as `near` says, says of them, as [`too_near`]
/// says it of two that the expansion refuses.
#[allow(clippy::too_many_arguments)]
pub(super) fn apart(
    upper: &str,
    lower: &str,
    gate: bool,
    words: &str,
    net: &str,
    layer: &str,
    near: &Near,
) -> String {
    format!(
        "One of {upper} and one of {lower}, which {words} takes, stand too near across for a via \
         each, as the lowering can't keep their vias and escapes apart, and not aligned for one \
         via that both share: their vias can stand at most {} nm apart across, and {}: {}.",
        near.most,
        overlap_words(near, layer),
        remedy(gate, net)
    )
}
