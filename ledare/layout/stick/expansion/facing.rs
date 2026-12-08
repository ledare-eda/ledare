// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether a contact or gate strap of the row above and one of the row
//! below that a wire takes face each other and share one via, the upper
//! one's, or take a via each, or stand where neither can be drawn, where
//! two gate straps, or two contacts, that the rule takes share one via at
//! one of them, which the other reaches (reach.rs; decisions/routing.md, "Two rows' contacts,
//! or two rows' gate straps, that face each other on one wire share one
//! via, ...").
//!
//! Each escapes to its via straight up or down, which holds the via at its
//! point across (lowering.md's "up alignment"), and the lowering keeps that
//! point within its window shrunk by the escape's end, at least half the
//! layer's least width each side, as `placing::wide` rounds it, to twice
//! the grid. So one via can stand on both only where those two ranges
//! meet, and two vias, which stand on the wire at one height, can't stand
//! nearer than their least cuts and pads allow, which the PDK's descriptor
//! gives: neither depends on what the lowering chooses beyond it.
//!
//! Each via's least pad on the escapes' metal is its own. Where its join's
//! contact is a matched device's metal (`Contact.matched`) and the
//! descriptor gives a figure of that metal around the via's cut
//! (`signoff.matched_cuts`), the lowering encloses the via by the figure on
//! every side (decisions/routing.md, "A matched device's first vias, ..."),
//! so its pad is the cut and the figure each side: gf180mcuD's via1 on m1,
//! 260 + 2 × 120 = 500 nm. Elsewhere it is the descriptor's least pad. Two
//! pads stand half of each and the metal's space apart, centre to centre:
//! on gf180mcuD two marked joins' vias 730 nm, one marked and one not 610
//! nm, where the cuts alone ask 520 nm; sky130A's figure is of li around
//! mcon, below m1, so its two vias need 400 nm, marked or not.
//!
//! Those are least figures for two pads that the lowering's separation
//! proof keeps the metal's space apart, and it keeps every two that this
//! module judges so: of the cases in which it takes two shapes of one net
//! as one conductor (passes/proofs.rs, `one_conductor`), none can hold of
//! them. The two vias are two objects, and they meet at no point of the
//! graph: each is its own join's, on the track at its escape's end (run.rs),
//! which the wire joins on its own metal alone, and a pair one of whose vias
//! a third join shares isn't judged. Neither is a wire that continues a
//! rail or a via whose pad a rail holds, and neither stands at a pin, so no
//! piece of native metal joins them on the escapes' metal. So no pair keeps
//! today's bound for want of knowing that its pads are apart; a via keeps
//! the descriptor's least pad where its join's contact isn't marked or the
//! descriptor gives no figure.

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
/// centre, at one height, and why, in the diagram's words. In i128, as a
/// descriptor's figures, each in i64, may pass i64 when added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TwoVias {
    pub least: i128,
    pub why: String,
}

/// A join's window as placed, on the escapes' metal, and whether its
/// contact's metal is a matched device's (`Contact.matched`), whose first
/// via the lowering encloses by the descriptor's figure.
#[derive(Clone, Copy, Debug)]
pub(super) struct Join<'a> {
    pub window: &'a Rect,
    pub matched: bool,
}

/// The least width of an escape on `layer`, as the lowering rounds a
/// segment's width to twice the grid; `None` where the descriptor states
/// no least width of it.
fn escape(pdk: &PdkLayers, layer: &str) -> Option<i64> {
    let width = *pdk.min_widths.get(layer)?;
    let step = 2 * pdk.grid.max(1);
    Some((width + step - 1) / step * step)
}

/// Whether `window`, on `layer`, holds its escape's via at one place
/// across: it is one escape wide, so that the window shrunk by half an
/// escape at each side, as [`facing`] shrinks it, is a point.
pub(super) fn one_place(pdk: &PdkLayers, layer: &str, window: &Rect) -> bool {
    escape(pdk, layer).is_some_and(|e| window.x1 - window.x0 == e)
}

