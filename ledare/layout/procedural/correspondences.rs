// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A correspondence of nodes that the script made, `correspondence`, as a
//! `#[starlark_module]` function (proposals/done/stick_hierarchy.md, Phase 3):
//! the graph's `Correspondence` of the pairs that it names, each two nodes
//! that are images under a transform, a node and itself among them, which
//! the lowering holds on the centre, about the centre of two route points, as
//! Stick's expansion writes a diagram's symmetry statement of the nodes
//! that its joins made, where `image` makes one side from the other; and
//! of the cells' pins that it lists as having no image,
//! `Expanded.unpaired`, as the expansion lists a row of cells' pin that a
//! statement compares and finds no image of as placed.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::{CellPinPairs, UnpairedPin};
use graph_rust_proto::ledare::routing::{Correspondence, HeadPairs, Pair, correspondence};
use procedural_host::{Call, Keywords, described, known_keywords, str_of, strs};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use statements::Stated;

use crate::host::Layout;
use crate::recorder::Recorder;
use crate::routing::{new_name, required, terminal_of, thing_among, two};
use crate::things::{Axis, Kind, Terminal, Thing, Transform, origin};
use crate::words::layout_call;

/// What a pair's things are, as a refusal says it.
const NODE: &str = "a node of the graph, a route point, a junction, a via or a boundary";

/// A row of cells' pin, `contact` by its name in the placed rows
/// (`<row>.<instance>.<port>`, its port's pin `.k` among several), of
/// `net`, in a diagram's words, as Stick's expansion says it of a pin
/// without an image (`UnpairedPin.pin`): its instance's port, its net and
/// its row.
fn pin_words(contact: &str, net: &str) -> String {
    let mut parts = contact.splitn(3, '.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(row), Some(instance), Some(port)) => {
            format!("{instance}'s pin {port}, of {net:?}, in `{row}`")
        }
        _ => format!("{contact}, of {net:?}"),
    }
}

/// The pairs of `value`, the argument `pairs`: a list of tuples of two
/// nodes, each pair once either way round, a node and itself among them;
/// a boundary's image a boundary at the edge that `transform` takes its
/// edge to, as the lowering refuses another.
fn pairs_of(
    call: &Call,
    value: Value,
    transform: Transform,
) -> starlark::Result<Vec<(Arc<Thing>, Arc<Thing>)>> {
    let wanted = format!(
        "a list of pairs, each a tuple of two nodes that are images, a node and itself for one \
         on the centre, each {NODE}"
    );
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`pairs` is {}: {wanted}", described(value))));
    };
    let mut pairs: Vec<(Arc<Thing>, Arc<Thing>)> = Vec::new();
    for item in list.content() {
        let Some((a, b)) = two(*item) else {
            return Err(call.fail(format!("`pairs` holds {}: {wanted}", described(*item))));
        };
        let node = |v: Value| {
            thing_among(
                call,
                "pairs",
                v,
                &["route point", "junction", "via", "boundary"],
                &wanted,
            )
        };
        let (a, b) = (node(a)?, node(b)?);
        let edges = match (&a.kind, &b.kind) {
            (Kind::Boundary { edge: x, .. }, Kind::Boundary { edge: y, .. }) => {
                Some((x.under(transform) == *y, *x, *y))
            }
            (Kind::Boundary { .. }, _) | (_, Kind::Boundary { .. }) => {
                return Err(call.fail(format!(
                    "`pairs` pairs `{}` and `{}`: a boundary's image under {} is a boundary, at \
                     the edge that it mirrors to",
                    a.name,
                    b.name,
                    transform.word()
                )));
            }
            _ => None,
        };
        if let Some((false, x, y)) = edges {
            return Err(call.fail(format!(
                "`pairs` pairs the boundaries `{}`, at the {} edge, and `{}`, at the {} edge: a \
                 boundary's image under {} is at the {} edge",
                a.name,
                x.word(),
                b.name,
                y.word(),
                transform.word(),
                x.under(transform).word()
            )));
        }
        let twice = pairs.iter().any(|(x, y)| {
            (x.index == a.index && y.index == b.index) || (x.index == b.index && y.index == a.index)
        });
        if twice {
            return Err(call.fail(format!("`pairs` pairs `{}` and `{}` twice", a.name, b.name)));
        }
        pairs.push((a, b));
    }
    Ok(pairs)
}

