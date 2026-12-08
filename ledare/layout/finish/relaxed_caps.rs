// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's end caps and the finished cell's spaces: the free ends of gates'
//! poly at the least end cap (the old relaxed_rules.py's `end_cap_candidates`,
//! `_crossing`), what stops a cap (`_cap_blocker`), the rounds that draw
//! them (`end_caps`), G13's check of the finished cell's end caps
//! (`end_cap_findings`) and of its spaces between nets (`space_findings`).
//! The old relaxed_rules.py called these through ledare.layout._core
//! (proposals/done/layout_in_rust.md, step 4; decisions/layout_library.md, "A
//! finished cell draws G13's wider metal lines ...").
//!
//! Each answer is the old relaxed_rules.py's on the same shapes, its words and its
//! order. A shape is the room's `Kept`, which compares as Python's `Shape`
//! does; a gate comes back by its place among those given, and a placed
//! shape by its place among those placed, which Python read by identity.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use geometry::{Rect, Side};
use meeting::spanned;
use relaxed_fill::{POLY_TO_COMP, notched, poly_blocked};
use relaxed_pads::{Mirror, key_order, mirror_groups, stated_axes};
use relaxed_room::{
    Failure, Kept, Near, Room, blocker, closer, narrow_corner, offsets, reach, squares_meet, strip,
};
use relaxed_widths::mirror;
use statements::Relaxation;
use tech::{LeastRows, Tech};

pub const IMAGE_CAP_BLOCKED: &str = "its mirror image's end cap has no room";
pub const NO_IMAGE_CAP: &str = "its net's mirror image has no gate end capped alike";
pub const CONTESTED_CAP: &str = "a neighbouring end cap wants the same room, and neither takes it";
pub const MATCHED_CAP: &str = "its matched group's end caps aren't lengthened alike";
pub const CAP_NOTCH: &str = "a notch in its net's poly";
pub const OTHER_IMPLANT: &str = "the other implant, which may not touch a gate's poly near it";
pub const STATED_CAPS: &str = "least_end_caps";
pub const STATED_SPACES: &str = "least_spaces";
pub const OUTCOME: &str = "outcome";
const BOUNDARY: &str = "cell boundary";
const SPACING: &str = "poly or cut spacing, or abutment";
const CORNER_NECK: &str = "same-net corner neck";

/// `gates`' places in `_shape_key`'s order, two that tie in their given
/// order, as Python's `sorted`.
fn in_key_order(gates: &[Kept]) -> Vec<usize> {
    let mut found: Vec<usize> = (0..gates.len()).collect();
    found.sort_by(|&a, &b| key_order(&gates[a], &gates[b]));
    found
}

/// An index of `shapes`, as the old relaxed_rules.py's `_Near(shapes)`.
fn index_of<'k>(shapes: impl IntoIterator<Item = &'k Kept>) -> Near {
    let mut near = Near::new();
    for shape in shapes {
        near.add(shape.clone());
    }
    near
}

/// How `gate`'s poly crosses `diffusion`, by the channel rather than by the
/// poly's shape (the old relaxed_rules.py's `_crossing`): whether it runs along y,
/// and the span of the diffusion along it, where the diffusion spans the
/// poly across and the poly reaches its ends, one span; None where it
/// doesn't cross so.
pub fn crossing(gate: &Rect, diffusion: &[Rect]) -> Option<(bool, i64, i64)> {
    for vertical in [true, false] {
        let mut spans: Vec<(i64, i64)> = diffusion
            .iter()
            .filter(|d| {
                d.overlaps(gate)
                    && if vertical {
                        d.x0 <= gate.x0 && gate.x1 <= d.x1
                    } else {
                        d.y0 <= gate.y0 && gate.y1 <= d.y1
                    }
            })
            .map(|d| if vertical { (d.y0, d.y1) } else { (d.x0, d.x1) })
            .collect();
        spans.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (low, high) in spans {
            match merged.last_mut() {
                Some(last) if low <= last.1 => last.1 = high.max(last.1),
                _ => merged.push((low, high)),
            }
        }
        let (start, stop) = if vertical {
            (gate.y0, gate.y1)
        } else {
            (gate.x0, gate.x1)
        };
        if let [(low, high)] = merged[..]
            && start <= low
            && high <= stop
        {
            return Some((vertical, low, high));
        }
    }
    None
}