/// The least pad on a layer of a via up from it, across.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pad {
    /// Its width across, in nm, in i128 as the cut and twice a figure may
    /// pass i64.
    across: i128,
    /// Of a matched device's first via, its cut's name and the figure by
    /// which the layer encloses it on every side; `None` of another.
    matched: Option<(String, i64)>,
}

/// The least pad on `layer` of a via up from it, of a join whose contact
/// is a matched device's metal where `matched`: the cut and the
/// descriptor's figure of `layer` around it on every side, where it gives
/// one and that is wider than the least pad, and else the narrower side
/// of the least pad, as either way round the via may stand; `None` where
/// the descriptor gives no pad on `layer`.
fn pad(pdk: &PdkLayers, layer: &str, matched: bool) -> Option<Pad> {
    let least = i128::from(pdk.pads.get(layer).map(|&(a, b)| a.min(b))?);
    let wider = pdk
        .cuts
        .get(layer)
        .filter(|_| matched)
        .and_then(|(cut, size, _)| {
            let figure = pdk.matched_enclosure(layer, cut);
            let across = i128::from(*size) + 2 * i128::from(figure);
            (figure > 0 && across > least).then(|| Pad {
                across,
                matched: Some((cut.clone(), figure)),
            })
        });
    Some(wider.unwrap_or(Pad {
        across: least,
        matched: None,
    }))
}

/// What `pad`, on `layer`, is, in the diagram's words.
fn pad_words(pad: &Pad, layer: &str) -> String {
    match &pad.matched {
        Some((cut, figure)) => format!(
            "a matched device's first via's, at least {} nm across, {figure} nm of {layer} \
             around its {cut} cut on every side",
            pad.across
        ),
        None => format!("at least {} nm across", pad.across),
    }
}

/// The least that two vias up from `layer` stand apart across, centre to
/// centre: their cuts, each at least its size, at least the cuts' space
/// apart, and their pads on `layer`, each at least its own least pad,
/// `upper`'s and `lower`'s ([`pad`]), at least the layer's least space
/// apart, as two shapes of one net that the routing doesn't join on it, so
/// half of each and the space; `None` where the descriptor gives neither.
fn two_vias(pdk: &PdkLayers, layer: &str, upper: bool, lower: bool) -> Option<TwoVias> {
    // A cut's figure where the descriptor states its space; its name and
    // size are read for the pads either way.
    let cuts =
        (pdk.cuts.get(layer).filter(|(_, _, space)| *space > 0)).map(|(name, size, space)| {
            TwoVias {
                least: i128::from(*size) + i128::from(*space),
                why: format!("their {name} cuts are {size} nm with {space} nm between them"),
            }
        });
    let pads = match (
        pad(pdk, layer, upper),
        pad(pdk, layer, lower),
        pdk.min_spaces.get(layer),
    ) {
        (Some(u), Some(l), Some(&space)) => Some(TwoVias {
            // Half of each, rounded up, as a distance in whole nm under
            // half their sum is under the sum's half.
            least: (u.across + l.across + 1) / 2 + i128::from(space),
            why: if u == l {
                match u.matched {
                    None => format!(
                        "their pads on {layer} are at least {} nm across with {space} nm \
                         between them",
                        u.across
                    ),
                    Some(_) => format!(
                        "their pads on {layer} are each {}, with {space} nm between them",
                        pad_words(&u, layer)
                    ),
                }
            } else {
                format!(
                    "the upper join's pad on {layer} is {}, and the lower join's {}, with \
                     {space} nm between them",
                    pad_words(&u, layer),
                    pad_words(&l, layer)
                )
            },
        }),
        _ => None,
    };
    match (cuts, pads) {
        (Some(c), Some(p)) => Some(if p.least > c.least { p } else { c }),
        (c, p) => c.or(p),
    }
}