/// The axes of `value`, the argument `free`, on which `transform`'s centre
/// is where the pairs put it, as `image` reads them: each one that it
/// reflects, once.
fn free_of(call: &Call, value: Value, transform: Transform) -> starlark::Result<Vec<Axis>> {
    let wanted = "a list of axes, \"x\" or \"y\", on which the centre is where the pairs put it";
    let mut axes = Vec::new();
    for word in strs(call, "free", value, wanted)? {
        let axis = match word.as_str() {
            "x" => Axis::X,
            "y" => Axis::Y,
            _ => return Err(call.fail(format!("`free` holds {word:?}: {wanted}"))),
        };
        if !transform.reflects(axis) {
            return Err(call.fail(format!(
                "`free` holds {word:?}: {} doesn't reflect {word}, so it has no centre on that \
                 axis",
                transform.word()
            )));
        }
        if axes.contains(&axis) {
            return Err(call.fail(format!("`free` holds {word:?} twice")));
        }
        axes.push(axis);
    }
    Ok(axes)
}

/// Whether two route points' windows, `p` on `x` and `q` on `y`, stand at
/// each other's mirror places under `transform` about the centre whose x,
/// four times over, is `four`, as Stick's expansion pairs a contact with its
/// image as placed (expansion/symmetry/images.rs, `images`): on one layer; across
/// x mirrored about the centre where the transform reflects x, else at the
/// same x; at the same height under `mirror_x`, at any under the
/// others, which turn the rows top to bottom; and across x anywhere where
/// it is free, the centre where the pairs put it.
fn images(
    (p, x): (&Rect, &str),
    (q, y): (&Rect, &str),
    transform: Transform,
    four: i64,
    free: &[Axis],
) -> bool {
    let across = if !transform.reflects(Axis::X) {
        p.x0 == q.x0 && p.x1 == q.x1
    } else {
        free.contains(&Axis::X) || (2 * (p.x0 + q.x1) == four && 2 * (p.x1 + q.x0) == four)
    };
    let level = transform != Transform::MirrorX || (p.y0 == q.y0 && p.y1 == q.y1);
    x == y && across && level
}