/// A free end of a gate at the least end cap: the gate, by its place among
/// those given, the end, "low" or "high" along the gate, and the strip of
/// poly that lengthens it to the relaxed figure, a relaxed strip.
pub type Candidate = (usize, &'static str, Kept);

/// The free ends of `gates`, poly that crosses the diffusion of `shapes`,
/// whose end cap past it is the least, each with the strip of poly that
/// lengthens it to the relaxed figure, in a canonical order
/// (the old relaxed_rules.py's `end_cap_candidates`). An end is free where no more
/// poly of the gate's net meets it.
pub fn end_cap_candidates(
    tech: &Tech,
    gates: &[Kept],
    shapes: &[Kept],
) -> Result<Vec<Candidate>, Failure> {
    if tech.relaxed_end_cap()?.is_none() {
        return Ok(Vec::new());
    }
    let has_markers = !tech.mos_markers().is_empty();
    let near = index_of(shapes.iter().filter(|s| {
        s.layer == "poly" || s.layer == "diff" || (has_markers && tech.is_mos_marker(&s.layer))
    }));
    let mut result = Vec::new();
    for number in in_key_order(gates) {
        let gate = &gates[number];
        let g = &gate.rect;
        let view = relaxed_room::view_under(tech, g, &near)?;
        let active = view.as_ref().unwrap_or(tech);
        let Some(relaxed) = active.relaxed_end_cap()? else {
            continue;
        };
        let least = active.extension("poly", "diff")?;
        let diffusion: Vec<Rect> = near.near(&["diff"], g, 0).iter().map(|d| d.rect).collect();
        let Some((vertical, low, high)) = crossing(g, &diffusion) else {
            continue;
        };
        let (start, stop) = if vertical { (g.y0, g.y1) } else { (g.x0, g.x1) };
        let ends = [
            ("low", i128::from(low) - i128::from(start)),
            ("high", i128::from(stop) - i128::from(high)),
        ];
        for (end, past) in ends {
            if past != i128::from(least) {
                continue;
            }
            let side = match (end, vertical) {
                ("low", true) => Side::Bottom,
                ("low", false) => Side::Left,
                (_, true) => Side::Top,
                (_, false) => Side::Right,
            };
            let rect = strip(g, side, i128::from(relaxed) - i128::from(least))?;
            let met = near
                .near(&["poly"], &rect, 0)
                .into_iter()
                .any(|other| other.net == gate.net && other != gate && other.rect.touches(&rect));
            if met {
                continue;
            }
            result.push((
                number,
                end,
                Kept {
                    layer: "poly".into(),
                    rect,
                    net: gate.net.clone(),
                    relaxed_strip: true,
                },
            ));
        }
    }
    Ok(result)
}

/// Whether two rectangles overlap or share an edge segment of positive length
/// (not merely a point corner).
fn shares_area_or_edge(a: &Rect, b: &Rect) -> bool {
    if !a.touches(b) {
        return false;
    }
    let corner_only = (a.x1 == b.x0 || b.x1 == a.x0) && (a.y1 == b.y0 || b.y1 == a.y0);
    !corner_only
}

/// Whether `rect` stands nearer than `distance` (Euclidean) to the axis-aligned
/// line segment `[x0, x1] x [y0, y1]` (where `x0 == x1` or `y0 == y1`).
fn segment_closer(rect: &Rect, x0: i64, y0: i64, x1: i64, y1: i64, distance: i64) -> bool {
    let gap = |low: i64, high: i64| -> u128 {
        let found = i128::from(high) - i128::from(low);
        if found > 0 { found.unsigned_abs() } else { 0 }
    };
    let dx = gap(rect.x1, x0).max(gap(x1, rect.x0));
    let dy = gap(rect.y1, y0).max(gap(y1, rect.y0));
    relaxed_room::nearer(dx, dy, distance.into())
}

/// The largest poly-to-poly space across base `tech` and all MOSFET markers.
fn max_poly_space(tech: &Tech) -> Result<i64, Failure> {
    let mut space = tech.space("poly", None)?;
    for m in tech.mos_markers() {
        space = space.max(tech.under([m.layer.as_str()])?.space("poly", None)?);
    }
    Ok(space)
}

/// Diffusion and tap clearance for an end-cap `strip` of `gate` standing under
/// one or more MOSFET marker bands (`view` is the gate's class view):
/// - Every tap and every diffusion outside `gate`'s own merged diffusion
///   component is held to `max(view_strip, view_other)` poly-to-diffusion/tap
///   drawn space.
/// - `gate`'s own merged diffusion component (union of native rectangles) is
///   held to `view`'s poly-to-diffusion drawn space against every exposed
///   boundary segment EXCEPT the straight edge that `gate` crosses on `strip`'s
///   side (held by the end-cap extension rule).
fn cap_poly_blocked_under_band(
    tech: &Tech,
    view: &Tech,
    room: &Room,
    gate: &Kept,
    strip: &Kept,
    near: &Near,
) -> Result<bool, Failure> {
    let mut own_diff: HashSet<usize> = HashSet::new();
    let mut queue: Vec<usize> = Vec::new();
    for idx in near.indices(&["diff"], &gate.rect, 0) {
        if near.shapes()[idx].rect.overlaps(&gate.rect) && own_diff.insert(idx) {
            queue.push(idx);
        }
    }
    while let Some(u) = queue.pop() {
        let r = near.shapes()[u].rect;
        for v in near.indices(&["diff"], &r, 0) {
            if !own_diff.contains(&v) && shares_area_or_edge(&r, &near.shapes()[v].rect) {
                own_diff.insert(v);
                queue.push(v);
            }
        }
    }
    if own_diff.is_empty() {
        return poly_blocked(tech, room, strip.metal(), near);
    }
    // Check taps and every diffusion shape outside the gate's merged component.
    for layer in ["diff", "tap"] {
        if !tech.has(layer) {
            continue;
        }
        let own_space = view.drawn_space("poly", Some(layer), room.least)?;
        let mut max_space = own_space;
        for m in tech.mos_markers() {
            max_space = max_space.max(tech.under([m.layer.as_str()])?.drawn_space(
                "poly",
                Some(layer),
                room.least,
            )?);
        }
        for idx in near.indices(&[layer], &strip.rect, max_space) {
            if layer == "diff" && own_diff.contains(&idx) {
                continue;
            }
            let other = &near.shapes()[idx];
            let other_view = relaxed_room::view_under(tech, &other.rect, near)?;
            let other_tech = other_view.as_ref().unwrap_or(tech);
            let space = own_space.max(other_tech.drawn_space("poly", Some(layer), room.least)?);
            if closer(&strip.rect, &other.rect, space) {
                return Ok(true);
            }
        }
    }
    let comp_rects: Vec<Rect> = own_diff.iter().map(|&i| near.shapes()[i].rect).collect();
    if comp_rects.iter().any(|r| r.overlaps(&strip.rect)) {
        return Ok(true);
    }
    let Some((vertical, low, high)) = crossing(&gate.rect, &comp_rects) else {
        return poly_blocked(tech, room, strip.metal(), near);
    };
    let poly_diff = view.drawn_space("poly", Some("diff"), room.least)?;
    let radius = u128::from(poly_diff.unsigned_abs());
    let local: Vec<Rect> = comp_rects
        .iter()
        .copied()
        .filter(|r| {
            r.overlaps(&gate.rect) || {
                let (dx, dy) = offsets(r, &strip.rect);
                dx <= radius && dy <= radius
            }
        })
        .collect();
    let mut xs: Vec<i64> = Vec::with_capacity(local.len() * 2);
    let mut ys: Vec<i64> = Vec::with_capacity(local.len() * 2);
    for r in &local {
        xs.push(r.x0);
        xs.push(r.x1);
        ys.push(r.y0);
        ys.push(r.y1);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() < 2 || ys.len() < 2 {
        return Ok(false);
    }
    let nx = xs.len() - 1;
    let ny = ys.len() - 1;
    let mut filled = vec![false; nx * ny];
    for r in &local {
        let ix0 = xs.binary_search(&r.x0).expect("x0");
        let ix1 = xs.binary_search(&r.x1).expect("x1");
        let iy0 = ys.binary_search(&r.y0).expect("y0");
        let iy1 = ys.binary_search(&r.y1).expect("y1");
        for ix in ix0..ix1 {
            for iy in iy0..iy1 {
                filled[ix * ny + iy] = true;
            }
        }
    }
    let is_filled = |ix: usize, iy: usize| filled[ix * ny + iy];
    let top_cap = vertical && strip.rect.y0 >= high;
    let bottom_cap = vertical && strip.rect.y1 <= low;
    let right_cap = !vertical && strip.rect.x0 >= high;
    let left_cap = !vertical && strip.rect.x1 <= low;

    // Exposed horizontal boundary segments.
    for (iy, &y) in ys.iter().enumerate() {
        let mut run: Option<(i64, i64, bool)> = None;
        for ix in 0..nx {
            let below = iy > 0 && is_filled(ix, iy - 1);
            let above = iy < ny && is_filled(ix, iy);
            let cur = if below != above {
                Some((xs[ix], xs[ix + 1], below))
            } else {
                None
            };
            match (run, cur) {
                (Some((rx0, rx1, r_below)), Some((cx0, cx1, c_below)))
                    if rx1 == cx0 && r_below == c_below =>
                {
                    run = Some((rx0, cx1, r_below));
                }
                (Some((rx0, rx1, r_below)), next) => {
                    let exempt = (top_cap
                        && y == high
                        && r_below
                        && rx0 <= gate.rect.x0
                        && gate.rect.x1 <= rx1)
                        || (bottom_cap
                            && y == low
                            && !r_below
                            && rx0 <= gate.rect.x0
                            && gate.rect.x1 <= rx1);
                    if !exempt && segment_closer(&strip.rect, rx0, y, rx1, y, poly_diff) {
                        return Ok(true);
                    }
                    run = next;
                }
                (None, next) => run = next,
            }
        }
        if let Some((rx0, rx1, r_below)) = run {
            let exempt =
                (top_cap && y == high && r_below && rx0 <= gate.rect.x0 && gate.rect.x1 <= rx1)
                    || (bottom_cap
                        && y == low
                        && !r_below
                        && rx0 <= gate.rect.x0
                        && gate.rect.x1 <= rx1);
            if !exempt && segment_closer(&strip.rect, rx0, y, rx1, y, poly_diff) {
                return Ok(true);
            }
        }
    }

    // Exposed vertical boundary segments.
    for (ix, &x) in xs.iter().enumerate() {
        let mut run: Option<(i64, i64, bool)> = None;
        for iy in 0..ny {
            let left = ix > 0 && is_filled(ix - 1, iy);
            let right = ix < nx && is_filled(ix, iy);
            let cur = if left != right {
                Some((ys[iy], ys[iy + 1], left))
            } else {
                None
            };
            match (run, cur) {
                (Some((ry0, ry1, r_left)), Some((cy0, cy1, c_left)))
                    if ry1 == cy0 && r_left == c_left =>
                {
                    run = Some((ry0, cy1, r_left));
                }
                (Some((ry0, ry1, r_left)), next) => {
                    let exempt = (right_cap
                        && x == high
                        && r_left
                        && ry0 <= gate.rect.y0
                        && gate.rect.y1 <= ry1)
                        || (left_cap
                            && x == low
                            && !r_left
                            && ry0 <= gate.rect.y0
                            && gate.rect.y1 <= ry1);
                    if !exempt && segment_closer(&strip.rect, x, ry0, x, ry1, poly_diff) {
                        return Ok(true);
                    }
                    run = next;
                }
                (None, next) => run = next,
            }
        }
        if let Some((ry0, ry1, r_left)) = run {
            let exempt = (right_cap
                && x == high
                && r_left
                && ry0 <= gate.rect.y0
                && gate.rect.y1 <= ry1)
                || (left_cap && x == low && !r_left && ry0 <= gate.rect.y0 && gate.rect.y1 <= ry1);
            if !exempt && segment_closer(&strip.rect, x, ry0, x, ry1, poly_diff) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether two proposed end-cap strips conflict with each other, reading their
/// gates' marker views from `full_near`.
fn strips_conflict(
    tech: &Tech,
    room: &Room,
    gate_a: &Kept,
    a: &Kept,
    gate_b: &Kept,
    b: &Kept,
    full_near: &Near,
) -> Result<bool, Failure> {
    if tech.mos_markers().is_empty() {
        return Ok(!cap_blocker(tech, room, gate_a, a, &index_of([b]))?.is_empty());
    }
    let mut markers = relaxed_room::markers_covering(tech, &gate_a.rect, full_near)?;
    markers.extend(relaxed_room::markers_covering(
        tech,
        &gate_b.rect,
        full_near,
    )?);
    let pair_view = if markers.is_empty() {
        None
    } else {
        Some(tech.under(markers)?)
    };
    let pair_tech = pair_view.as_ref().unwrap_or(tech);
    let space = pair_tech.space("poly", None)?;
    let other_near = index_of([b]);
    if !blocker(
        tech,
        room,
        a.metal(),
        &[a.rect],
        &other_near,
        space.into(),
        false,
    )?
    .is_empty()
    {
        return Ok(true);
    }
    if a.net == b.net {
        if narrow_corner(&a.rect, &b.rect) {
            return Ok(true);
        }
        if notched(pair_tech, room, a.metal(), b.metal(), &[a.rect, b.rect])? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What stops `gate`'s end cap's `strip` among the shapes `near` it, ""
/// if nothing does (the old relaxed_rules.py's `_cap_blocker`): the cell's box,
/// an implant other than the one over the gate's channel that touches it,
/// other nets' poly, pins and cuts and the abutment margins, a narrow
/// corner or a notch with more of its net's poly, or the poly-to-diffusion
/// space.
fn cap_blocker(
    tech: &Tech,
    room: &Room,
    gate: &Kept,
    strip: &Kept,
    near: &Near,
) -> Result<&'static str, Failure> {
    if !room.bbox.contains(&strip.rect) {
        return Ok(BOUNDARY);
    }
    let channels: Vec<Rect> = near
        .near(&["diff"], &gate.rect, 0)
        .into_iter()
        .filter(|d| d.net.is_empty() && d.rect.overlaps(&gate.rect))
        .map(|d| d.rect)
        .collect();
    for layer in ["nplus", "pplus"] {
        if !tech.has(layer) {
            continue;
        }
        for implant in near.near(&[layer], &strip.rect, 0) {
            if implant.rect.touches(&strip.rect)
                && !channels.iter().any(|c| implant.rect.overlaps(c))
            {
                return Ok(OTHER_IMPLANT);
            }
        }
    }
    let gate_markers = relaxed_room::markers_covering(tech, &gate.rect, near)?;
    if !gate_markers.is_empty()
        && !relaxed_room::inside_markers(tech, &gate_markers, "poly", &strip.rect, near)?
    {
        return Ok(SPACING);
    }
    let view = if gate_markers.is_empty() {
        None
    } else {
        Some(tech.under(gate_markers.iter().copied())?)
    };
    let active_tech = view.as_ref().unwrap_or(tech);
    let space = active_tech.space("poly", None)?;
    let why = blocker(
        tech,
        room,
        strip.metal(),
        &[strip.rect],
        near,
        space.into(),
        false,
    )?;
    if !why.is_empty() {
        return Ok(SPACING);
    }
    let same_search = if tech.mos_markers().is_empty() {
        space
    } else {
        max_poly_space(tech)?
    };
    let same: Vec<&Kept> = near
        .near(&["poly"], &strip.rect, same_search)
        .into_iter()
        .filter(|other| other.net == strip.net)
        .collect();
    let mut metal: Vec<Rect> = same.iter().map(|other| other.rect).collect();
    metal.push(strip.rect);
    // A narrow corner with any of them before a notch beside any, whichever
    // comes first.
    if same
        .iter()
        .any(|other| narrow_corner(&strip.rect, &other.rect))
    {
        return Ok(CORNER_NECK);
    }
    for other in &same {
        let pair_view = if tech.mos_markers().is_empty() {
            None
        } else {
            let mut markers = gate_markers.clone();
            markers.extend(relaxed_room::markers_covering(tech, &other.rect, near)?);
            if markers.is_empty() {
                None
            } else {
                Some(tech.under(markers)?)
            }
        };
        let pair_tech = pair_view.as_ref().unwrap_or(active_tech);
        if notched(pair_tech, room, strip.metal(), other.metal(), &metal)? {
            return Ok(CAP_NOTCH);
        }
    }
    if !gate_markers.is_empty() {
        if cap_poly_blocked_under_band(tech, active_tech, room, gate, strip, near)? {
            return Ok(POLY_TO_COMP);
        }
    } else if poly_blocked(tech, room, strip.metal(), near)? {
        return Ok(POLY_TO_COMP);
    }
    Ok("")
}

/// One gate's end cap (the old relaxed_rules.py's `EndCap`): the gate, by its place
/// among those given, the end, its strip or None, and why none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndCap {
    pub gate: usize,
    pub end: &'static str,
    pub strip: Option<Kept>,
    pub why: String,
}

/// The key by which mirroring finds a cap's image: the gate's net and
/// rectangle, and the strip's.
type CapKey = (String, Rect, Rect);

/// Each end's latest cap by its gate and end, with the order in which it
/// was first decided, which Python's dict kept as a key's value was
/// replaced: the caps come in a canonical order, two gates that tie in it,
/// one rectangle but for `relaxed_strip`, in that order (commit 3005a3253).
#[derive(Default)]
struct Decided {
    caps: HashMap<GateEnd, (usize, EndCap)>,
}

/// A gate's end: the gate and "low" or "high".
type GateEnd = (Kept, &'static str);

impl Decided {
    fn insert(&mut self, key: GateEnd, cap: EndCap) {
        let next = self.caps.len();
        match self.caps.get_mut(&key) {
            Some(entry) => entry.1 = cap,
            None => {
                self.caps.insert(key, (next, cap));
            }
        }
    }

    fn contains_key(&self, key: &GateEnd) -> bool {
        self.caps.contains_key(key)
    }

    /// The caps by their gates in `_shape_key`'s order, then their ends,
    /// then the order of deciding.
    fn into_sorted(self) -> Vec<EndCap> {
        let mut found: Vec<(GateEnd, (usize, EndCap))> = self.caps.into_iter().collect();
        found.sort_by(|((a, e), (i, _)), ((b, f), (j, _))| {
            key_order(a, b)
                .then_with(|| e.cmp(f))
                .then_with(|| i.cmp(j))
        });
        found.into_iter().map(|(_, (_, cap))| cap).collect()
    }
}

/// Each matched group's caps among `found`, in their order: those whose
/// gate one of the group's channels (`matched`) overlaps. The pairs of a
/// cap's gate and a channel are found at once, by the sweep (`meeting`)
/// over their spans (`meeting::spanned`), and kept where they overlap,
/// so that its work is bounded by the gates, the channels and the pairs
/// that meet, where an index's squares read every channel in them for
/// each gate, and every reading of the groups before it scanned each
/// group's channels for every cap (commit 3005a3253, commit 05a9f3efe).
fn matched_caps<'g>(
    gates: &'g [Kept],
    found: &[Candidate],
    matched: &[Vec<Rect>],
) -> Vec<Vec<(&'g Kept, &'static str)>> {
    let mut caps: Vec<Vec<(&Kept, &'static str)>> = vec![Vec::new(); matched.len()];
    // No sweep where no cap asks one.
    if found.is_empty() {
        return caps;
    }
    let mut channels: Vec<Rect> = Vec::new();
    let mut group_of: Vec<usize> = Vec::new();
    for (g, group) in matched.iter().enumerate() {
        channels.extend(group);
        group_of.extend(std::iter::repeat_n(g, group.len()));
    }
    let asked: Vec<Rect> = found
        .iter()
        .map(|(g, _, _)| spanned(&gates[*g].rect))
        .collect();
    let spans: Vec<Rect> = channels.iter().map(spanned).collect();
    // Each pair taken as the sweep finds it, none held: where the index of
    // squares before the sweep read the channel for the gate
    // (`squares_meet`), which an inverted one across squares is in none of
    // and one inverted within a square is in that one (commit 6ccc798ba),
    // and where they overlap; each candidate's groups each once, as the
    // pairs come, so that a candidate over many channels of one group holds
    // the group once.
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); found.len()];
    let mut held: HashSet<(usize, usize)> = HashSet::new();
    let _steps = meeting::each(&asked, &spans, 0, |i, j| {
        let gate = &gates[found[i].0].rect;
        let channel = &channels[j];
        if squares_meet(gate, channel) && gate.overlaps(channel) && held.insert((i, group_of[j])) {
            #[cfg(test)]
            GROUPS_HELD.with(|count| count.set(count.get() + 1));
            groups[i].push(group_of[j]);
        }
    });
    #[cfg(test)]
    OVERLAPS.with(|overlaps| overlaps.set(overlaps.get() + _steps));
    for ((g, e, _), mut of) in found.iter().zip(groups) {
        of.sort_unstable();
        of.dedup();
        for group in of {
            caps[group].push((&gates[*g], *e));
        }
    }
    caps
}

/// The end caps that `gates` take among `obstacles`, in `_in_order`'s
/// order, with why those not drawn aren't, in a canonical order
/// (the old relaxed_rules.py's `end_caps`). Mirrored caps are taken by the groups
/// that mirroring joins; the caps of a matched group's fingers, each group
/// by its members' channels (`matched`), all or none; a gate whose net a
/// `least_end_caps` statement names takes none, nor its mirror image.
/// `tech` reads the caps and their spacing, and the room its own rules.
#[allow(clippy::too_many_arguments)]
pub fn end_caps(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    gates: &[Kept],
    obstacles: &[Kept],
    images: &HashMap<String, String>,
    matched: &[Vec<Rect>],
    least_end_caps: &[Relaxation],
) -> Result<Vec<EndCap>, Failure> {
    let near = index_of(obstacles);
    let found = end_cap_candidates(tech, gates, obstacles)?;
    let image_of = |net: &str| -> String { images.get(net).cloned().unwrap_or_else(|| net.into()) };
    let mut decided = Decided::default();
    let cap = |gate: usize, end: &'static str, why: &str| EndCap {
        gate,
        end,
        strip: None,
        why: why.into(),
    };
    let axes = stated_axes(&room.bbox, images);
    let keys: Vec<CapKey> = found
        .iter()
        .map(|(g, _, s)| (gates[*g].net.clone(), gates[*g].rect, s.rect))
        .collect();
    let mut mirrored: Vec<Vec<(Mirror, CapKey)>> = Vec::new();
    for (g, _, s) in &found {
        let gate = &gates[*g];
        let mut each = Vec::new();
        for &(axis, center) in &axes {
            each.push((
                (axis, center),
                (
                    image_of(&gate.net),
                    mirror(&gate.rect, axis, center)?,
                    mirror(&s.rect, axis, center)?,
                ),
            ));
        }
        mirrored.push(each);
    }
    let mut proposals: Vec<Vec<&Candidate>> = Vec::new();
    for mirror_group in mirror_groups(&keys, &mirrored) {
        let group: Vec<&Candidate> = mirror_group.numbers.iter().map(|&n| &found[n]).collect();
        let (first, end, _) = group[0];
        let gate = &gates[*first];
        if !mirror_group.closed {
            for (g, e, _) in &group {
                decided.insert(
                    (gates[*g].clone(), *e),
                    cap(*g, e, relaxed_pads::AMBIGUOUS_IMAGE),
                );
            }
            continue;
        }
        if group.len() == 1 && image_of(&gate.net) != gate.net {
            decided.insert((gate.clone(), *end), cap(*first, end, NO_IMAGE_CAP));
            continue;
        }
        let stated = group.iter().any(|(g, _, _)| {
            least_end_caps
                .iter()
                .any(|s| s.nets.is_empty() || s.nets.contains(&gates[*g].net))
        });
        if stated {
            for (g, e, _) in &group {
                decided.insert((gates[*g].clone(), *e), cap(*g, e, STATED_CAPS));
            }
            continue;
        }
        let mut whys: Vec<&'static str> = Vec::new();
        for (g, _, s) in &group {
            whys.push(cap_blocker(room_tech, room, &gates[*g], s, &near)?);
        }
        if whys.iter().all(|w| w.is_empty()) {
            // The group's strips keep their room from each other too.
            'pairs: for i in 0..group.len() {
                for j in i + 1..group.len() {
                    let (ga, _, a) = group[i];
                    let (gb, _, b) = group[j];
                    if a.rect.overlaps(&b.rect)
                        || strips_conflict(room_tech, room, &gates[*ga], a, &gates[*gb], b, &near)?
                    {
                        whys = vec![SPACING; group.len()];
                        break 'pairs;
                    }
                }
            }
        }
        if whys.iter().any(|w| !w.is_empty()) {
            for ((g, e, _), why) in group.iter().zip(&whys) {
                let why = if why.is_empty() {
                    IMAGE_CAP_BLOCKED
                } else {
                    why
                };
                decided.insert((gates[*g].clone(), *e), cap(*g, e, why));
            }
            continue;
        }
        proposals.push(group);
    }
    // Of every two proposals whose strips stand too near each other, both
    // go without.
    let mut contested: BTreeMap<usize, &'static str> = BTreeMap::new();
    let mut index = Near::new();
    let mut owners: Vec<usize> = Vec::new();
    let mut gates_of: Vec<usize> = Vec::new();
    for (number, group) in proposals.iter().enumerate() {
        for (g, _, s) in group {
            index.add(s.clone());
            owners.push(number);
            gates_of.push(*g);
        }
    }
    let poly_space = max_poly_space(tech)?;
    for (i, s) in index.shapes().iter().enumerate() {
        let distance = reach(room_tech, room, "poly", poly_space.into())?;
        for j in index.indices(&["poly"], &s.rect, distance) {
            if j <= i || owners[j] == owners[i] {
                continue;
            }
            if strips_conflict(
                room_tech,
                room,
                &gates[gates_of[i]],
                s,
                &gates[gates_of[j]],
                &index.shapes()[j],
                &near,
            )? {
                for number in [owners[i], owners[j]] {
                    contested.entry(number).or_insert(CONTESTED_CAP);
                }
            }
        }
    }
    // A matched group's caps all or none, until no group withholds more: a
    // group that one of its fingers' caps leaves out withholds the rest.
    let mut numbers: HashMap<(&Kept, &str), usize> = HashMap::new();
    for (n, group) in proposals.iter().enumerate() {
        for (g, e, _) in group {
            numbers.insert((&gates[*g], e), n);
        }
    }
    // Each group's proposals and each proposal's groups, linked once: a
    // group that holds a cap decided without one, or a proposal withheld
    // already, withholds the rest of its proposals, each of which leaves its
    // other groups out in turn, each group once. The rounds of every group
    // did as much, until none withheld more, but read every group at each
    // (commit 05a9f3efe); what is withheld, and why, is the same.
    let group_caps = matched_caps(gates, &found, matched);
    let mut mine: Vec<Vec<usize>> = Vec::with_capacity(group_caps.len());
    let mut groups_of: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut queue: Vec<usize> = Vec::new();
    for (g, caps) in group_caps.iter().enumerate() {
        #[cfg(test)]
        GROUP_VISITS.with(|visits| visits.set(visits.get() + 1));
        let held: BTreeSet<usize> = caps
            .iter()
            .filter_map(|k| numbers.get(k).copied())
            .collect();
        let left = caps
            .iter()
            .any(|(gate, e)| decided.contains_key(&((*gate).clone(), *e)))
            || held.iter().any(|n| contested.contains_key(n));
        for &n in &held {
            groups_of.entry(n).or_default().push(g);
        }
        if left {
            queue.push(g);
        }
        mine.push(held.into_iter().collect());
    }
    let mut fired = vec![false; group_caps.len()];
    while let Some(g) = queue.pop() {
        if fired[g] {
            continue;
        }
        fired[g] = true;
        #[cfg(test)]
        GROUP_VISITS.with(|visits| visits.set(visits.get() + 1));
        for &n in &mine[g] {
            if contested.contains_key(&n) {
                continue;
            }
            contested.insert(n, MATCHED_CAP);
            queue.extend(groups_of[&n].iter().filter(|&&other| !fired[other]));
        }
    }
    for (number, group) in proposals.iter().enumerate() {
        for (g, e, s) in group {
            let outcome = match contested.get(&number) {
                Some(why) => cap(*g, e, why),
                None => EndCap {
                    gate: *g,
                    end: e,
                    strip: Some(s.clone()),
                    why: String::new(),
                },
            };
            decided.insert((gates[*g].clone(), *e), outcome);
        }
    }
    Ok(decided.into_sorted())
}

/// A finding of G13's check of the finished cell's end caps or its spaces:
/// the shape, by its place among those given, the relaxed figure, the
/// figure drawn, and what explains it, a statement's kind and words, or the
/// pass's outcome, or neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub shape: usize,
    pub target: i64,
    pub drawn: i128,
    pub statement: &'static str,
    pub why: String,
}

/// G13's check of the finished cell's end caps, apart from the pass
/// (the old relaxed_rules.py's `end_cap_findings`): each gate's free end at the
/// least end cap with room for the relaxed figure alone, among `finished`,
/// in `_in_order`'s order, with what explains it: a statement, or why the
/// pass (`outcomes`, each the gate, its end and why) left it.
pub fn end_cap_findings(
    tech: &Tech,
    room_tech: &Tech,
    room: &Room,
    gates: &[Kept],
    finished: &[Kept],
    outcomes: &[(Kept, String, String)],
    statements: &[Relaxation],
) -> Result<Vec<Finding>, Failure> {
    if tech.relaxed_end_cap()?.is_none() {
        return Ok(Vec::new());
    }
    let near = index_of(finished);
    let mut why: HashMap<(&Kept, &str), &str> = HashMap::new();
    for (gate, end, reason) in outcomes {
        if !reason.is_empty() {
            why.insert((gate, end), reason);
        }
    }
    let mut result = Vec::new();
    for (g, end, s) in end_cap_candidates(tech, gates, finished)? {
        let gate = &gates[g];
        if !cap_blocker(room_tech, room, gate, &s, &near)?.is_empty() {
            continue;
        }
        let view = relaxed_room::view_under(tech, &gate.rect, &near)?;
        let active = view.as_ref().unwrap_or(tech);
        let Some(relaxed) = active.relaxed_end_cap()? else {
            continue;
        };
        let least = active.extension("poly", "diff")?;
        let stated = statements
            .iter()
            .find(|s| s.nets.is_empty() || s.nets.contains(&gate.net));
        let finding = |statement: &'static str, why: &str| Finding {
            shape: g,
            target: relaxed,
            drawn: least.into(),
            statement,
            why: why.into(),
        };
        result.push(match stated {
            Some(s) if !s.why.is_empty() => finding(STATED_CAPS, &s.why),
            _ => match why.get(&(gate, end)) {
                Some(reason) => finding(OUTCOME, reason),
                None => finding("", ""),
            },
        });
    }
    Ok(result)
}