/// The hand-off of two vias up from `layer`, of an upper join whose
/// contact is a matched device's metal where `upper` and a lower one where
/// `lower`: what two vias need ([`two_vias`]) and the layer's least space
/// more, under which two joins that the rule takes share one via, those
/// past what two vias need in the rule's second pass (reach.rs;
/// proposals/done/shared_via_any_offset.md, "Decided", 1). The figures alone
/// leave pairs that the lowering can't draw with two vias, where one via's
/// pad faces the other row's strap or a matched pad across a gap that
/// nothing fills, which no figure of the vias gives: under a wire on m2,
/// gf180mcuD's 960 nm with both marked, 840 nm with one and 750 nm with
/// neither, and sky130A's 540 nm. `None` where the descriptor gives
/// neither figure or no space of `layer`.
pub(super) fn hand_off(pdk: &PdkLayers, layer: &str, upper: bool, lower: bool) -> Option<i128> {
    let two = two_vias(pdk, layer, upper, lower)?;
    let space = pdk.min_spaces.get(layer)?;
    Some(two.least + i128::from(*space))
}

/// What `lower`'s and `upper`'s windows, both on `layer`, make of a
/// contact or gate strap of the row below and one of the row above that
/// one wire takes with no column between them.
pub(super) fn facing(pdk: &PdkLayers, layer: &str, lower: Join, upper: Join) -> Facing {
    let (w, v) = (lower.window, upper.window);
    let overlap = (w.x1.min(v.x1) - w.x0.max(v.x0)).max(0);
    // A window narrower than an escape holds none, which the lowering
    // refuses of either alone: judged by its overlap, as before.
    let Some(e) = escape(pdk, layer).filter(|&e| w.x1 - w.x0 >= e && v.x1 - v.x0 >= e) else {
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
    let (l0, l1) = (w.x0 + h, w.x1 - h);
    let (u0, u1) = (v.x0 + h, v.x1 - h);
    if l0.max(u0) <= l1.min(u1) {
        return Facing::Shared;
    }
    let near = Near {
        most: (u1 - l0).max(l1 - u0),
        overlap,
        escape: e,
    };
    match two_vias(pdk, layer, upper.matched, lower.matched) {
        Some(two) if i128::from(near.most) < two.least => Facing::TooNear(near, two),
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

/// What to write instead, of two rows' gate straps or contacts, and, where
/// either row's regions drawn without a contact stand its gate straps
/// nearer, `moved`, each such region with the `.` that keeps its contact
/// (`rows::uncontacted::gates_moved`).
fn remedy(gate: bool, net: &str, moved: &[String]) -> String {
    let mut found = format!(
        "put each row's {} on a track of its own, and join the two tracks' wires of {net:?} by \
         the net's column",
        if gate { "gate straps" } else { "contacts" }
    );
    for words in moved {
        found.push_str(&format!("; or, as {words}"));
    }
    found
}

/// The refusal of `upper` and `lower`, the sets of a gate strap or contact
/// of each in the diagram's words, which `words`, a run on `net`, takes,
/// that stand as `near` and `two` say, on `layer`, with what `moved` says
/// of the rows' regions drawn without a contact ([`remedy`]).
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
    moved: &[String],
) -> String {
    format!(
        "one of {upper} and one of {lower}, which {words} takes, stand too near across for a via \
         each and not aligned for one via that both share: their vias can stand at most {} nm \
         apart across, and two vias need {} nm, as {}; and {}: {}",
        near.most,
        two.least,
        two.why,
        overlap_words(near, layer),
        remedy(gate, net, moved)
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
    moved: &[String],
) -> String {
    format!(
        "One of {upper} and one of {lower}, which {words} takes, stand too near across for a via \
         each, as the lowering can't keep their vias and escapes apart, and not aligned for one \
         via that both share: their vias can stand at most {} nm apart across, and {}: {}.",
        near.most,
        overlap_words(near, layer),
        remedy(gate, net, moved)
    )
}