/// Exact canonical-region symmetry check for checked access sites, matching
/// Stick's `regions_mirror` (expansion/symmetry/images.rs):
/// - `MirrorX`: equal width, exact reflection about `four_x` (when fixed),
///   identical y-intervals.
/// - `MirrorY`: identical x-spans, equal height, reflected y-intervals about a
///   shared horizontal axis `y_sum = ay0 + by1`.
/// - `HalfTurn`: equal width, exact x-reflection about `four_x` (when fixed),
///   equal height, reflected y-intervals about `y_sum = ay0 + by1`.
fn checked_regions_mirrored(
    a: &physical_interface::Region,
    b: &physical_interface::Region,
    transform: Transform,
    four_x: Option<i128>,
) -> bool {
    let a_slabs = a.slabs();
    let b_slabs = b.slabs();
    if a_slabs.is_empty() || a_slabs.len() != b_slabs.len() {
        return false;
    }
    let bounds = |slabs: &[physical_interface::Slab]| -> (i128, i128, i128, i128) {
        let x0 = i128::from(slabs.first().expect("nonempty").x0);
        let x1 = i128::from(slabs.last().expect("nonempty").x1);
        let y0 = slabs
            .iter()
            .flat_map(|s| s.y_intervals.iter().map(|i| i128::from(i.y0)))
            .min()
            .expect("nonempty");
        let y1 = slabs
            .iter()
            .flat_map(|s| s.y_intervals.iter().map(|i| i128::from(i.y1)))
            .max()
            .expect("nonempty");
        (x0, y0, x1, y1)
    };
    let (ax0, ay0, ax1, ay1) = bounds(a_slabs);
    let (bx0, by0, bx1, by1) = bounds(b_slabs);
    match transform {
        Transform::MirrorX => {
            let four_x = four_x.unwrap_or(2 * (ax0 + bx1));
            if 2 * (ax0 + bx1) != four_x || 2 * (ax1 + bx0) != four_x || ay0 != by0 || ay1 != by1 {
                return false;
            }
            a_slabs.iter().zip(b_slabs.iter().rev()).all(|(sa, sb)| {
                2 * (i128::from(sa.x0) + i128::from(sb.x1)) == four_x
                    && 2 * (i128::from(sa.x1) + i128::from(sb.x0)) == four_x
                    && sa.y_intervals == sb.y_intervals
            })
        }
        Transform::MirrorY => {
            if ax0 != bx0 || ax1 != bx1 || (ay1 - ay0) != (by1 - by0) {
                return false;
            }
            let y_sum = ay0 + by1;
            a_slabs.iter().zip(b_slabs.iter()).all(|(sa, sb)| {
                sa.x0 == sb.x0
                    && sa.x1 == sb.x1
                    && sa.y_intervals.len() == sb.y_intervals.len()
                    && sa
                        .y_intervals
                        .iter()
                        .zip(sb.y_intervals.iter().rev())
                        .all(|(ya, yb)| {
                            i128::from(ya.y0) + i128::from(yb.y1) == y_sum
                                && i128::from(ya.y1) + i128::from(yb.y0) == y_sum
                        })
            })
        }
        Transform::HalfTurn => {
            let four_x = four_x.unwrap_or(2 * (ax0 + bx1));
            if 2 * (ax0 + bx1) != four_x || 2 * (ax1 + bx0) != four_x || (ay1 - ay0) != (by1 - by0)
            {
                return false;
            }
            let y_sum = ay0 + by1;
            a_slabs.iter().zip(b_slabs.iter().rev()).all(|(sa, sb)| {
                2 * (i128::from(sa.x0) + i128::from(sb.x1)) == four_x
                    && 2 * (i128::from(sa.x1) + i128::from(sb.x0)) == four_x
                    && sa.y_intervals.len() == sb.y_intervals.len()
                    && sa
                        .y_intervals
                        .iter()
                        .zip(sb.y_intervals.iter().rev())
                        .all(|(ya, yb)| {
                            i128::from(ya.y0) + i128::from(yb.y1) == y_sum
                                && i128::from(ya.y1) + i128::from(yb.y0) == y_sum
                        })
            })
        }
    }
}

fn terminal_of_thing(thing: &Thing) -> Option<&Terminal> {
    match &thing.kind {
        Kind::Terminal(t) => Some(t),
        _ => None,
    }
}

/// The route point that `thing` stands at (itself, or through `Via.at` chains).
fn terminal_at(mut thing: &Thing) -> Option<&Terminal> {
    while let Kind::Via(via) = &thing.kind {
        thing = via.at.as_deref()?;
    }
    match &thing.kind {
        Kind::Terminal(t) => Some(t),
        _ => None,
    }
}