/// A shape placed in the finished cell, as `space_findings` reads it: the
/// path of instances that it is in, "" for the cell's own, the shape, its
/// source, and the object that it is, which two places may share.
#[derive(Clone, Debug)]
pub struct Placed {
    pub path: String,
    pub shape: Kept,
    pub source: i32,
    pub object: usize,
}

/// G13's check of the finished cell's spaces (the old relaxed_rules.py's
/// `space_findings`): each pair of different nets' metal on a layer that
/// stands nearer than the relaxed space, though no nearer than the least,
/// of `placed`, the cell's shapes and its children's: the
/// cell's own pairs, its own against a child's, and two children's, but
/// not two of one child's. With what explains it, a `least_spaces`
/// statement of the room's that covers it. Each finding is the pair's shape
/// of the cell's own, or either child's where neither is, by its place
/// among those placed, with the relaxed space and the space that it stands
/// at.
pub fn space_findings(
    tech: &Tech,
    room: &Room,
    placed: &[Placed],
) -> Result<Vec<Finding>, Failure> {
    // A metal's relaxed space reads no least rows, which only the poly's
    // to diffusion does.
    let least = LeastRows::default();
    let metals = &tech.pdk().layout.metals;
    let is_metal = |layer: &str| metals.iter().any(|m| m == layer);
    let mut order: Vec<usize> = (0..placed.len()).collect();
    order.sort_by(|&a, &b| {
        let (p, q) = (&placed[a], &placed[b]);
        key_order(&p.shape, &q.shape)
            .then_with(|| p.shape.relaxed_strip.cmp(&q.shape.relaxed_strip))
            .then_with(|| p.source.cmp(&q.source))
            .then_with(|| p.path.cmp(&q.path))
    });
    // Each object's drawing, its path's first instance, the last given for
    // it, as Python's dict by `id` kept it.
    let mut child: HashMap<usize, &str> = HashMap::new();
    for &k in &order {
        let p = &placed[k];
        if is_metal(&p.shape.layer) {
            child.insert(p.object, p.path.split('/').next().unwrap_or(""));
        }
    }
    let members: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&k| is_metal(&placed[k].shape.layer) && !placed[k].shape.net.is_empty())
        .collect();
    let near = index_of(members.iter().map(|&k| &placed[k].shape));
    let drawing = |i: usize| child[&placed[members[i]].object];
    // The cell's own shapes first, so that a finding is the cell's own shape
    // where the pair has one.
    let mut first: Vec<usize> = (0..members.len()).collect();
    first.sort_by(|&a, &b| {
        (!drawing(a).is_empty())
            .cmp(&!drawing(b).is_empty())
            .then_with(|| key_order(&near.shapes()[a], &near.shapes()[b]))
    });
    let mut result = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for i in first {
        let a = &near.shapes()[i];
        let Some(relaxed) = tech.relaxed_space(&a.layer, None, least)? else {
            continue;
        };
        let least_space = tech.space(&a.layer, None)?;
        for j in near.indices(&[a.layer.as_str()], &a.rect, relaxed) {
            let b = &near.shapes()[j];
            if b.net == a.net || (!drawing(i).is_empty() && drawing(i) == drawing(j)) {
                continue;
            }
            let (x, y) = (placed[members[i]].object, placed[members[j]].object);
            let key = (x.min(y), x.max(y));
            if seen.contains(&key) {
                continue;
            }
            let (dx, dy) = offsets(&a.rect, &b.rect);
            if (dx, dy) == (0, 0) || closer(&a.rect, &b.rect, least_space) {
                continue;
            }
            if !closer(&a.rect, &b.rect, relaxed) {
                continue;
            }
            seen.insert(key);
            // Nearer than the relaxed space, of 64 bits, so its square is
            // within 128.
            let apart = (dx * dx + dy * dy).isqrt();
            let stated = room
                .least_spaces
                .iter()
                .find(|s| s.covers(&a.net, &b.net, &a.layer));
            let (statement, why) = match stated {
                Some(s) if !s.why.is_empty() => (STATED_SPACES, s.why.clone()),
                _ => ("", String::new()),
            };
            result.push(Finding {
                shape: members[i],
                target: relaxed,
                drawn: apart as i128,
                statement,
                why,
            });
        }
    }
    Ok(result)
}

#[cfg(test)]
thread_local! {
    /// The steps of `matched_caps`' sweep on this thread, with the pairs of
    /// a gate and a channel that it found, and the groups that it held for
    /// its candidates, which the tests count.
    pub(crate) static GROUPS_HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static OVERLAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The matched groups that `end_caps` read on this thread, at their
    /// linking and as each withholds, which the tests count.
    pub(crate) static GROUP_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "relaxed_caps_tests.rs"]
mod tests;