fn terminal_region(t: &Terminal) -> Option<physical_interface::Region> {
    if let Some(region) = &t.site_region {
        return Some(region.clone());
    }
    if t.rect.x0 >= t.rect.x1 || t.rect.y0 >= t.rect.y1 {
        return None;
    }
    let proto = physical_interface_rust_proto::ledare::CanonicalRegion {
        slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
            x0: t.rect.x0,
            x1: t.rect.x1,
            y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                y0: t.rect.y0,
                y1: t.rect.y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    physical_interface::Region::from_proto_normalized(&proto).ok()
}

fn terminals_match(
    a: &Terminal,
    b: &Terminal,
    transform: Transform,
    four: i128,
    free: &[Axis],
) -> bool {
    if a.site_region.is_some() || b.site_region.is_some() {
        if a.layer != b.layer {
            return false;
        }
        let (Some(ra), Some(rb)) = (terminal_region(a), terminal_region(b)) else {
            return false;
        };
        let centre = (!free.contains(&Axis::X)).then_some(four);
        return checked_regions_mirrored(&ra, &rb, transform, centre);
    }
    images(
        (&a.rect, a.layer.as_str()),
        (&b.rect, b.layer.as_str()),
        transform,
        four as i64,
        free,
    )
}

/// A window in a refusal's words.
fn window_words((rect, layer): (&Rect, &str)) -> String {
    format!("{} {} {} {} on {layer}", rect.x0, rect.y0, rect.x1, rect.y1)
}

/// Refuses `about` where its two route points aren't each other's images under
/// `transform`, and each pair of `pairs` of two route points (or vias standing on
/// checked site route points) that aren't images about its centre, as the rows fix
/// where each stands, so that the lowering would find the correspondence
/// contradictory.
fn check_images(
    call: &Call,
    transform: Transform,
    free: &[Axis],
    about: (&Thing, &Thing),
    pairs: &[(Arc<Thing>, Arc<Thing>)],
) -> starlark::Result<()> {
    let (Some(a), Some(b)) = (terminal_of_thing(about.0), terminal_of_thing(about.1)) else {
        return Ok(());
    };
    let four = i128::from(a.rect.x0)
        + i128::from(a.rect.x1)
        + i128::from(b.rect.x0)
        + i128::from(b.rect.x1);
    let kind = transform.word();
    if !terminals_match(a, b, transform, four, free) {
        return Err(call.fail(format!(
            "`about` is `{}`, at {}, and `{}`, at {}, which aren't each other's images under \
             {kind}: the centre is that of two route points at each other's mirror places, alike \
             and on one layer",
            about.0.name,
            window_words((&a.rect, a.layer.as_str())),
            about.1.name,
            window_words((&b.rect, b.layer.as_str()))
        )));
    }
    for (p, q) in pairs {
        if let (Some(x), Some(y)) = (terminal_of_thing(p), terminal_of_thing(q)) {
            if !terminals_match(x, y, transform, four, free) {
                let image = if p.index == q.index {
                    format!(
                        "`{}`, at {}, as its own image",
                        p.name,
                        window_words((&x.rect, x.layer.as_str()))
                    )
                } else {
                    format!(
                        "`{}`, at {}, and `{}`, at {}",
                        p.name,
                        window_words((&x.rect, x.layer.as_str())),
                        q.name,
                        window_words((&y.rect, y.layer.as_str()))
                    )
                };
                return Err(call.fail(format!(
                    "`pairs` pairs the route points {image}, which the rows place at no mirror places \
                     under {kind} about `{}` and `{}`: a route point stands where the rows place it, so \
                     its image is the route point at its mirror place on its layer, as Stick's expansion \
                     pairs a contact with its image as placed",
                    about.0.name, about.1.name
                )));
            }
            continue;
        }
        if let (Some(ta), Some(tb)) = (terminal_at(p), terminal_at(q))
            && (ta.site_region.is_some() || tb.site_region.is_some())
            && !terminals_match(ta, tb, transform, four, free)
        {
            return Err(call.fail(format!(
                "`pairs` pairs `{}` and `{}`, whose checked access sites ({} and {}) aren't \
                 each other's exact {kind} images about `{}` and `{}`",
                p.name,
                q.name,
                window_words((&ta.rect, ta.layer.as_str())),
                window_words((&tb.rect, tb.layer.as_str())),
                about.0.name,
                about.1.name
            )));
        }
    }
    Ok(())
}

/// Validates checked child access-site geometry for `image(..., about = ..., attach = ...)`
/// so paired checked sites satisfy exact transformed-region symmetry just like
/// `correspondence` and Stick symmetry.
pub(crate) fn check_checked_images(
    call: &Call,
    transform: Transform,
    free: &[Axis],
    about: (&Thing, &Thing),
    attach: &[(Arc<Thing>, Arc<Thing>)],
) -> starlark::Result<()> {
    let (Some(a), Some(b)) = (terminal_of_thing(about.0), terminal_of_thing(about.1)) else {
        return Ok(());
    };
    let four = i128::from(a.rect.x0)
        + i128::from(a.rect.x1)
        + i128::from(b.rect.x0)
        + i128::from(b.rect.x1);
    let kind = transform.word();
    if (a.site_region.is_some() || b.site_region.is_some())
        && !terminals_match(a, b, transform, four, free)
    {
        return Err(call.fail(format!(
            "`about` is `{}`, at {}, and `{}`, at {}, which aren't each other's images under \
             {kind}: paired checked access sites must have equal transformed geometry on one layer",
            about.0.name,
            window_words((&a.rect, a.layer.as_str())),
            about.1.name,
            window_words((&b.rect, b.layer.as_str()))
        )));
    }
    for (p, q) in attach {
        let (Some(x), Some(y)) = (terminal_of_thing(p), terminal_of_thing(q)) else {
            continue;
        };
        if (x.site_region.is_some() || y.site_region.is_some())
            && !terminals_match(x, y, transform, four, free)
        {
            return Err(call.fail(format!(
                "`attach` pairs `{}` at {} with `{}` at {}, which aren't each other's images \
                 under {kind} about `{}` and `{}`: paired checked access sites must have equal \
                 transformed geometry on one layer",
                p.name,
                window_words((&x.rect, x.layer.as_str())),
                q.name,
                window_words((&y.rect, y.layer.as_str())),
                about.0.name,
                about.1.name
            )));
        }
    }
    Ok(())
}

/// The route points of `value`, the argument `unpaired`: each at a row of
/// cells' pin, once, and of no pair of `pairs`, as Stick's expansion lists
/// a cell's pin alone, which a picture's route points aren't.
fn unpaired_of(
    call: &Call,
    value: Value,
    pairs: &[(Arc<Thing>, Arc<Thing>)],
) -> starlark::Result<Vec<Arc<Thing>>> {
    let wanted = "a list of route points at rows of cells' pins, each of `contacts(...)` or \
                  `route_point(...)`, that the correspondence compares and gives no image";
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`unpaired` is {}: {wanted}", described(value))));
    };
    let mut found: Vec<Arc<Thing>> = Vec::new();
    for item in list.content() {
        let pin = terminal_of(call, "unpaired", *item)?;
        let Kind::Terminal(terminal) = &pin.kind else {
            return Err(call.fail(format!("`unpaired` holds `{}`: {wanted}", pin.name)));
        };
        if !terminal.cell {
            return Err(call.fail(format!(
                "`unpaired` holds the route point `{}`, at the rows' pin `{}`, which is no cell's \
                 pin: {wanted}, as the rows place a row's own contacts, which pair with nothing",
                pin.name, terminal.source
            )));
        }
        if found.iter().any(|t| t.index == pin.index) {
            return Err(call.fail(format!(
                "`unpaired` holds the route point `{}` twice",
                pin.name
            )));
        }
        if pairs
            .iter()
            .any(|(a, b)| a.index == pin.index || b.index == pin.index)
        {
            return Err(call.fail(format!(
                "`unpaired` holds the route point `{}`, which `pairs` pairs",
                pin.name
            )));
        }
        found.push(pin);
    }
    Ok(found)
}

/// The cell's pin of a row of cells that `thing` stands at, by its contact
/// name in the placed rows: a route point at a cell's pin, or a via that stands
/// at one, through the vias that stand at each other.
fn cell_pin_of(thing: &Thing) -> Option<&str> {
    let mut thing = thing;
    while let Kind::Via(via) = &thing.kind {
        thing = via.at.as_deref()?;
    }
    match &thing.kind {
        Kind::Terminal(terminal) if terminal.cell => Some(terminal.source.as_str()),
        _ => None,
    }
}

/// The rows of cells' pins that `pairs` pair ([`cell_pin_of`]), each distinct
/// pair once, which the correspondence or the image records for the drawing
/// step (expansion.proto's `CellPinPairs`); its centre, `about`, pairs
/// nothing.
pub(crate) fn recorded_cell_pins(pairs: &[(Arc<Thing>, Arc<Thing>)]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for (a, b) in pairs {
        let (Some(first), Some(second)) = (cell_pin_of(a), cell_pin_of(b)) else {
            continue;
        };
        if first == second {
            continue;
        }
        let seen = found
            .iter()
            .any(|(x, y)| (x == first && y == second) || (x == second && y == first));
        if !seen {
            found.push((first.to_string(), second.to_string()));
        }
    }
    found
}

/// The head of the placed rows that `thing` stands at, by its gate
/// route point's pin, of `heads`: a route point at the head, or a via that stands
/// at one, through the vias that stand at each other.
fn head_of<'h>(thing: &Thing, heads: &BTreeMap<&'h str, &'h str>) -> Option<&'h str> {
    let mut thing = thing;
    while let Kind::Via(via) = &thing.kind {
        thing = via.at.as_deref()?;
    }
    let Kind::Terminal(terminal) = &thing.kind else {
        return None;
    };
    heads
        .get_key_value(terminal.source.as_str())
        .map(|(head, _)| *head)
}

/// Of `pairs`, each pair whose two things stand at heads of the placed rows
/// ([`head_of`]), with the two heads: the heads that a correspondence or an
/// image pairs, as the script paired them. Its centre, `about`, pairs
/// nothing.
fn paired_heads<'p>(
    recorder: &Recorder,
    pairs: &'p [(Arc<Thing>, Arc<Thing>)],
) -> Vec<(&'p Arc<Thing>, &'p Arc<Thing>, String, String)> {
    let Some(placed) = recorder.placed.as_ref() else {
        return Vec::new();
    };
    let heads = placed.heads();
    pairs
        .iter()
        .filter_map(|(a, b)| {
            let (first, second) = (head_of(a, &heads)?, head_of(b, &heads)?);
            Some((a, b, first.to_string(), second.to_string()))
        })
        .collect()
}

/// The heads that `pairs` pair ([`paired_heads`]), each pair once, which
/// the correspondence or the image records for the drawing step
/// (graph.proto's `HeadPairs`), where a statement of single cuts
/// names a head of the placed rows (`at`); none where none does, so that a
/// script that names none writes the graph that it wrote before.
pub(crate) fn recorded_heads(
    recorder: &Recorder,
    pairs: &[(Arc<Thing>, Arc<Thing>)],
) -> Vec<(String, String)> {
    let Some(placed) = recorder.placed.as_ref() else {
        return Vec::new();
    };
    let heads = placed.heads();
    let named = recorder.statements.iter().any(|statement| {
        matches!(statement, Stated::SingleCuts(cuts)
            if cuts.at.iter().any(|entry| heads.contains_key(entry.as_str())))
    });
    if !named {
        return Vec::new();
    }
    let mut found: Vec<(String, String)> = Vec::new();
    for (_, _, first, second) in paired_heads(recorder, pairs) {
        let seen = found
            .iter()
            .any(|(a, b)| (*a == first && *b == second) || (*a == second && *b == first));
        if !seen {
            found.push((first, second));
        }
    }
    found
}

/// Of `pairs`, two things at heads of the placed rows ([`paired_heads`]),
/// of which the layout's statements of single cuts keep one at one cut and
/// not the other: the head that a statement names (`at`), or a head on a
/// net that one states whole. Mirror images keep their cuts alike, as the
/// rows draw a mirrored row's halves alike and the lowering takes paired
/// vias alike, so the words of the first such pair, for a correspondence or
/// an image; None where every pair agrees. Its centre, `about`, pairs
/// nothing. The drawing step's check of the heads that each correspondence
/// records (lowering.rs, `heads_paired`) holds this too; this one fails at
/// the call.
pub(crate) fn heads_unalike(
    recorder: &Recorder,
    pairs: &[(Arc<Thing>, Arc<Thing>)],
) -> Option<String> {
    let placed = recorder.placed.as_ref()?;
    let heads = placed.heads();
    let mut named: Vec<&str> = Vec::new();
    let mut whole: Vec<&str> = Vec::new();
    for statement in &recorder.statements {
        if let Stated::SingleCuts(cuts) = statement {
            if cuts.at.is_empty() {
                whole.extend(cuts.nets.iter().map(String::as_str));
            } else {
                named.extend(cuts.at.iter().map(String::as_str));
            }
        }
    }
    // Whether the head `head` keeps one cut.
    let single = |head: &str| {
        named.contains(&head) || heads.get(head).is_some_and(|net| whole.contains(net))
    };
    for (a, b, first, second) in paired_heads(recorder, pairs) {
        let (one, other) = (single(&first), single(&second));
        if one == other {
            continue;
        }
        let (kept, two) = if one {
            (first, second)
        } else {
            (second, first)
        };
        return Some(format!(
            "it pairs `{}` and `{}`, at the heads `{kept}` and `{two}`, of which the layout's \
             single cuts keep `{kept}` at one cut and not `{two}`: name both heads in the \
             parameters' `single_cuts` `at`, or neither, as mirror images keep their cuts alike",
            a.name, b.name
        ));
    }
    None
}

/// The correspondence's word.
#[starlark_module]
pub(crate) fn correspondence_words(builder: &mut GlobalsBuilder) {
    /// The correspondence named `name` of `pairs`, each a tuple of two
    /// nodes that the script made, images under `kind`, "mirror_x",
    /// "mirror_y" or "half_turn", a node and itself for one that the
    /// lowering holds on the centre, about the centre of two route points
    /// (`about`), free on the axes `free` (graph.proto's
    /// `Correspondence`); and the rows of cells' pins of `unpaired`, which
    /// it compares and gives no image (`Expanded.unpaired`), as Stick's
    /// expansion writes a diagram's symmetry statement. Of no pairs, it
    /// writes the unpaired pins alone, as a diagram's statement that pairs
    /// nothing writes no correspondence.
    fn correspondence<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pairs: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "correspondence")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "correspondence",
            &keywords,
            &["kind", "about", "free", "unpaired"],
        )?;
        let layout = Layout::of(call.host);
        let mut borrowed = layout.recorder.borrow_mut();
        let recorder = &mut *borrowed;
        let name = new_name(&call, &recorder.routing, name, "correspondence")?;
        let kind_value = required(&call, "correspondence", &keywords, "kind")?;
        let kinds = "\"mirror_x\", \"mirror_y\" or \"half_turn\", Stick's words for symmetry";
        let transform = Transform::named(str_of(&call, "kind", kind_value, kinds)?)
            .ok_or_else(|| call.fail(format!("`kind` is {}: {kinds}", kind_value.to_repr())))?;
        let pairs = pairs_of(&call, pairs, transform)?;
        let unpaired = match keywords.given("unpaired") {
            None => Vec::new(),
            Some(value) => unpaired_of(&call, value, &pairs)?,
        };
        if pairs.is_empty() && unpaired.is_empty() {
            return Err(call.fail(
                "`pairs` holds none, and `unpaired` none: a correspondence pairs nodes, or lists \
                 the cells' pins that it gives no image, or both",
            ));
        }
        let abouts = "two route points, a tuple, the centre of whose windows the pairs are images \
                      about, one route point twice for its own centre";
        let about = match (keywords.given("about"), pairs.is_empty()) {
            (Some(value), false) => {
                let Some((one, other)) = two(value) else {
                    return Err(call.fail(format!("`about` is {}: {abouts}", described(value))));
                };
                Some((
                    terminal_of(&call, "about", one)?,
                    terminal_of(&call, "about", other)?,
                ))
            }
            (None, false) => {
                return Err(call.fail(format!(
                    "`correspondence` takes `about = `, which is left out: {abouts}"
                )));
            }
            (Some(_), true) => {
                return Err(call.fail(
                    "`about` is given, and `pairs` holds none: a correspondence of no pairs has \
                     no centre, as it writes the unpaired pins alone",
                ));
            }
            (None, true) => None,
        };
        let free = match keywords.given("free") {
            None => Vec::new(),
            Some(_) if pairs.is_empty() => {
                return Err(call.fail(
                    "`free` is given, and `pairs` holds none: a correspondence of no pairs has \
                     no centre to free",
                ));
            }
            Some(value) => free_of(&call, value, transform)?,
        };
        if let Some((one, other)) = &about {
            check_images(&call, transform, &free, (one, other), &pairs)?;
        }
        if let Some(words) = heads_unalike(recorder, &pairs) {
            return Err(call.fail(words));
        }
        let heads = recorded_heads(recorder, &pairs);
        let cell_pins = recorded_cell_pins(&pairs);
        if !cell_pins.is_empty() {
            recorder.cell_pin_pairs.push(CellPinPairs {
                name: name.clone(),
                pins: cell_pins
                    .into_iter()
                    .map(|(first, second)| Pair {
                        first,
                        second,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            });
        }
        let routing = &mut recorder.routing;
        routing.names.insert(name.clone(), call.place.clone());
        if let Some((one, other)) = &about {
            // The centre's route points and the pairs' nodes, which the
            // lowering reads as the graph's: a route point at a cell's pin
            // enters the graph with what meets it, a correspondence that
            // names it among those.
            routing.write(&[one.clone(), other.clone()]);
            let nodes: Vec<Arc<Thing>> = pairs
                .iter()
                .flat_map(|(a, b)| [a.clone(), b.clone()])
                .collect();
            routing.write(&nodes);
            let pair = |a: &Thing, b: &Thing| Pair {
                first: a.name.clone(),
                second: b.name.clone(),
                ..Default::default()
            };
            routing.graph.correspondences.push(Correspondence {
                name: name.clone(),
                pairs: pairs.iter().map(|(a, b)| pair(a, b)).collect(),
                about: MessageField::some(pair(one, other)),
                transform: EnumValue::from(match transform {
                    Transform::MirrorX => correspondence::Transform::MIRROR_X,
                    Transform::MirrorY => correspondence::Transform::MIRROR_Y,
                    Transform::HalfTurn => correspondence::Transform::HALF_TURN,
                }),
                free: free
                    .iter()
                    .map(|axis| {
                        EnumValue::from(match axis {
                            Axis::X => correspondence::Axis::X,
                            Axis::Y => correspondence::Axis::Y,
                        })
                    })
                    .collect(),
                ..Default::default()
            });
            if !heads.is_empty() {
                routing.graph.head_pairs.push(HeadPairs {
                    name: name.clone(),
                    heads: heads
                        .into_iter()
                        .map(|(first, second)| Pair {
                            first,
                            second,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                });
            }
            let what = format!(
                "the correspondence `{name}`, {} of {} pair{}",
                transform.word(),
                pairs.len(),
                if pairs.len() == 1 { "" } else { "s" }
            );
            routing
                .correspondences
                .push(origin(&name, &call.place, &what));
        }
        let bound = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        for pin in &unpaired {
            let Kind::Terminal(terminal) = &pin.kind else {
                continue;
            };
            recorder.unpaired.push(UnpairedPin {
                contact: terminal.source.clone(),
                statement: name.clone(),
                start: bound(pin.place.call.start),
                end: bound(pin.place.call.end),
                pin: pin_words(&terminal.source, &terminal.net),
                statement_start: bound(call.place.call.start),
                ..Default::default()
            });
        }
        Ok(Value::new_none())
    }
}

#[cfg(test)]
#[path = "correspondences_tests.rs"]
mod tests;
